# Self-hosting batch2 primitives (env / stderr / platform / binary IO / sha256 / dir ops)

Local pre-do on the `488c0708` audit tree (full self-host plan,
batch 2). Not pushed; apply-check against current master and run
CI (Linux+Windows) before landing. `self_hosted` stays `false`:
the shipped CLI is still the Rust reference.

## What landed locally

14 new builtins, manifest parity **63 → 77**, in all four layers
(Rust host evaluator, seed VM dispatch, Python C backend, owned C
backend):

| Builtin | Contract |
|---|---|
| `env(name)` | value, or `""` when unset (Rust parity) |
| `has_env(name)` | bool; distinguishes unset from empty |
| `env_get(name, fallback)` | value or fallback |
| `stderr_write(text)` | writes raw text to stderr, returns bytes written (8 MiB cap, like `stdout_write`) |
| `platform()` | `"windows"` / `"linux"` / `"macos"` / `"unknown"` (compile-time target) |
| `exe_suffix()` | `".exe"` on Windows, `""` elsewhere |
| `read_bytes(path)` | list of ints 0–255 (8 MiB cap), or error value `read_bytes_failed` |
| `write_bytes(path, list)` | bool; validates byte range before opening the file |
| `sha256_bytes(list)` | lowercase hex digest of the byte list |
| `sha256_file(path)` | lowercase hex digest, or error value `sha256_file_failed` |
| `make_dir(path)` | bool; true when the directory exists afterwards |
| `remove_file(path)` | bool; refuses directories |
| `remove_dir(path)` | bool; empty directories only |
| `rename_path(from, to)` | bool; `rename(2)` semantics |

There is no bytes type in the value model, so bytes cross the
builtin boundary as a list of ints. Existing `sha256(text)` is
unchanged; `sha256_bytes`/`sha256_file` cover binary data that
text hashing truncates at NUL bytes.

Seed-subject wiring: `seed build` compiler choice is now `--cc` >
`ZEPA_CC` > `CC` > probe; the default exe path gains
`exe_suffix()`; `seed_main` routes lines starting `error: ` to
stderr (`seed_dispatch` stays pure). The seed VM also now detects
C-host error values for `list_dir` (pre-existing gap: a C-seed
host returns an error value instead of throwing, so guest
`is_error(list_dir(missing))` was false under the VM).

## Declared divergences

- Rust host: capability gates (environment / stdio / filesystem)
  and workspace confinement. Both C seeds: neither, same as
  `read_file` / `list_dir` / `process_run`.
- Owned-C bools print `true`/`false` (tagged values, matching
  the Python backend and seed VM).
- `sha256_file` streams in Rust; both C backends read the whole
  file (same digest, different memory profile).
- Publish capability table (`native/src/project.rs`) gained the
  new filesystem/stdio names; the registry repo's
  `tools/validate.py` table must be synced in the same landing
  window or publish/registry validation will disagree.

## Local evidence (Linux, this tree)

- Gate `scripts/bootstrap/verify_b4_c_backend_primitives.sh`:
  manifest parity 77, Python-C fixture, seed-VM fixture, owned-C
  fixture, error-to-stderr routing — all PASS (fixture covers
  env set/unset/fallback, platform/suffix, stderr split, binary
  round-trip incl. `0x00`/`0xFF`, sha256 vs known digests,
  missing-file error values, dir create/rename/remove ordering).
- Fixpoint re-run with the new subject: seed1 (Python-produced)
  → seed2 → seed3, `seed2.c == seed3.c` byte-identical
  (sha256 `8135a05c…`, 84,020 lines). Binaries differ, as before
  (no reproducibility normalization yet; binary IO now unblocks
  it). `ZEPA_CC` env compiler selection exercised.
- Negative checks: byte value 256, non-list `sha256_bytes`,
  non-text `env` key, `platform(1)` arity — all fail closed
  with the documented messages; no file created on bad bytes.
- Rust changes are **not compile-tested locally** (no cargo in
  the prep environment); they mirror the `list_dir` /
  `stdout_write` / `env` patterns. CI must run cargo test +
  the primitives gate on Linux+Windows before landing; the
  Windows C branches (`_mkdir`/`_rmdir`, `GetFileAttributesA`)
  are unverified until then.
