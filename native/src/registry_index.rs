//! Registry index signature policy + search/info index cache.
//!
//! Signature policy (see `docs/REGISTRY_INDEX_SIGNING_CACHE_EN.md`):
//! the sibling detached OpenPGP signature (`<index>.asc`) is fetched
//! when present and handed to an [`IndexSignatureVerifier`]. No
//! OpenPGP verifier dependency is in the tree yet (existing deps are
//! base64/serde_json/regex/sha2 plus host rusqlite/ureq; adding a
//! pure-Rust OpenPGP crate such as rPGP to the trust path needs an
//! owner dependency review), so the shipped verifier is
//! [`UnavailableOpenPgpVerifier`]: a structurally valid signature is
//! reported `unverified` with a warning, never `verified`.
//! Fail-closed cases today: a present-but-malformed `.asc`, a
//! signature the verifier rejects (once a real verifier lands), and
//! any absent/unverifiable signature when signature verification is
//! required (`--require-signature` or
//! `ZEPA_REGISTRY_REQUIRE_SIGNATURE=1`). An absent signature on a
//! remote index otherwise warns and proceeds checksum-only, so the
//! current unsigned live registry keeps working.
//!
//! Cache: remote indexes for search/info are cached per source URL
//! under the user cache dir (`ZEPA_CACHE_DIR/registry-index`, else
//! the platform cache dir + `zepa/registry-index`) with a TTL
//! (`ZEPA_REGISTRY_CACHE_TTL` seconds, default 3600; 0 always
//! revalidates). Cached bytes are SHA-256 re-verified against the
//! cache metadata on every read and the cached `.asc` (when one was
//! fetched) is re-evaluated against the signature policy, so a
//! tampered cache entry is discarded, not trusted. Offline mode and
//! network failure fall back to a cached index with a warning.
//! Resolution (`add`/install) deliberately does not use the cache:
//! a stale index must not silently hide a yank or security removal.

use crate::registry::{
    fetch_source_with_credentials, parse_index_bytes, registry_offline_mode, sha256_hex,
    RegistryCredentialStore, RegistryPackage,
};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub const DEFAULT_INDEX_CACHE_TTL: Duration = Duration::from_secs(3600);
const MAX_SIGNATURE_BYTES: usize = 64 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IndexSignatureStatus {
    /// Verifier accepted the signature; carries the signer
    /// fingerprint the verifier reported.
    Verified { fingerprint: String },
    /// No sibling `.asc` exists (remote 404 / missing local file).
    Absent,
    /// A signature (or a failed signature fetch) exists but this
    /// build could not verify it. Never claim verification here.
    Unverified,
}

impl IndexSignatureStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            IndexSignatureStatus::Verified { .. } => "verified",
            IndexSignatureStatus::Absent => "absent",
            IndexSignatureStatus::Unverified => "unverified",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IndexCacheInfo {
    pub from_cache: bool,
    pub age_seconds: u64,
    pub stale: bool,
}

#[derive(Debug, Clone)]
pub struct RegistryIndexLoad {
    pub packages: Vec<RegistryPackage>,
    pub signature: IndexSignatureStatus,
    pub cache: Option<IndexCacheInfo>,
    pub warnings: Vec<String>,
}

/// Verifies a detached OpenPGP signature over the exact index bytes.
/// Implementations must check the signer against `pinned_fingerprint`
/// when one is configured and return the signer fingerprint on
/// success. Returning `Err` means present-but-invalid: fail closed.
pub trait IndexSignatureVerifier {
    fn verify(
        &self,
        index_bytes: &[u8],
        signature_bytes: &[u8],
        pinned_fingerprint: Option<&str>,
    ) -> Result<String, String>;

    /// False when this build has no OpenPGP implementation; the
    /// policy layer then reports `unverified` instead of treating
    /// the signature as invalid (unless verification is required).
    fn is_available(&self) -> bool {
        true
    }
}

/// Placeholder until the OpenPGP dependency decision lands. It never
/// claims a signature is valid.
pub struct UnavailableOpenPgpVerifier;

impl IndexSignatureVerifier for UnavailableOpenPgpVerifier {
    fn verify(
        &self,
        _index_bytes: &[u8],
        _signature_bytes: &[u8],
        _pinned_fingerprint: Option<&str>,
    ) -> Result<String, String> {
        Err(
            "no OpenPGP verifier is available in this build (dependency decision pending)"
                .to_string(),
        )
    }

    fn is_available(&self) -> bool {
        false
    }
}

