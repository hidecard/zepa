# Zepa Standard Library Public Modules

**Verified baseline:** Zepa v2.11.18 development line
**Purpose:** Public standard-library reference for language users and package authors; stability rules are owned by the linked policy.
**Navigation:** [Documentation hub](DOCUMENTATION_NAVIGATION_EN.md) · [Learning guide](LEARN_ZEPA_EN.md) · [Syntax reference](SYNTAX_GUIDE_EN.md) · [Language specification](LANGUAGE_SPEC_EN.md) · [Package author guide](PACKAGE_EN.md) · [Stability policy](STDLIB_POLICY_EN.md)

Zepa's standard library is organized into stable public domains. The runtime dispatch remains centralized for compatibility, while this domain index provides a deterministic public organization for documentation, tooling, and future package modules. The normative stability, deprecation, semver, platform, limit, timeout, error, and schema-2 determinism-class rules are defined in the [standard-library stability policy](STDLIB_POLICY_EN.md).

| Public module | Scope | Representative APIs |
|---|---|---|
| `text` | Text conversion and manipulation | `len`, `str`, `type`, `upper`, `lower`, `trim`, `split`, `join`, `contains`, `replace`, `char_at`, `substring`, `codepoints` |
| `math` | Numeric operations | `abs`, `min`, `max`, `pow`, `sqrt` |
| `collections` | Lists and maps | `sum`, `range`, `keys`, `entries`, `enumerate`, `count`, `reverse`, `sort`, `get` |
| `filesystem` | Bounded text, line, and Web asset I/O | `read_text`, `write_text`, `read_lines`, `write_lines`, `exists`, `file_metadata`, `atomic_write`, `web_static`, `web_static_spa` |
| `web` | Bounded typed request validation and Result-aware response boundary | `web_validate_request` |
| `json` | JSON serialization and runtime-category validation | `json`, `from_json`, `from_json_typed` |
| `system` | Environment, configuration, and paths | `env`, `has_env`, `env_get`, `config_dir`, `config_path`, `stdin_read_line`, `stdin_read_exact`, `stdout_write`, `stdout_flush`, `path_join`, `basename`, `dirname`, `now`, `sleep` |
| `time` | UTC timestamps and signed duration decomposition | `utc_now`, `duration_parts`, `duration_between` |
| `logging` | Deterministic structured log records and JSON lines | `log_record`, `log_json` |
| `runtime` | Assertions, bounded memory diagnostics, lifecycle counters, and capability reporting | `assert`, `memory_stats` |
| `async` | Deterministic executor-backed tasks, cancellation, timeout, and capability reporting | `spawn`, `task_join`, `task_is_ready`, `task_cancel`, `task_join_timeout`, `async_capabilities` |
| `network` | URL handling, bounded HTTP requests, and a local one-request server | `url_parse`, `url_encode`, `url_decode`, `http_get`, `http_request`, `http_serve_once`, `web_serve`, `http_serve`, `http_serve_options`, `tcp_exchange`, `tcp_exchange_b64`, `tcp_open`, `tcp_send`, `tcp_send_b64`, `tcp_recv`, `tcp_recv_b64`, `tcp_close` |
| `process` | Non-shell process execution | `process_run` |
| `crypto` | Argon2id password hashing, CSPRNG bytes, and binary auth helpers (base64 in/out) | `password_hash`, `password_verify`, `password_needs_rehash`, `random_bytes`, `sha256_b64`, `hmac_sha256_b64`, `pbkdf2_hmac_sha256_b64`, `sha1_b64`, `xor_bytes_b64` |

