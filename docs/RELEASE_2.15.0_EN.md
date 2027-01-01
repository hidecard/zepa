<!-- Preparation note (remove before publishing): prepared 2027-01-01
on master 56d4ad1, CI #1459 green (Linux+Windows). Before tagging,
re-run CI on the bump head and fill in that verdict + the exact
published asset count below; a release is its assets, not its tag.
Do not publish these notes as "Latest" until the Linux+Windows
archives + per-archive .sha256 are attached and smoke-verified
from the downloaded bytes. -->

# Zepa v2.15.0 — release notes

Language, runtime, and self-hosting progress since v2.14.0.
Prepared 2027-01-01 on master `56d4ad1` (CI #1459 green,
Linux+Windows). B4 evidence is partial (Linux+Windows), macOS
pending — not full 3-platform B4, not full green; last full
3-platform evidence CI #1303 on `6a471fa`; `self_hosted=false`.

## Highlights

- **`http_serve` / `http_serve_options` ship.** Handler-form HTTP
  serving from the CLI (network capability; denied under
  `ZEPA_UNTRUSTED=1`). This is a dev server: sequential, no TLS, no
  keep-alive, no chunked bodies, no graceful Ctrl-C — put a reverse
  proxy in front for production. Example:
  `examples/http_serve_hello.zp` (opt-in serve).
- **Argon2id password hashing.** `password_hash` /
  `password_verify` / `password_needs_rehash` (PHC
  `$argon2id$v=19$m=19456,t=2,p=1$`, OWASP minimum, verify-side
  parameter caps; wrong/malformed/tampered input verifies `false`)
  plus `random_bytes(n)` CSPRNG. New `crypto access` capability:
  denied in untrusted mode, fail-closed on WASM/no-host, and a
  matching `crypto` publish permission in `zepa.toml`, so packages
  using these builtins must declare it.
- **TCP exchange + connection handles.** `tcp_exchange` /
  `tcp_exchange_b64` (bounded socket, timeout/max-bytes/idle/expect
  framing) and handles `tcp_open` / `tcp_send` / `tcp_send_b64` /
  `tcp_recv` / `tcp_recv_b64` / `tcp_close` (network capability).
  Redis RESP is proven against a fake server; real-server CI is
  still pending. Examples: `examples/redis_tcp_hello.zp`,
  `examples/tcp_handle_hello.zp` (both opt-in).
- **Binary auth crypto helpers.** `sha256_b64` /
  `hmac_sha256_b64` / `pbkdf2_hmac_sha256_b64` (dkLen fixed 32,
  iterations 1..=1000000) / `xor_bytes_b64`, plus legacy-only
  `sha1_b64` (MySQL `mysql_native_password`; MongoDB SCRAM-SHA-1 is
  not supported — require SCRAM-SHA-256). Canonical base64 in/out,
  crypto capability, RFC 3174/4231/7914/7677 vectors, zero new
  crates. Example: `examples/scram_crypto_hello.zp`.
- **Self-hosting batches 2–6 + tagged values + native rewire.**
  The Zepa-owned seed now covers project core, registry, tooling
  (LSP/explain/inspect/driver/bootstrap/conformance), and web/db
  surfaces — the seed CLI surface-gap list is down to **0 rows**
  (builtin manifest 86). Owned-C values are tagged 64-bit words
  (low 4-bit tag + 60-bit payload; `none`/`false`/`0`/`true`/`1`
  distinct; numbers are 60-bit, no floats). Seed
  `bootstrap ast|typed-ir|diagnostics` and `driver
  check|build|run|test` run the owned b1 parser / b2 typecheck /
  compiler-driver cores native-compiled in the seed. Local
  fixpoint: seed2.c == seed3.c byte-identical. This is seed parity
  progress, not self-hosting: the shipped CLI is still the Rust
  reference, driver status is candidate/`delegation_ready: false`,
  and `self_hosted=false` (flip audit in
  `docs/SELF_HOSTING_FIXPOINT_EN.md`).
- **Registry: 79 packages live** at
  https://zepalang-dev.github.io/zepa-packages/index.json
  (`web` 0.2.0; re-verify the count live on release day), signing
  pending, checksum-only. `zepa add <name> <version>` syntax.
- **Editor/docs.** VS Code grammar covers the new builtins; the
  extension versions separately (Marketplace v0.3.1 live — there is
  no "extension 2.15.0"). EN+MM glossary cross-linked. Zepa Studio
  WASM remains pinned to v2.14.0, so the new host builtins are not
  available there yet. SDKs remain v0.3.0; zepa-skills v0.3.1.

## B4 status — partial, read exactly

B4 evidence for this tree is **partial**: CI **#1459** green covers
**Linux + Windows**; the **macOS leg is pending** (runner budget —
excluded by decision, not by a pass). This is not full 3-platform
B4 and not "full green". The last full 3-platform evidence is
CI #1303 on `6a471fa`, which does not certify this release.
Cancelled/skipped ≠ passed.

## Downloads — macOS pending

Linux x86_64 and Windows x86_64 archives are the downloads for
this release, with per-archive SHA-256 checksums. The **macOS
arm64 archive (`zepa-2.15.0-macos-arm64.tar.gz`) is pending** and
not yet downloadable. There are no code signatures or release
manifest yet — verify downloads with the `.sha256` files.

## Honest boundaries

- Shipped CLI is the **Rust reference**; `self_hosted=false`. Zepa
  does not yet build itself as the shipped product, even though
  the seed rebuilds itself byte-identically (fixpoint) and the
  seed CLI surface gaps are 0 rows. Windows/macOS fixpoint
  evidence on this master, seed2 repo gates, and the shipped-CLI
  ownership scope decision are still owed.
- **Database drivers are not live.** The TCP/crypto helpers are
  framing + auth primitives only; Postgres/MySQL/MongoDB packages,
  real-server CI, and DB TLS are still owed. **No database TLS in
  v1** — loopback/VPC only; packages must error on TLS options,
  never silently downgrade.
- **Registry signing pending.** The live index is checksum-only;
  `--require-signature` fails closed until maintainer signing and
  a verifier land.
- `http_serve` is a dev server (see limits above), not a
  production HTTP server.

## Verify

Download your platform archive + `.sha256`, verify the checksum,
extract, and run `zepa --version` (expect `2.15.0`). Then
`zepa search json`, `zepa info json`, and in a project
`zepa add json 0.1.0`. A checksum-only warning about the unsigned
index is expected. Docs:
https://zepalang-dev.github.io/Zepa-Docs/ (capital Z/D).