#[derive(Debug, Clone)]
pub struct RegistryIndexConfig {
    pub require_signature: bool,
    /// Normalized (uppercase, no spaces) 40-hex maintainer
    /// fingerprint pin, from `ZEPA_REGISTRY_SIGNING_FINGERPRINT`.
    /// No fingerprint is baked in yet: the value must be confirmed
    /// by the key holder before it is pinned in the binary.
    pub pinned_fingerprint: Option<String>,
    pub cache_ttl: Duration,
    /// `None` disables the index cache (resolution paths).
    pub cache_dir: Option<PathBuf>,
    pub offline: bool,
    pub refresh: bool,
    /// Injectable clock for tests.
    pub now_unix: u64,
}

impl RegistryIndexConfig {
    /// Build from flags + environment. `require_signature_flag` and
    /// `offline_flag` come from `--require-signature` / `--offline`;
    /// the matching environment variables can only turn them on.
    pub fn from_env(
        require_signature_flag: bool,
        offline_flag: bool,
        refresh: bool,
        use_cache: bool,
    ) -> Result<Self, String> {
        let require_signature = require_signature_flag
            || parse_bool_env("ZEPA_REGISTRY_REQUIRE_SIGNATURE")?.unwrap_or(false);
        let pinned_fingerprint = match crate::env_compat::env_var("ZEPA_REGISTRY_SIGNING_FINGERPRINT")
        {
            Ok(value) if !value.trim().is_empty() => {
                Some(normalize_fingerprint(&value).ok_or_else(|| {
                    "ZEPA_REGISTRY_SIGNING_FINGERPRINT must be a 40-character hex OpenPGP fingerprint"
                        .to_string()
                })?)
            }
            _ => None,
        };
        let cache_ttl = match crate::env_compat::env_var("ZEPA_REGISTRY_CACHE_TTL") {
            Ok(value) if !value.trim().is_empty() => {
                let seconds: u64 = value.trim().parse().map_err(|_| {
                    "ZEPA_REGISTRY_CACHE_TTL must be a non-negative integer number of seconds"
                        .to_string()
                })?;
                Duration::from_secs(seconds)
            }
            _ => DEFAULT_INDEX_CACHE_TTL,
        };
        Ok(Self {
            require_signature,
            pinned_fingerprint,
            cache_ttl,
            cache_dir: if use_cache {
                registry_index_cache_dir()
            } else {
                None
            },
            offline: offline_flag || registry_offline_mode()?,
            refresh,
            now_unix: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|elapsed| elapsed.as_secs())
                .unwrap_or(0),
        })
    }
}

fn parse_bool_env(name: &str) -> Result<Option<bool>, String> {
    let Ok(value) = crate::env_compat::env_var(name) else {
        return Ok(None);
    };
    match value.trim().to_ascii_lowercase().as_str() {
        "" => Ok(None),
        "0" | "false" | "no" | "off" => Ok(Some(false)),
        "1" | "true" | "yes" | "on" => Ok(Some(true)),
        _ => Err(format!(
            "{name}: invalid boolean value `{value}`; use 1/true/yes/on or 0/false/no/off"
        )),
    }
}

/// Normalize an OpenPGP fingerprint: spaces removed, uppercase,
/// exactly 40 hex characters. Anything else is rejected so a typo'd
/// pin can never silently match nothing (or everything).
pub fn normalize_fingerprint(value: &str) -> Option<String> {
    let normalized: String = value
        .chars()
        .filter(|character| !character.is_whitespace())
        .collect::<String>()
        .to_ascii_uppercase();
    if normalized.len() == 40 && normalized.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        Some(normalized)
    } else {
        None
    }
}

/// User cache directory for registry indexes. `ZEPA_CACHE_DIR` wins
/// (same override as the project cache, with a `registry-index`
/// subdir); otherwise the platform cache dir. `None` when no home
/// directory is known — caching is then silently disabled.
pub fn registry_index_cache_dir() -> Option<PathBuf> {
    if let Some(path) = crate::env_compat::env_var_os("ZEPA_CACHE_DIR") {
        if !path.is_empty() {
            return Some(PathBuf::from(path).join("registry-index"));
        }
    }
    if let Some(path) = crate::env_compat::env_var_os("XDG_CACHE_HOME") {
        if !path.is_empty() {
            return Some(PathBuf::from(path).join("zepa").join("registry-index"));
        }
    }
    if cfg!(target_os = "macos") {
        if let Some(home) = crate::env_compat::env_var_os("HOME") {
            return Some(
                PathBuf::from(home)
                    .join("Library")
                    .join("Caches")
                    .join("zepa")
                    .join("registry-index"),
            );
        }
    }
    if cfg!(windows) {
        if let Some(local) = crate::env_compat::env_var_os("LOCALAPPDATA") {
            return Some(
                PathBuf::from(local)
                    .join("zepa")
                    .join("cache")
                    .join("registry-index"),
            );
        }
    }
    crate::env_compat::env_var_os("HOME").map(|home| {
        PathBuf::from(home)
            .join(".cache")
            .join("zepa")
            .join("registry-index")
    })
}

fn is_remote_source(source: &str) -> bool {
    source.starts_with("http://") || source.starts_with("https://")
}

