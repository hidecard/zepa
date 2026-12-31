# Self-hosting batch 3: seed project core (local pre-do)

Full self-host plan (`~/workspace/zepa-full-selfhost/PLAN.md`) batch 3,
on the batch2 primitives tree. **No push in this batch; local only.**
`self_hosted` stays `false`: registry (batch 4), LSP, web/db and
tooling commands are still Rust-owned, and the shipped binary
is still the Rust build until the batch 8 flip.

## What landed in the seed subject

`bootstrap/b4/seed_project.zp` (new, imported by `seed_entry.zp`),
mirroring `native/src/cli.rs`, `native/src/project.rs` and
`native/src/new_project.rs` at the audited base, on batch2 primitives
plus the b3 package helpers (`semver_satisfies`):

- `new <dir>` — legacy complete Web project scaffold (15 files,
  embedded from `create_web_project`, package name from the directory).
- `new <name> [--template hello|cli|api|library] [--path <dir>]
  [--json]`, `new --list [--json]`, `new --help` — bundled templates
  embedded from `native/templates/`, slug validation, overwrite
  refusal, stable error codes, one JSON document in `--json` mode.
  `registry:` templates delegate to the batch-4 registry module
  (`docs/SELF_HOSTING_REGISTRY_EN.md`).
- `init <dir>` — generic project (`zepa.toml`, `main.zp`,
  `tests/smoke_test.zp`), existing path refused.
- `check [--json] [dir|file.zp]` — project form: manifest syntax,
  `[permissions]`, `[database]`, package metadata, `[web]`,
  `[frontend]`, `[module]`, main file, lockfile canonicity,
  explicit-import graph (project-local, `modules/`, `lib/`, sibling,
  installed-package and dotted forms, cycle detection), bounded static
  type checks (unknown annotations, literal return mismatch, Rust
  message shapes), seed-frontend syntax diagnostics. File form keeps
  the existing seed behaviour. JSON keeps `"scope":"seed_frontend"`.
- `build [dir]` / `build --locked [dir]` — Rust project form
  (`built Zepa project: …`). The seed file form
  `build <file.zp> [--emit-c][-o][--cc][--emit-only]` still works;
  any file-form flag or `.zp` positional selects it. This resolves
  the `build` semantic clash by supporting both forms.
- `lock [dir]` / `update [dir]` — canonical `zepa.lock` (v1
  requirements-only offline, v2 with `[resolved]`), local-path
  dependency graph validation incl. cycles, legacy
  `zap.toml`/`zap.lock` read fallback with warnings.
- `lock-migrate [dir]` — already-v2 and no-registry-dependency
  no-ops, missing-index error; index-backed migration resolves
  through the batch-4 registry module (local index).
- `install [--locked] [dir]` — offline locked-cache path: lockfile
  validation, locked-set requirement check (b3 semver), cache
  SHA-256 verification, ustar `.pkg` extraction mirroring
  `parse_ustar_package` (checksum first, header checksums, typeflag/
  link/mode guards, top-folder + safe-component rules, caps),
  staged rename into `.zepa/packages/<name>-<version>/`.
- `clean [dir] [--json]` — removes `.zepa/{packages,cache,build,tmp}`
  and legacy `.zap/…`, empty-parent cleanup, manifest required,
  root/home refusal, Rust JSON shape.
- `doctor` scope line said frontend + project core at batch 3
  (batch 4 adds registry); Rust still owns lsp/web/db. Usage line
  lists the new commands.

`bootstrap/contracts/CLI_SURFACE_GAPS.tsv` shrinks by the seven
batch-3 rows (`lock`, `lock-migrate`, `clean`, `install`, `update`,
`new`, `init`). Note: that file arrives with the batch1 overlay;
this tree carries the post-batch3 version for the merge.

## Offline boundary (declared, never silent)

At batch 3, registry dependencies resolved only from an existing
canonical `zepa.lock` plus a verified cache. Batch 4
(`docs/SELF_HOSTING_REGISTRY_EN.md`) adds local-index resolution for
lock/update/lock-migrate/install and registry templates; HTTP(S)
fetch still fails closed (no network primitive).

## Declared divergences

- No `lstat`/canonicalize primitive: symlinked `.zepa`/`.zap` state
  parents and install destinations cannot be refused the way Rust
  refuses them. Clean still only removes the eight known state paths;
  install still verifies checksums before writing and stages by
  rename. A symlink primitive is owed before the flip.
- `list_dir` caps at 64 entries in the owned C runtime; directory
  probes batch around it. A >64-entry scaffold target on Windows
  (where `exists()` is file-only) can look unreadable; scaffold
  writes additionally refuse any pre-existing target file, so nothing
  is overwritten.
- `read_bytes` caps at 8 MiB, so install archives above 8 MiB (Rust
  allows 16 MiB) fail closed before extraction.
- Source validation is not the full Rust call-graph type checker and
  not the b2 typed-IR engine: importing b2 into the seed subject
  collides on single-global-scope names (`span`, …) and grows the
  fixpoint subject by ~6k lines. Bounded checks + seed diagnostics
  only, labelled `seed_frontend`.
- Legacy-config warnings are leading `warning: …` lines, not a
  process-global once-set.
- `write_text` failure in the C seed is fatal (`zepa_fail`), so
  scaffold/install pre-check parents and targets; a mid-write I/O
  failure can still abort instead of returning an error line.

## Evidence (Linux, this tree)

- Gate `scripts/bootstrap/verify_b4_seed_project.sh` drives a seed
  binary as a black box: init/check/build/lock/update/install/clean
  lifecycle, check negatives (unknown section, missing name/main,
  unknown annotation, return mismatch, syntax, missing import, stale
  lock), local-path dependency + cycle, registry offline v1 +
  index refusal (updated in batch 4), locked-cache ustar install + tamper + traversal
  refusal + cache miss, Web scaffold + lifecycle, all four bundled
  templates + list/JSON/errors, build file form, unknown command,
  honest doctor. Results recorded in the batch README.
- Fixpoint re-run with the enlarged subject is required before any
  push (seed2.c == seed3.c is the criterion); see batch README for
  the recorded run.
- Windows branches unverified locally; CI Linux+Windows required
  after apply-check on current master (which has moved:
  http_serve/argon2id/TCP). One push, one CI wait, per plan.