All public builtins use explicit argument validation and return structured runtime errors rather than silently accepting invalid input. The `runtime` domain exposes `assert(condition, message)` for fail-fast validation and `memory_stats()` with live-object, object allocation/deallocation, validation/cleanup lifecycle, logical budget, value-size-limit, and deferred-capability fields, including `cycle_policy=explicit_clear_object_fields`. Logical budget failures use stable `ZEPA-MEMORY-001` diagnostics. Public weak references are reported as unsupported and tracing collection as not implemented. Public builtin boundaries reject oversized or excessively deep/cyclic value graphs deterministically. Filesystem, JSON, and HTTP response operations use documented 8 MiB safety limits. `web_static` confines a requested asset to a declared root, returns text assets directly, and returns supported binary assets through a bounded base64 response boundary. `web_static_spa(asset, root, fallback)` serves the requested asset when present and otherwise serves the validated fallback document, making client-side React/Vue/Svelte routes explicit without running a JavaScript toolchain. `web_validate_request(body, schema)` accepts a bounded JSON object or map, limits schemas to 64 fields, checks declared primitive types, rejects unknown or missing fields, and returns `ResultOk` or a bounded `ResultErr` map for request errors. The native Web server centrally maps safe Result errors to JSON responses while preserving direct response-map compatibility. URL inputs are limited to 8 KiB. `process_run` invokes a program directly without shell interpretation, accepts only a text command and list of text arguments, captures UTF-8 stdout/stderr, and rejects output larger than 1 MiB. Its deadline is configurable: `process_run(command, args, timeout_ms)` takes an optional positive integer millisecond deadline (cap 3600000) which wins over the `ZEPA_PROCESS_TIMEOUT_MS` environment variable (legacy `ZAP_PROCESS_TIMEOUT_MS`); with neither, the deadline is 10000 ms, and expiry fails with `process_run exceeded the N second limit` (or `millisecond` for non-whole-second deadlines). HTTP requests accept only `http` and `https` URLs and use bounded connect, read, and write timeouts. `http_serve_once` binds to `127.0.0.1`, serves exactly one HTTP request, and enforces a 64 KiB request limit, an 8 MiB response limit, and a 10-second wait limit. The stdio primitives support protocol servers: `stdin_read_line()` returns one line without its newline (or `none` at end of input), `stdin_read_exact(n)` returns exactly `n` UTF-8 bytes (the LSP Content-Length unit; `none` at clean end of input, an error on a partial read), `stdout_write(text)` writes raw bytes with no added newline and returns the byte count, and `stdout_flush()` flushes. Each call is bounded to 8 MiB and all four are disabled in untrusted mode. `env_get` provides a deterministic text fallback without mutating the process environment. `config_dir` resolves the platform configuration directory using XDG configuration rules on Unix-like systems, `Application Support` on macOS, and `APPDATA`/`LOCALAPPDATA` on Windows. `config_path` accepts only one relative file name and rejects path separators and traversal components. The `time` APIs use UTC and integer millisecond precision: `utc_now()` returns `unix_seconds` and `unix_millis`; `duration_parts(milliseconds)` returns signed `days`, `hours`, `minutes`, `seconds`, `millis`, and `milliseconds`; and `duration_between(end_millis, start_millis)` decomposes the checked difference `end_millis - start_millis`. Overflow is reported as a runtime error rather than wrapping. The `logging` APIs are pure record builders: `log_record(level, message, fields)` returns a map with `level`, `message`, and `fields`, while `log_json(level, message, fields)` returns one canonical JSON line with alphabetically ordered field names. Levels are limited to `trace`, `debug`, `info`, `warn`, and `error`; messages are limited to 8 KiB, fields to 64 entries, field names to 256 bytes, and encoded output to 64 KiB. These APIs do not write to process streams, which keeps output deterministic and lets applications choose their own sink.

The async domain exposes a context-owned language task facade through executor-backed `ScheduledFuture` values. `async_capabilities()` reports which work is deterministic, worker-backed, bounded, cancellable, deferred, or unsupported; it reports runtime-state scheduling, cooperative language cancellation, and poll-budget timeouts, while typed resource-limit preflight remains enforced and does not start any worker, network, or process operation. The public catalog is deterministic: each builtin appears once and belongs to one domain. The native runtime includes a catalog used by tooling and tests so documentation and future module exports can remain synchronized with implementation.