/// Structural check for an armored detached signature. This is not
/// cryptographic verification; it only distinguishes "present but
/// malformed" (fail closed) from "present and well-formed".
fn validate_armored_signature(bytes: &[u8]) -> Result<(), String> {
    if bytes.len() > MAX_SIGNATURE_BYTES {
        return Err(format!(
            "registry index signature exceeds {MAX_SIGNATURE_BYTES} bytes"
        ));
    }
    let text = std::str::from_utf8(bytes)
        .map_err(|_| "registry index signature is not valid UTF-8 armor".to_string())?;
    let begin = "-----BEGIN PGP SIGNATURE-----";
    let end = "-----END PGP SIGNATURE-----";
    let Some(begin_at) = text.find(begin) else {
        return Err("registry index signature is malformed (missing PGP armor header)".into());
    };
    let Some(end_at) = text.find(end) else {
        return Err("registry index signature is malformed (missing PGP armor footer)".into());
    };
    if end_at <= begin_at {
        return Err("registry index signature is malformed (armor out of order)".into());
    }
    let body = &text[begin_at + begin.len()..end_at];
    // Armor body: optional `Key: value` headers, a blank line, base64
    // lines, and a `=crc` line. Require at least one base64 line.
    let has_base64 = body.lines().any(|line| {
        let line = line.trim();
        line.len() >= 16
            && line
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'+' | b'/' | b'='))
    });
    if !has_base64 {
        return Err("registry index signature is malformed (no base64 body)".into());
    }
    Ok(())
}

/// Apply the signature policy to one fetched index. `signature` is
/// `Some(bytes)` when a sibling `.asc` was fetched, `None` when it
/// is absent, and `signature_fetch_error` carries a non-404 fetch
/// failure. Returns the status plus warnings, or a fail-closed error.
fn evaluate_signature_policy(
    source: &str,
    remote: bool,
    index_bytes: &[u8],
    signature: Option<&[u8]>,
    signature_fetch_error: Option<&str>,
    config: &RegistryIndexConfig,
    verifier: &dyn IndexSignatureVerifier,
) -> Result<(IndexSignatureStatus, Vec<String>), String> {
    let mut warnings = Vec::new();
    if let Some(signature_bytes) = signature {
        // Present but malformed: fail closed regardless of flags.
        validate_armored_signature(signature_bytes).map_err(|error| {
            format!("registry index signature for {source} is invalid: {error}")
        })?;
        if !verifier.is_available() {
            if config.require_signature {
                return Err(format!(
                    "registry index signature verification is required but no OpenPGP verifier is available in this build (dependency decision pending); refusing unverified index {source}"
                ));
            }
            warnings.push(format!(
                "warning: registry index signature for {source} is present but not verified (no OpenPGP verifier in this build yet); treating the index as checksum-only"
            ));
            if let Some(fingerprint) = &config.pinned_fingerprint {
                warnings.push(format!(
                    "warning: pinned signing fingerprint {fingerprint} cannot be checked until an OpenPGP verifier lands"
                ));
            }
            return Ok((IndexSignatureStatus::Unverified, warnings));
        }
        // Present and a verifier exists: any rejection (bad
        // signature, wrong signer vs the pin, expired/revoked key)
        // is fail-closed.
        let signer = verifier
            .verify(
                index_bytes,
                signature_bytes,
                config.pinned_fingerprint.as_deref(),
            )
            .map_err(|error| {
                format!("registry index signature verification failed for {source}: {error}")
            })?;
        if let Some(pinned) = &config.pinned_fingerprint {
            let signer_normalized = normalize_fingerprint(&signer).unwrap_or(signer.clone());
            if signer_normalized != *pinned {
                return Err(format!(
                    "registry index signature for {source} was made by {signer_normalized}, not the pinned maintainer fingerprint {pinned}"
                ));
            }
        }
        return Ok((
            IndexSignatureStatus::Verified {
                fingerprint: signer,
            },
            warnings,
        ));
    }
    if let Some(error) = signature_fetch_error {
        if config.require_signature {
            return Err(format!(
                "registry index signature verification is required but the signature for {source} could not be fetched: {error}"
            ));
        }
        warnings.push(format!(
            "warning: registry index signature for {source} could not be fetched ({error}); treating the index as checksum-only, signature not verified"
        ));
        return Ok((IndexSignatureStatus::Unverified, warnings));
    }
    // Absent signature.
    if config.require_signature {
        return Err(format!(
            "registry index signature verification is required but no signature ({source}.asc) is published; refusing unsigned index"
        ));
    }
    if remote {
        warnings.push(format!(
            "warning: registry index {source} has no published signature ({source}.asc); index is checksum-only and its signature is not verified"
        ));
    }
    Ok((IndexSignatureStatus::Absent, warnings))
}

