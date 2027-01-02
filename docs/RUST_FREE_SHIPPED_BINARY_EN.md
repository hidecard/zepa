# Rust-Free Shipped Binary — Plan and Implementation

**Status: mechanism implemented, not yet released.**
`self_hosted=false` still stands. This page is the plan for making
the shipped `zepa` binary seed-built instead of Rust-built, what
landed to implement it, and the exact conditions under which a
release may ship it and the flag may later flip.

## Decision

The shipped binary is **seed2**: `bootstrap/b4/seed_main.zp`
compiled by seed1 (owned lowering + owned C backend emit, linked
by `cc`). No Rust and no Python are in the shipped binary or its
runtime. Rust stays in the repo as the reference oracle: its test
suite and CLI behaviour are what the seed is measured against.

Chain of custody, honestly labelled:

1. **seed1** is produced by the Python bootstrap host
   (`host/zepa-bootstrap/produce_zepa_seed.py`). It is bootstrap
   *input*, recorded as such in every evidence file; it is not
   self-host proof.
2. **seed2** is compiled by seed1 from the Zepa seed subject.
   This is the shipped binary.
3. **seed3** is compiled by seed2 from the same subject. A
   release is refused unless `seed2.c == seed3.c` byte-identical
   (fixpoint on the exact compiler that ships).

## What landed

| Piece | File |
|---|---|
| Seed release build (seed1 → seed2 shipped → seed3 fixpoint, acceptance smoke, dependency audit, `evidence.json`) | `scripts/build_seed_release_binary.sh` |
| CLI parity gate (Rust reference vs seed-built: exit code, stdout, stderr, file tree per case) | `scripts/bootstrap/verify_seed_cli_parity.sh` |
| Declared divergence contract (ratchet: rows only shrink) | `bootstrap/contracts/CLI_PARITY_DIVERGENCES.tsv` |
| Release workflow: `seed-parity` job (Linux+Windows) gates a Rust-free `build` job | `.github/workflows/release.yml` |
| Windows link hygiene: `-static-libgcc` so the shipped exe needs no MinGW runtime DLLs | `bootstrap/b4/seed_entry.zp`, `host/zepa-bootstrap/c_backend.py` |

Release flow after this change:

- `quality` — Rust reference tests/lint/audit (oracle), unchanged.
- `seed-parity` (Linux + Windows) — builds the Rust reference,
  builds the seed release binary, runs the parity gate and the
  seed2 repo gates (F8) against the shipped candidate. Any
  undeclared divergence blocks the release; there is **no silent
  Rust fallback** — shipping Rust again requires reverting the
  workflow, visibly.
- `build` (Linux + macOS + Windows) — no cargo. Python (seed1
  host) + `cc` only; packages seed2 as `bin/zepa[.exe]`, stamps
  `RELEASE.txt` with the builder, and includes
  `SEED_EVIDENCE.json` in the archive.
- Signing/manifest/publish jobs are unchanged. The Windows target
  label `x86_64-pc-windows-msvc` now denotes the platform, not the
  toolchain (the seed exe is MinGW-`cc`-linked against in-box
  `winsqlite3.dll`/`ws2_32`); renaming the triple is deferred so
  manifest consumers do not break silently.

## Parity gate rules

- Corpus covers every command in the seed usage line plus edges
  (no args, unknown command, bad/type-bad source, LSP initialize).
- Each case runs both binaries in a fresh copy of the same fixture
  tree; exit code, stdout, stderr, resulting file paths and text
  contents must match.
- Normalization is identity only: sandbox/binary paths, the
  `(native)`/`(seed)` version suffix, the JSON/text scope label,
  CRLF. Semantics are never normalized away.
- A difference must be fixed or declared in
  `CLI_PARITY_DIVERGENCES.tsv` with a class and reason. A declared
  case that starts matching fails the gate until its row is
  deleted in the same batch. Declaring is not parity: declared
  rows are the shipped-surface differences users will see.

Measured first run (Linux, 2027-01-02, this implementation):
**73 cases — 39 exact match, 34 declared divergence, 0 failed.**
The default-parameter and `url_parse`/`config_dir`/`config_path`
language-feature breaks below were then fixed in the seed
lowering/VM and both C backends (builtin manifest 89), deleting
the `run-greet` and `run-builtins` rows: **41 exact match, 32
declared, 0 failed** is the expected gate result on that batch
(Linux-verified in the batch evidence; Windows CI is the proof
for the Windows leg).
Exact matches include version, run/check/fmt/lint basics,
new/init/lock/update/install/clean, project build, remove,
offline search/info, publish dry-run errors, async-check,
bootstrap ast/diagnostics/status, driver status, conformance,
explain route, web/db check/plan/inspect. The TSV is the source
of truth; classes present:

- **language-feature**: none declared after the fix above —
  default parameter values apply in the seed VM and both C
  backends (`examples/default_parameters.zp` runs on the seed
  binary), and `url_parse`/`config_dir`/`config_path` guest
  builtins exist (`scripts/p3_smoke.zp` passes).
- **typecheck-scope**: seed `check <file>` is frontend-only and
  accepts a type error Rust rejects (seed `driver check` does
  typecheck).
- **help-text / doctor-scope**: one-line seed usage and seed
  doctor scope vs full Rust help/native doctor.
- **registry-network**: registry HTTP(S) fails closed in the
  seed (local index/file sources work); Rust fetches.
- **lsp-providers**: seed LSP advertises diagnostics/formatting/
  symbols only.
- **diagnostic-wording / json-schema / artifact-schema /
  test-surface**: same exit codes, different wording, key order,
  fields, typed-IR candidate schema 4 vs reference schema 1,
  test output format and no-arg discovery.
- **seed-superset** (seed does more, not a break): `run` argv
  passthrough, `test` file args, `build <file.zp>` native link,
  standalone `driver` outside the repo cwd.

## Runtime dependencies of the shipped seed binary

System C runtime; SQLite via `libsqlite3.so.0` (Linux),
in-box `winsqlite3.dll` (Windows), in-box `libsqlite3` (macOS);
`ws2_32` on Windows. The build script audits this (`ldd` /
`objdump` DLL imports / `otool`) and fails closed on MinGW
runtime DLLs or missing libraries. `zepa build <file.zp>`
additionally needs a user `cc`/`gcc`/`clang` (declared seed
scope; MSVC is rejected with a named error).

## What is NOT proven yet

1. **No seed-built release has published.** The first tag run of
   the new workflow is the proof; until its assets exist and are
   smoke-tested from the downloaded archives, claim 2 in
   `docs/SELF_HOSTING_FIXPOINT_EN.md` ("shipped CLI is
   Zepa-owned") is mechanism-ready, not done.
2. **macOS**: the build job will attempt the seed build there,
   but there is no macOS parity leg and no macOS fixpoint
   evidence (runner budget). Partial wording stands.
3. **Parity is corpus parity**, not proof over all inputs. The
   corpus grows by adding cases; divergences shrink by deleting
   TSV rows with the fix.
4. Binary byte-reproducibility is not claimed (no PE/Mach-O
   normalization in the seed link); emitted-C identity is the
   fixpoint criterion, as before.

## Flip rule (unchanged)

`self_hosted` flips only in a later batch containing: a published
seed-built release (Linux+Windows assets + downloaded-asset
smoke), per-platform parity + fixpoint evidence read from that
run, and the full EN+MM docs sweep (README, CURRENT_STATUS, FAQ,
`VERSIONS.toml`, seed `doctor`, org docs/profile/Studio/skills).
This implementation batch deliberately does not flip it.
