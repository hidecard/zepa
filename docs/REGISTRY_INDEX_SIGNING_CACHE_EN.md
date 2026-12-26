# Registry index signing and cache

Status: structure landed, cryptographic verification **not yet
claimed**. The live registry index is still checksum-only until the
maintainer publishes `index.json.asc` and an OpenPGP verifier
dependency is reviewed and added.

## Signature policy

`zepa search`/`info`, `zepa add`, `publish --dry-run`'s index check,
and dependency resolution all load the index through one policy
(`native/src/registry_index.rs`):

- The sibling detached signature (`<index>.asc`, e.g.
  `https://zepalang-dev.github.io/zepa-packages/index.json.asc`) is
  fetched when present.
- **Absent signature (remote):** warning, proceed checksum-only.
  The current unsigned live registry keeps working.
- **Present but malformed** (not armored OpenPGP, oversized):
  fail closed, always.
- **Present and well-formed:** this build has no OpenPGP verifier
  yet (existing dependencies are base64/serde_json/regex/sha2 plus
  host rusqlite/ureq; a pure-Rust OpenPGP crate such as rPGP in the
  trust path needs an owner dependency review — maintenance, audit
  history, binary size, MSRV). The index is reported
  `index_signature: "unverified"` with a warning, never
  `"verified"`. Once a verifier lands, a rejected signature
  (bad signature, wrong signer, expired/revoked key) fails closed.
- **Required mode** (`--require-signature` on search/info, or
  `ZEPA_REGISTRY_REQUIRE_SIGNATURE=1`): absent, unfetchable, or
  unverifiable signature fails closed.
- **Pinned fingerprint:** `ZEPA_REGISTRY_SIGNING_FINGERPRINT` takes
  the maintainer OpenPGP fingerprint (40 hex, spaces allowed).
  No fingerprint is baked into the binary yet — the key holder must
  confirm the value before it is pinned in code. With a verifier,
  a signature from any other key is rejected; without one, the pin
  is reported as unchecked.
- Local file / `file://` indexes are trusted input: an absent
  sibling `.asc` is quiet, a present malformed one still fails.

Rollout order stays: maintainer signs the live index first, then a
verify-with-warning release, then fail-closed by default. Do not
claim verification before the verifier actually runs.

## Search/info index cache

- Remote indexes fetched by `zepa search`/`info` are cached per
  source URL under `ZEPA_CACHE_DIR/registry-index`, else the
  platform cache dir (`$XDG_CACHE_HOME/zepa/registry-index`,
  `~/Library/Caches/zepa/registry-index`,
  `%LOCALAPPDATA%\zepa\cache\registry-index`, or
  `~/.cache/zepa/registry-index`).
- TTL: `ZEPA_REGISTRY_CACHE_TTL` seconds, default 3600. Within the
  TTL the cache is used with no network. `0` always revalidates.
  `--refresh` forces a refetch.
- `--offline` (or `ZEPA_OFFLINE=1`) uses the cached index at any
  age with a warning; with no cache it is the same clear error as
  before. A network failure also falls back to the cached index
  with a warning (search/info only).
- Cached bytes are SHA-256 re-verified against the cache metadata
  on every read, the cached `.asc` is re-evaluated against the
  signature policy, and a corrupt entry is discarded, not trusted.
  Writes are atomic (temp file + rename, metadata last).
- Resolution (`add`/install/lock) deliberately does **not** use
  this cache: a stale index must not silently hide a yank or a
  security removal. `zepa clean` stays project-scoped and does not
  touch the user index cache.
- JSON output gains `index_signature`
  (`"verified" | "absent" | "unverified"`) and `index_cache`
  (`{from_cache, age_seconds, stale}` or `null` for local indexes).
  Warnings go to stderr, including in `--json` mode.

## Not done yet

- OpenPGP verifier dependency decision + implementation behind the
  existing `IndexSignatureVerifier` seam, with fixture tests
  (throwaway test key, tampered index, wrong key, expired key).
- Maintainer publishing `index.json.asc` for the live index, and
  confirming the fingerprint to pin in the binary.
- Conditional revalidation (ETag/If-Modified-Since, 304) — the TTL
  cache refetches in full after expiry.
- `zepa registry gc` pruning index-cache entries.