struct CachedIndex {
    bytes: Vec<u8>,
    signature: Option<Vec<u8>>,
    fetched_at: u64,
}

fn cache_key(source: &str) -> String {
    sha256_hex(source.as_bytes())
}

fn cache_paths(cache_dir: &Path, source: &str) -> (PathBuf, PathBuf, PathBuf) {
    let key = cache_key(source);
    (
        cache_dir.join(format!("{key}.json")),
        cache_dir.join(format!("{key}.asc")),
        cache_dir.join(format!("{key}.meta.json")),
    )
}

/// Read a cache entry, re-verifying the index checksum against the
/// metadata. A corrupt or mismatched entry is discarded (files
/// removed) and reported as a miss with a warning.
fn read_cached_index(
    cache_dir: &Path,
    source: &str,
    warnings: &mut Vec<String>,
) -> Option<CachedIndex> {
    let (index_path, signature_path, meta_path) = cache_paths(cache_dir, source);
    let meta_bytes = fs::read(&meta_path).ok()?;
    let discard = |warnings: &mut Vec<String>, reason: &str| {
        warnings.push(format!(
            "warning: discarding cached registry index for {source}: {reason}"
        ));
        let _ = fs::remove_file(&index_path);
        let _ = fs::remove_file(&signature_path);
        let _ = fs::remove_file(&meta_path);
    };
    let meta: serde_json::Value = match serde_json::from_slice(&meta_bytes) {
        Ok(meta) => meta,
        Err(_) => {
            discard(warnings, "cache metadata is corrupt");
            return None;
        }
    };
    if meta.get("source").and_then(serde_json::Value::as_str) != Some(source) {
        discard(warnings, "cache metadata source mismatch");
        return None;
    }
    let Some(fetched_at) = meta.get("fetched_at").and_then(serde_json::Value::as_u64) else {
        discard(warnings, "cache metadata has no fetch time");
        return None;
    };
    let Some(expected_sha256) = meta.get("index_sha256").and_then(serde_json::Value::as_str) else {
        discard(warnings, "cache metadata has no index checksum");
        return None;
    };
    let bytes = match fs::read(&index_path) {
        Ok(bytes) => bytes,
        Err(_) => {
            discard(warnings, "cached index file is missing");
            return None;
        }
    };
    if sha256_hex(&bytes) != expected_sha256 {
        discard(warnings, "cached index checksum mismatch");
        return None;
    }
    if parse_index_bytes(&bytes).is_err() {
        discard(warnings, "cached index no longer parses");
        return None;
    }
    let signature = fs::read(&signature_path).ok();
    Some(CachedIndex {
        bytes,
        signature,
        fetched_at,
    })
}

/// Atomically store an index (+ optional signature) in the cache.
/// The metadata file is written last and acts as the commit point;
/// readers key off it and re-verify the checksum.
fn write_cached_index(
    cache_dir: &Path,
    source: &str,
    index_bytes: &[u8],
    signature: Option<&[u8]>,
    fetched_at: u64,
) -> Result<(), String> {
    fs::create_dir_all(cache_dir)
        .map_err(|error| format!("registry index cache directory failed: {error}"))?;
    let (index_path, signature_path, meta_path) = cache_paths(cache_dir, source);
    write_atomic(&index_path, index_bytes)?;
    match signature {
        Some(signature_bytes) => write_atomic(&signature_path, signature_bytes)?,
        None => {
            let _ = fs::remove_file(&signature_path);
        }
    }
    let meta = serde_json::json!({
        "source": source,
        "fetched_at": fetched_at,
        "index_sha256": sha256_hex(index_bytes),
        "signature": if signature.is_some() { "present" } else { "absent" },
    });
    write_atomic(
        &meta_path,
        serde_json::to_vec(&meta).unwrap_or_default().as_slice(),
    )
}

fn write_atomic(destination: &Path, bytes: &[u8]) -> Result<(), String> {
    let temporary = destination.with_extension(format!("tmp-{}", std::process::id()));
    fs::write(&temporary, bytes)
        .map_err(|error| format!("registry index cache write failed: {error}"))?;
    fs::rename(&temporary, destination).map_err(|error| {
        let _ = fs::remove_file(&temporary);
        format!("registry index cache commit failed: {error}")
    })
}

fn load_from_cached(
    source: &str,
    cached: CachedIndex,
    config: &RegistryIndexConfig,
    verifier: &dyn IndexSignatureVerifier,
    mut warnings: Vec<String>,
    stale_reason: Option<&str>,
) -> Result<RegistryIndexLoad, String> {
    let age_seconds = config.now_unix.saturating_sub(cached.fetched_at);
    let stale = age_seconds > config.cache_ttl.as_secs();
    if let Some(reason) = stale_reason {
        warnings.push(format!(
            "warning: using cached registry index for {source} (fetched {age_seconds}s ago): {reason}"
        ));
    }
    let (signature, mut policy_warnings) = evaluate_signature_policy(
        source,
        true,
        &cached.bytes,
        cached.signature.as_deref(),
        None,
        config,
        verifier,
    )?;
    warnings.append(&mut policy_warnings);
    Ok(RegistryIndexLoad {
        packages: parse_index_bytes(&cached.bytes)?,
        signature,
        cache: Some(IndexCacheInfo {
            from_cache: true,
            age_seconds,
            stale,
        }),
        warnings,
    })
}