```zepa
let endpoint = url_parse("https://example.com:8443/api?q=zepa")
say endpoint["host"]
say url_encode("a b/c")

let result = process_run("printf", ["zepa"])
say result["success"]
say result["stdout"]

let fallback = env_get("ZEPA_OPTIONAL_SETTING", "default")
let settings = config_path("settings.json")

let current = utc_now()
let elapsed = duration_between(current["unix_millis"], current["unix_millis"] - 1500)
say elapsed["milliseconds"]

let event = log_record("info", "server started", {"port": 8080, "mode": "dev"})
say log_json(event["level"], event["message"], event["fields"])

# Bind to loopback, serve one request, then return request metadata.
let served = http_serve_once(8080, "Hello from Zepa")
say served["path"]
```

The current release line exposes these APIs as direct builtins. Every listed domain and builtin is cataloged as stable for the v2.11.18 development line with no active deprecation window, the release-target platform matrix, and an explicit schema-2 determinism class; see the [stability policy](STDLIB_POLICY_EN.md) for the change checklist. Namespace import syntax and remote standard-library packages remain later ecosystem milestones after P1 verification.

## Handler-form HTTP server (`http_serve`)

`http_serve(port, handler)` binds `127.0.0.1` and calls `handler(request)` for each request, sequentially, until stopped; `http_serve(port, handler, max_requests)` returns after that many requests (`0` = forever). `http_serve_options(handler, {"host": "127.0.0.1", "port": 8000, "max_requests": 0, "body_limit_bytes": 1048576, "read_timeout_ms": 10000})` exposes the options; unknown keys, a non-IP `host`, or out-of-range values are errors before any bind. Both need the network-access capability (denied in untrusted mode) and return `{"address", "served", "shutdown_reason"}`. The handler may be a function or a function name — the web package shape `fn app(request): return web_dispatch(routes, middleware, request)` works directly.

The request map is `{method, path, query, query_params, query_string, headers, body, params, user, request_id, remote_addr, scheme}`: `path` excludes the query string, `query`/`query_params` are the parsed map (same semantics as the web package `web_parse_query`: raw keys, percent-decoded values, `+` literal, last value wins), `query_string` is the raw string, headers are lower-cased, `scheme` is `"http"`. The response map is `{status, body, headers}` (or `body_base64` instead of `body`); the host recomputes `content-length` and sends `connection: close`.

Limits: header block 64 KiB, at most 100 headers, body 1 MiB by default (option range 1 KiB–8 MiB, over-limit answers `413`), read/write timeout 10 s by default (100 ms–60 s), malformed or transfer-encoded requests answer `400`, and a handler error answers `500 {"error":"handler_error"}` without leaking the error text while the server stays up. A non-loopback `host` prints a development-server warning. Honest limits: no TLS, no concurrency (one request at a time), no keep-alive, no chunked request bodies, no graceful Ctrl-C shutdown yet — put a reverse proxy in front for production. See `examples/http_serve_hello.zp`.

## Password hashing and random bytes (`password_*`, `random_bytes`)

`password_hash(password)` returns an argon2id PHC string
(`$argon2id$v=19$m=19456,t=2,p=1$...`, OWASP minimum: 19 MiB, t=2, p=1,
32-byte output, 16-byte CSPRNG salt) from the RustCrypto `argon2` crate —
password hashing is never hand-rolled. Passwords must be 1–1024 bytes.
`password_verify(password, stored)` returns `true`/`false` only: a wrong
password, a malformed stored string, and oversized stored parameters
(capped at m ≤ 256 MiB, t ≤ 10, p ≤ 8 before computing, so a hostile
stored string cannot DoS login) all return `false` without leaking which.
`password_needs_rehash(stored)` is `true` for legacy/other-algorithm or
below-floor hashes, so login can verify-then-upgrade.
`random_bytes(n)` (1–1024) returns base64url text from the OS CSPRNG —
`random_bytes(32)` is a session id. All four need the crypto-access
capability (denied in untrusted mode, because hashing is a CPU/memory
surface) and fail closed in the no-host/WASM build.

## Binary auth crypto (`sha256_b64`, `hmac_sha256_b64`, `pbkdf2_hmac_sha256_b64`, `sha1_b64`, `xor_bytes_b64`)

