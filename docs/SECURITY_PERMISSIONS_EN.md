# Security Permissions — Runtime Contract

Release line: v2.13.0 (B4 acceptance contract certified; shipped CLI
is still the Rust reference, `self_hosted=false`).

## 1. Restricted mode

Run untrusted Zepa code with `ZEPA_UNTRUSTED=1`. In this mode the runtime
denies, by default:

| Capability | Examples | Diagnostic |
|---|---|---|
| filesystem access | `read_text`, `write_text` | `filesystem access is disabled in untrusted mode…` |
| environment access | `env_get` | `environment access is disabled in untrusted mode…` |
| stdio access | `stdin_read_line`, `stdin_read_exact`, `stdout_write`, `stdout_flush` | `stdio access is disabled in untrusted mode…` |
| process execution | `process_run` | `process execution is disabled in untrusted mode…` |
| network access | `http_get`, `http_request`, `http_serve_once`, `web_serve`, `http_serve`, `http_serve_options`, `tcp_exchange`, `tcp_exchange_b64`, `tcp_open`, `tcp_send`, `tcp_send_b64`, `tcp_recv`, `tcp_recv_b64`, `tcp_close` | `network access is disabled in untrusted mode…` |
| crypto access | `password_hash`, `password_verify`, `password_needs_rehash`, `random_bytes`, `sha256_b64`, `hmac_sha256_b64`, `pbkdf2_hmac_sha256_b64`, `sha1_b64`, `xor_bytes_b64` | `crypto access is disabled in untrusted mode…` |
| local registry source | `file://` index on install | `local registry sources are disabled in untrusted mode…` |

Pure computation (arithmetic, collections, JSON, sorting) stays
available. A denied write creates no file.

## 2. Always-on protections

- Path confinement: `../` escapes outside the project are rejected in
  trusted mode too; `exists` returns `false` on escape.
- SSRF: loopback/private/link-local destinations rejected, redirects
  disabled, body/response limits and timeouts enforced.
- Registry: HTTPS only unless `ZEPA_ALLOW_INSECURE_HTTP=1` (fixtures),
  checksum-pinned installs, plain HTTP rejected by default.

## 3. Honest boundary

Restricted mode is capability denial inside the runtime, **not** an OS
sandbox. For multi-tenant or downloaded untrusted code, run Zepa in a
separate VM/container with read-only source mounts, a dedicated
writable directory, minimal environment, and host egress control.

## 4. Gate

`scripts/bootstrap/verify_security_permissions.sh` pins denial,
no-side-effect, trusted-mode allowance, pure-code allowance, path
escape, and local-registry denial end to end. It fails without a Zepa
binary (no false-green) and contacts no real network.

## 5. Planned

Per-project `[permissions]` manifest (filesystem roots, network,
process) with default-deny and machine-readable reporting via
`zepa check --json`, so AI agents can review requested permissions
before running code. Not implemented yet — do not rely on it.