/// Load a registry index with signature policy and (for remote
/// sources) the TTL cache. `fetch` retrieves one source (index or
/// sibling `.asc`); production passes the credential-aware fetcher,
/// tests pass fixtures.
pub fn load_registry_index_with_fetcher(
    source: &str,
    config: &RegistryIndexConfig,
    verifier: &dyn IndexSignatureVerifier,
    fetch: &dyn Fn(&str) -> Result<Vec<u8>, String>,
) -> Result<RegistryIndexLoad, String> {
    let remote = is_remote_source(source);
    if !remote {
        // Local file / file:// index: already trusted input, no
        // cache. A sibling `.asc`, when present, still goes through
        // the policy (malformed = fail closed; required = must
        // verify).
        let bytes = fetch(source)?;
        let signature_source = format!("{source}.asc");
        let signature = fetch(&signature_source).ok();
        let (signature_status, warnings) = evaluate_signature_policy(
            source,
            false,
            &bytes,
            signature.as_deref(),
            None,
            config,
            verifier,
        )?;
        return Ok(RegistryIndexLoad {
            packages: parse_index_bytes(&bytes)?,
            signature: signature_status,
            cache: None,
            warnings,
        });
    }

    let mut warnings = Vec::new();
    let cached = config
        .cache_dir
        .as_deref()
        .and_then(|cache_dir| read_cached_index(cache_dir, source, &mut warnings));

    if config.offline {
        return match cached {
            Some(cached) => load_from_cached(
                source,
                cached,
                config,
                verifier,
                warnings,
                Some("offline mode"),
            ),
            None => Err(format!(
                "offline mode (ZEPA_OFFLINE) and no cached registry index is available for {source}; unset ZEPA_OFFLINE or pass --registry <local index path>"
            )),
        };
    }

    if !config.refresh {
        if let Some(cached) = &cached {
            let age_seconds = config.now_unix.saturating_sub(cached.fetched_at);
            if config.cache_ttl.as_secs() > 0 && age_seconds <= config.cache_ttl.as_secs() {
                let cached = CachedIndex {
                    bytes: cached.bytes.clone(),
                    signature: cached.signature.clone(),
                    fetched_at: cached.fetched_at,
                };
                return load_from_cached(source, cached, config, verifier, warnings, None);
            }
        }
    }

    let index_bytes = match fetch(source) {
        Ok(bytes) => bytes,
        Err(error) => {
            // Stale-cache fallback on network failure (search/info
            // only; resolution never enables the cache).
            return match cached {
                Some(cached) => load_from_cached(
                    source,
                    cached,
                    config,
                    verifier,
                    warnings,
                    Some(&format!("registry fetch failed: {error}")),
                ),
                None => Err(error),
            };
        }
    };
    // Parse before caching or trusting anything about the body.
    let packages = parse_index_bytes(&index_bytes)?;

    let signature_source = format!("{source}.asc");
    let (signature, signature_fetch_error) = match fetch(&signature_source) {
        Ok(bytes) => (Some(bytes), None),
        Err(error) if error.contains("HTTP 404") => (None, None),
        Err(error) => (None, Some(error)),
    };
    let (signature_status, mut policy_warnings) = evaluate_signature_policy(
        source,
        true,
        &index_bytes,
        signature.as_deref(),
        signature_fetch_error.as_deref(),
        config,
        verifier,
    )?;
    warnings.append(&mut policy_warnings);

    if let Some(cache_dir) = config.cache_dir.as_deref() {
        // Only policy-passing, parseable indexes are cached. A cache
        // write failure is a warning, not a failed query.
        if let Err(error) = write_cached_index(
            cache_dir,
            source,
            &index_bytes,
            signature.as_deref(),
            config.now_unix,
        ) {
            warnings.push(format!("warning: could not cache registry index: {error}"));
        }
    }

    Ok(RegistryIndexLoad {
        packages,
        signature: signature_status,
        cache: Some(IndexCacheInfo {
            from_cache: false,
            age_seconds: 0,
            stale: false,
        }),
        warnings,
    })
}

