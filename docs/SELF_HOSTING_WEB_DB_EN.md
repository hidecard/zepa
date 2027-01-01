# Self-hosting batch 6: seed dev/web/db (local pre-do)

Full self-host plan (`~/workspace/zepa-full-selfhost/PLAN.md`) batch 6,
on the batch5 tooling tree. **No push in this batch; local only.**
`self_hosted` stays `false`: the shipped binary is still the Rust
build until the batch 8 flip, and stdlib parity (batch 7) plus
tagged values are still open.

## Primitives first

`dev` needs a socket server and the owned runtime had none. This
batch adds `http_listen` / `http_accept_request` / `http_respond` /
`http_close` to the owned C backend (`bootstrap/b4/c_backend.zp`),
the Python host backend (`host/zepa-bootstrap/c_backend.py`) and
the seed VM delegation (`bootstrap/b3/vm.zp`); builtin manifest
parity 82 → 86. They are seed-only primitives under the Rust
`web_serve` surface (the Rust evaluator has no `http_*`, so
`web_serve` under a Rust host fails closed): bind `127.0.0.1` only,
Rust request-parse limits (65536-byte cap, HTTP/1.0|1.1, lowercase
header names, duplicate/transfer-encoding rejection,
content-length body, safe absolute path, 2 s timeouts), result
maps instead of failures, never-reused handles (max 64 sockets).
Windows links `ws2_32` (MSVC pragma + MinGW link flag in both
`compile_c` and the seed `build` link step).

## What landed in the seed subject

- VM (`bootstrap/b3/vm.zp`): `web_serve(routes, port[, max])`
  intercepted in `vm_run` (it needs the program to call guest
  handlers) with Rust routing, `:param`/`*wildcard` matching,
  request map (`method/path/body/request_id/headers/params`),
  response rendering (status/body/body_base64/content_type/
  headers, reserved-header rejection, Result ok/err responses),
  400/404/405/500 error bodies and request-id rules;
  `web_static` / `web_static_spa` (percent-decode, safe relative
  path, extension allowlist, 2 MiB cap, base64 for binary);
  `web_validate_request` (schema types/required/max_len, exact
  validation error codes); Result values `ok`/`err`/`is_ok`/
  `is_err`/`unwrap` as tagged VM maps.
- Runner (`bootstrap/b4/runner_entry.zp`): imports resolve
  relative to the importing file with `.zp` suffix fallback (the
  scaffold `server.zp` imports `"web"`, `"routes/routes"`), then
  cwd (seed subject repo-root imports); `base_dir` threading so
  `web_static` roots resolve against the project dir under `dev`.
- `bootstrap/b4/seed_web.zp` (new): `dev [dir]`, `web check [dir]`,
  `web routes [dir] [--json]`, mirroring Rust `cli.rs` shapes,
  prefixes and exit codes; route loading shared with
  `explain route` via `tool_load_web_routes`.
- `bootstrap/b4/seed_db.zp` (new): `db check|plan|inspect|migrate`
  mirroring `database.rs`: config/default/env URL resolution,
  literal-only `export fn migration()` parsing (never executed),
  identifier/definition validation, deterministic SQL, checksum =
  sha256 of sorted-key migration JSON, dependency ordering,
  legacy `__zap_migrations` dual-read + rename, transactional
  apply with ledger, drift detection, exact plan/inspect text and
  JSON shapes.
- `doctor`/usage now say frontend+project+registry+tooling+web+db.

`bootstrap/contracts/CLI_SURFACE_GAPS.tsv` shrinks by the last
three rows (`dev`, `web`, `db`); no gap rows remain. That does not
make `self_hosted=true`: batch 7 stdlib parity, tagged values,
Windows CI evidence and the batch 8 ship flip are still owed.

## Declared divergences

- Bool/none/0 conflation (owned bare-long runtime): JSON `true`
  arrives as number `1`, `json(false)` renders `0`, schema type
  `"bool"` cannot match JSON booleans. Tagged-values design note
  is the fix path.
- `db_open` accepts only relative `.db`/`.sqlite`/`.sqlite3`
  paths: an absolute project dir or `ZEPA_DATABASE_URL` fails
  closed (Rust accepts both). Read-only plan/inspect on an
  existing database opens it read-write (no read-only primitive);
  a missing database is never created, matching Rust.
  `applied_at` uses SQLite `strftime('%s','now')` (same
  epoch-seconds text).
- `web_static` has no workspace confinement or symlink-escape
  check (like seed `read_file`); other guest file IO under `dev`
  stays cwd-relative. Handler closure captures are ignored
  (handler name only); request-id counter restarts per
  `web_serve` call; handler output flushes after each request.
- Native-compiled guest programs calling `web_serve`/`web_static`/
  `ok`/`err` are not in the owned-C manifest yet (batch 7 stdlib
  parity); they work on the seed VM (`run`/`dev`).
- Error lines keep Rust prefixes and route to stderr via
  `seed_main`.

## Evidence

Gate `scripts/bootstrap/verify_b4_seed_web_db.sh` (black-box seed
binary: scaffold, web check/routes, db check/plan/inspect/migrate
incl. drift/unsafe/non-literal/env, guest web builtins, and a real
HTTP `dev` run) plus batch3/4/5 gates and the seed fixpoint;
results recorded in the batch README. Windows branches (winsock,
`ws2_32` link) are unverified locally; CI Linux+Windows after
apply-check on current master, one push, gates wired next to the
fixpoint gate.