Database auth (Postgres/MongoDB SCRAM-SHA-256, MySQL
`caching_sha2_password` fast path and legacy `mysql_native_password`)
needs hashes and HMACs over *binary* keys and messages, which the
text `sha256`/`hmac_sha256` cannot express. These helpers take and
return standard base64 (padded, canonical — the `tcp_recv_b64`
convention; non-canonical spellings are errors): `sha256_b64(data)`,
`hmac_sha256_b64(key, message)` (non-empty key), and
`pbkdf2_hmac_sha256_b64(password, salt, iterations)` with the
derived-key length fixed at 32 bytes (the SCRAM size), password at
most 1024 bytes, salt 1–1024 bytes, iterations 1–1000000 (a hostile
server-supplied count cannot hang the client; packages should also
enforce their own floor). `xor_bytes_b64(a, b)` XORs equal-length
inputs (the SCRAM client proof / MySQL scramble step; the guest
language has no bitwise operators). `sha1_b64(data)` is **legacy
only**, for the `mysql_native_password` scramble: SHA-1 is
collision-broken, so never use it for new signatures, integrity, or
password storage, and MongoDB SCRAM-SHA-1 is not supported —
packages must require SCRAM-SHA-256. All five need the
crypto-access capability (denied in untrusted mode; PBKDF2 is a CPU
surface) and errors never echo input bytes. See
`examples/scram_crypto_hello.zp` (RFC 7677 proof math). These
helpers plus connection handles unblock driver auth; the drivers
themselves are not live until per-database packages pass
real-server CI, and there is still no DB TLS in v1.

## TCP exchange (`tcp_exchange`, `tcp_exchange_b64`)

`tcp_exchange(host, port, payload[, options])` sends one payload and
returns the response text; `tcp_exchange_b64` is the same exchange with
standard base64 (padded, canonical — the `body_base64` convention) in
both directions, which is how binary database frames cross a runtime
with no bytes type. Options: `timeout_ms` (100–60000, default 5000,
overall deadline), `max_bytes` (1–8388608, default 1048576; exceeding it
is an error, never truncation), `read_until_close` (default `true`),
`idle_timeout_ms` (default 0 = off; return after that much silence once
data arrived — Redis keeps the connection open, so RESP callers set
this), `expect_bytes` (default 0 = off), and `shutdown_write` (default
`false`). Unknown options are errors before any socket work. The
network-access capability is required; unlike `http_request`, loopback
and private destinations are allowed by design because databases live
there. Redis works today (RESP is text; AUTH + commands pipeline in one
payload). Honest limits: one request/response per connection and **no
TLS for database connections in v1** (loopback/VPC only).

Multi-round protocols use connection handles instead:
`tcp_open(host, port[, options])` returns an opaque handle,
`tcp_send`/`tcp_send_b64(handle, payload[, options])` return the byte
count sent, `tcp_recv`/`tcp_recv_b64(handle[, options])` receive with
exactly one framing mode per call — `expect_bytes` (exact count across
segments, never overshoots; the database header/body mode),
`idle_timeout_ms`, `read_until_close`, or none (one chunk of at most
`max_bytes`, remainder stays in the socket) — and `tcp_close(handle)`
returns whether a live handle was closed. Handles are owned by the
run (at most 16 open, closed on reset, never reused), need the same
network-access capability, and any send/recv error closes the handle
because the stream may be desynced. This unblocks Postgres/MySQL/
MongoDB handshake/SCRAM framing, but those drivers are not live yet:
the binary crypto helpers above now cover SCRAM/MySQL auth math,
but per-database packages and real-server CI are still owed, and
**no TLS in v1** means loopback/VPC only —
packages must error on TLS-requiring options, never downgrade. Guest frame helpers: `base64_encode_bytes([0, 0, 0, 8, ...])` builds a frame from byte numbers and `base64_decode_bytes(text)` returns byte numbers for length/type parsing, both canonical standard base64 with the same 8 MiB cap. See `examples/redis_tcp_hello.zp` and
`examples/tcp_handle_hello.zp`.