/// Production entry point: credential-aware fetch + shipped
/// (currently unavailable) OpenPGP verifier.
pub fn load_registry_index(
    source: &str,
    credentials: &RegistryCredentialStore,
    config: &RegistryIndexConfig,
) -> Result<RegistryIndexLoad, String> {
    load_registry_index_with_fetcher(source, config, &UnavailableOpenPgpVerifier, &|target| {
        fetch_source_with_credentials(target, credentials)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::collections::BTreeMap;

    const INDEX: &[u8] = br#"{"packages":[{"name":"json","version":"0.1.0","source":"https://example.invalid/json.pkg","checksum":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"}]}"#;
    const ASC: &[u8] = b"-----BEGIN PGP SIGNATURE-----\n\niQIzBAABCAAdFiEEfixturefixturefixturefixturefixtureAAAl\n=abcd\n-----END PGP SIGNATURE-----\n";
    const PIN: &str = "19FE3F5143F57EE78D7F5CC976717B15611204BC";

    struct FixtureVerifier {
        signer: String,
        reject: bool,
    }

    impl IndexSignatureVerifier for FixtureVerifier {
        fn verify(
            &self,
            _index_bytes: &[u8],
            _signature_bytes: &[u8],
            _pinned_fingerprint: Option<&str>,
        ) -> Result<String, String> {
            if self.reject {
                Err("bad signature".to_string())
            } else {
                Ok(self.signer.clone())
            }
        }
    }

    fn config(cache_dir: Option<PathBuf>) -> RegistryIndexConfig {
        RegistryIndexConfig {
            require_signature: false,
            pinned_fingerprint: None,
            cache_ttl: Duration::from_secs(3600),
            cache_dir,
            offline: false,
            refresh: false,
            now_unix: 1_700_000_000,
        }
    }

    fn temp_cache_dir(label: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "zepa-registry-index-test-{label}-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    /// Fetcher over a fixed map; records every requested source.
    fn fixture_fetcher(
        entries: BTreeMap<String, Result<Vec<u8>, String>>,
        calls: &RefCell<Vec<String>>,
    ) -> impl Fn(&str) -> Result<Vec<u8>, String> + '_ {
        move |target: &str| {
            calls.borrow_mut().push(target.to_string());
            entries
                .get(target)
                .cloned()
                .unwrap_or_else(|| Err("registry HTTP fetch failed with HTTP 404".to_string()))
        }
    }

    #[test]
    fn absent_signature_warns_and_proceeds_checksum_only() {
        let calls = RefCell::new(Vec::new());
        let fetch = fixture_fetcher(
            BTreeMap::from([(
                "https://example.invalid/index.json".to_string(),
                Ok(INDEX.to_vec()),
            )]),
            &calls,
        );
        let load = load_registry_index_with_fetcher(
            "https://example.invalid/index.json",
            &config(None),
            &UnavailableOpenPgpVerifier,
            &fetch,
        )
        .unwrap();
        assert_eq!(load.signature, IndexSignatureStatus::Absent);
        assert_eq!(load.packages.len(), 1);
        assert!(load
            .warnings
            .iter()
            .any(|w| w.contains("no published signature")));
        // The sibling .asc was probed.
        assert!(calls
            .borrow()
            .iter()
            .any(|call| call.ends_with("index.json.asc")));
    }

    #[test]
    fn absent_signature_fails_closed_when_required() {
        let calls = RefCell::new(Vec::new());
        let fetch = fixture_fetcher(
            BTreeMap::from([(
                "https://example.invalid/index.json".to_string(),
                Ok(INDEX.to_vec()),
            )]),
            &calls,
        );
        let mut cfg = config(None);
        cfg.require_signature = true;
        let error = load_registry_index_with_fetcher(
            "https://example.invalid/index.json",
            &cfg,
            &UnavailableOpenPgpVerifier,
            &fetch,
        )
        .unwrap_err();
        assert!(error.contains("no signature"), "{error}");
    }

    #[test]
    fn present_signature_without_verifier_is_unverified_never_verified() {
        let calls = RefCell::new(Vec::new());
        let fetch = fixture_fetcher(
            BTreeMap::from([
                (
                    "https://example.invalid/index.json".to_string(),
                    Ok(INDEX.to_vec()),
                ),
                (
                    "https://example.invalid/index.json.asc".to_string(),
                    Ok(ASC.to_vec()),
                ),
            ]),
            &calls,
        );
        let mut cfg = config(None);
        cfg.pinned_fingerprint = Some(PIN.to_string());
        let load = load_registry_index_with_fetcher(
            "https://example.invalid/index.json",
            &cfg,
            &UnavailableOpenPgpVerifier,
            &fetch,
        )
        .unwrap();
        assert_eq!(load.signature, IndexSignatureStatus::Unverified);
        assert!(load.warnings.iter().any(|w| w.contains("not verified")));
        assert!(load.warnings.iter().any(|w| w.contains(PIN)));

        // Required + unverifiable = fail closed.
        cfg.require_signature = true;
        let error = load_registry_index_with_fetcher(
            "https://example.invalid/index.json",
            &cfg,
            &UnavailableOpenPgpVerifier,
            &fetch,
        )
        .unwrap_err();
        assert!(error.contains("no OpenPGP verifier"), "{error}");
    }

    #[test]
    fn present_but_malformed_signature_fails_closed() {
        let calls = RefCell::new(Vec::new());
        let fetch = fixture_fetcher(
            BTreeMap::from([
                (
                    "https://example.invalid/index.json".to_string(),
                    Ok(INDEX.to_vec()),
                ),
                (
                    "https://example.invalid/index.json.asc".to_string(),
                    Ok(b"not a signature".to_vec()),
                ),
            ]),
            &calls,
        );
        let error = load_registry_index_with_fetcher(
            "https://example.invalid/index.json",
            &config(None),
            &UnavailableOpenPgpVerifier,
            &fetch,
        )
        .unwrap_err();
        assert!(error.contains("is invalid"), "{error}");
    }

    #[test]
    fn verifier_accept_reject_and_pin_mismatch() {
        let calls = RefCell::new(Vec::new());
        let fetch = fixture_fetcher(
            BTreeMap::from([
                (
                    "https://example.invalid/index.json".to_string(),
                    Ok(INDEX.to_vec()),
                ),
                (
                    "https://example.invalid/index.json.asc".to_string(),
                    Ok(ASC.to_vec()),
                ),
            ]),
            &calls,
        );
        let mut cfg = config(None);
        cfg.pinned_fingerprint = Some(PIN.to_string());

        let load = load_registry_index_with_fetcher(
            "https://example.invalid/index.json",
            &cfg,
            &FixtureVerifier {
                signer: PIN.to_string(),
                reject: false,
            },
            &fetch,
        )
        .unwrap();
        assert_eq!(
            load.signature,
            IndexSignatureStatus::Verified {
                fingerprint: PIN.to_string()
            }
        );

        let error = load_registry_index_with_fetcher(
            "https://example.invalid/index.json",
            &cfg,
            &FixtureVerifier {
                signer: PIN.to_string(),
                reject: true,
            },
            &fetch,
        )
        .unwrap_err();
        assert!(error.contains("verification failed"), "{error}");

        let error = load_registry_index_with_fetcher(
            "https://example.invalid/index.json",
            &cfg,
            &FixtureVerifier {
                signer: "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA".to_string(),
                reject: false,
            },
            &fetch,
        )
        .unwrap_err();
        assert!(
            error.contains("not the pinned maintainer fingerprint"),
            "{error}"
        );
    }

    #[test]
    fn fingerprint_normalization() {
        assert_eq!(
            normalize_fingerprint("19fe 3f51 43f5 7ee7 8d7f 5cc9 7671 7b15 6112 04bc"),
            Some(PIN.to_string())
        );
        assert_eq!(normalize_fingerprint("xyz"), None);
        assert_eq!(normalize_fingerprint(&"A".repeat(39)), None);
        assert_eq!(normalize_fingerprint(&"G".repeat(40)), None);
    }

    #[test]
    fn cache_fresh_hit_skips_network_and_offline_uses_cache() {
        let dir = temp_cache_dir("fresh");
        let calls = RefCell::new(Vec::new());
        let fetch = fixture_fetcher(
            BTreeMap::from([(
                "https://example.invalid/index.json".to_string(),
                Ok(INDEX.to_vec()),
            )]),
            &calls,
        );
        let cfg = config(Some(dir.clone()));
        let first = load_registry_index_with_fetcher(
            "https://example.invalid/index.json",
            &cfg,
            &UnavailableOpenPgpVerifier,
            &fetch,
        )
        .unwrap();
        assert!(!first.cache.unwrap().from_cache);
        let calls_after_first = calls.borrow().len();

        // Within TTL: zero network.
        let mut cfg = config(Some(dir.clone()));
        cfg.now_unix += 60;
        let second = load_registry_index_with_fetcher(
            "https://example.invalid/index.json",
            &cfg,
            &UnavailableOpenPgpVerifier,
            &fetch,
        )
        .unwrap();
        let cache = second.cache.unwrap();
        assert!(cache.from_cache && !cache.stale && cache.age_seconds == 60);
        assert_eq!(calls.borrow().len(), calls_after_first);

        // Offline past TTL: stale cache with a warning, still no network.
        cfg.now_unix += 7200;
        cfg.offline = true;
        let third = load_registry_index_with_fetcher(
            "https://example.invalid/index.json",
            &cfg,
            &UnavailableOpenPgpVerifier,
            &fetch,
        )
        .unwrap();
        let cache = third.cache.unwrap();
        assert!(cache.from_cache && cache.stale);
        assert!(third.warnings.iter().any(|w| w.contains("offline mode")));
        assert_eq!(calls.borrow().len(), calls_after_first);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn offline_without_cache_errors_and_network_failure_falls_back_to_stale() {
        let dir = temp_cache_dir("fallback");
        let calls = RefCell::new(Vec::new());
        let failing = fixture_fetcher(BTreeMap::new(), &calls);
        let mut cfg = config(Some(dir.clone()));
        cfg.offline = true;
        let error = load_registry_index_with_fetcher(
            "https://example.invalid/index.json",
            &cfg,
            &UnavailableOpenPgpVerifier,
            &failing,
        )
        .unwrap_err();
        assert!(error.contains("no cached registry index"), "{error}");

        // Seed the cache, expire it, then fail the network fetch.
        write_cached_index(
            &dir,
            "https://example.invalid/index.json",
            INDEX,
            None,
            cfg.now_unix - 7200,
        )
        .unwrap();
        cfg.offline = false;
        let load = load_registry_index_with_fetcher(
            "https://example.invalid/index.json",
            &cfg,
            &UnavailableOpenPgpVerifier,
            &failing,
        )
        .unwrap();
        let cache = load.cache.unwrap();
        assert!(cache.from_cache && cache.stale);
        assert!(load
            .warnings
            .iter()
            .any(|w| w.contains("registry fetch failed")));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn corrupted_cache_entry_is_discarded_not_trusted() {
        let dir = temp_cache_dir("corrupt");
        let mut cfg = config(Some(dir.clone()));
        write_cached_index(
            &dir,
            "https://example.invalid/index.json",
            INDEX,
            None,
            cfg.now_unix,
        )
        .unwrap();
        // Tamper with the cached index bytes after the fact.
        let (index_path, _, meta_path) = cache_paths(&dir, "https://example.invalid/index.json");
        fs::write(&index_path, b"{\"packages\":[]}").unwrap();

        cfg.offline = true;
        let calls = RefCell::new(Vec::new());
        let failing = fixture_fetcher(BTreeMap::new(), &calls);
        let error = load_registry_index_with_fetcher(
            "https://example.invalid/index.json",
            &cfg,
            &UnavailableOpenPgpVerifier,
            &failing,
        )
        .unwrap_err();
        assert!(error.contains("no cached registry index"), "{error}");
        assert!(!index_path.exists() && !meta_path.exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn refresh_bypasses_fresh_cache_and_ttl_zero_always_revalidates() {
        let dir = temp_cache_dir("refresh");
        let calls = RefCell::new(Vec::new());
        let fetch = fixture_fetcher(
            BTreeMap::from([(
                "https://example.invalid/index.json".to_string(),
                Ok(INDEX.to_vec()),
            )]),
            &calls,
        );
        let cfg = config(Some(dir.clone()));
        load_registry_index_with_fetcher(
            "https://example.invalid/index.json",
            &cfg,
            &UnavailableOpenPgpVerifier,
            &fetch,
        )
        .unwrap();
        let baseline = calls.borrow().len();

        let mut cfg = config(Some(dir.clone()));
        cfg.refresh = true;
        let load = load_registry_index_with_fetcher(
            "https://example.invalid/index.json",
            &cfg,
            &UnavailableOpenPgpVerifier,
            &fetch,
        )
        .unwrap();
        assert!(!load.cache.unwrap().from_cache);
        assert!(calls.borrow().len() > baseline);

        let baseline = calls.borrow().len();
        let mut cfg = config(Some(dir.clone()));
        cfg.cache_ttl = Duration::ZERO;
        let load = load_registry_index_with_fetcher(
            "https://example.invalid/index.json",
            &cfg,
            &UnavailableOpenPgpVerifier,
            &fetch,
        )
        .unwrap();
        assert!(!load.cache.unwrap().from_cache);
        assert!(calls.borrow().len() > baseline);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn local_index_absent_signature_is_quiet_and_malformed_fails() {
        let calls = RefCell::new(Vec::new());
        let fetch = fixture_fetcher(
            BTreeMap::from([("/tmp/index.json".to_string(), Ok(INDEX.to_vec()))]),
            &calls,
        );
        let load = load_registry_index_with_fetcher(
            "/tmp/index.json",
            &config(None),
            &UnavailableOpenPgpVerifier,
            &fetch,
        )
        .unwrap();
        assert_eq!(load.signature, IndexSignatureStatus::Absent);
        assert!(load.warnings.is_empty());
        assert!(load.cache.is_none());

        let calls = RefCell::new(Vec::new());
        let fetch = fixture_fetcher(
            BTreeMap::from([
                ("/tmp/index.json".to_string(), Ok(INDEX.to_vec())),
                ("/tmp/index.json.asc".to_string(), Ok(b"junk".to_vec())),
            ]),
            &calls,
        );
        let error = load_registry_index_with_fetcher(
            "/tmp/index.json",
            &config(None),
            &UnavailableOpenPgpVerifier,
            &fetch,
        )
        .unwrap_err();
        assert!(error.contains("is invalid"), "{error}");
    }
}
