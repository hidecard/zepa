# Self-Hosting Fixpoint — Evidence and Flip Criteria

**Status: `self_hosted=false`.** This page records exactly what is
proven, what is not, and the only conditions under which the flag
flips. It does not flip anything by itself.

## What "self-hosted" must mean here

Two different claims are often conflated:

1. **Seed compiler rebuilds itself** — the Zepa-owned seed chain
   (`bootstrap/b4/seed_main.zp` → `seed_entry.zp` →
   `seed_lowering.zp` + `c_backend.zp` + seed VM) compiles its own
   source to C and links it, and the resulting binary does the same
   again with byte-identical emitted C (seed2.c == seed3.c).
2. **Shipped CLI is Zepa-owned** — the released `zepa` binary's full
   surface (project/registry/LSP/`new`/`add`/`publish`/
   `http_serve`, package resolution, diagnostics parity) is owned
   by Zepa code, not the Rust reference.

Claim 1 is the M5 fixpoint. Claim 2 is false today: seed `doctor`
itself reports `scope: seed_frontend` and "Rust reference owns
project/registry/lsp", and the seed dispatch covers only
`run/build/check/fmt/lint/test/doctor/--help/--version`.
`self_hosted=true` without scoping would assert claim 2, so the
flip requires either claim 2 or an explicit, documented narrowing
of what the flag means (owner decision, recorded in
`bootstrap/contracts/VERSIONS.toml` next to the flag).

## Evidence that exists

- M5 landed on master (`5ecd317`, 2026-12-29): dynamic owned C
  runtime, `list_dir` (manifest 63), seed `build` invoking `cc` via
  `process_run(..., 120000)`, lowering class/fall-off (opcode 77),
  configurable `process_run` deadline. Partial B4 (Linux+Windows,
  macOS excluded, no budget to top up) passed 22/22 in CI on the
  v2.14.0 line; that is B4 evidence, not fixpoint evidence.
- Pre-landing local Linux fixpoint (2026-12-29, integrated tree
  `44cd91b9`): seed2 acceptance failures=0, seed3 acceptance
  failures=0, seed2.c == seed3.c byte-identical
  (sha256 `b9b2877e…`, 3,494,358 bytes), seed2/seed3 binaries also
  byte-identical on that machine. Harness verdict was
  `INCOMPLETE F8`: repo M2–M4/B4 gates were not run against
  seed2/seed3, and it was one Linux machine, pre-landing tree.

## Evidence still owed (exact gaps)

1. Fixpoint executed **in CI on current master** — no CI job runs
   seed1→seed2→seed3 today; `seed_self_build_gate.sh` was a static
   grep gate that always exited BLOCKED.
2. **Windows** fixpoint (seed build `--cc` MinGW path, `.exe`
   handling, `process_run` deadline on the seed subject) and
   **macOS** fixpoint when a runner/budget exists. Until then any
   wording must say Linux+Windows partial, like partial B4.
3. Repo gates (M2–M4 seed CLI, B4 evidence) run **against seed2**
   (the self-built binary), not only the Python-produced seed1.
4. Shipped-CLI ownership scope decision (claim 2 above), plus
   declared seed divergences: no reproducibility normalization
   (binary byte-identity is platform-dependent evidence, emitted-C
   identity is the criterion), no MSVC discovery, no env builtin
   (`--cc` is the override surface).
5. Docs flip in the same batch as the flag: README/README_MM,
   CURRENT_STATUS_EN/MM, FAQ_EN/MM, `VERSIONS.toml`, seed `doctor`
   output, org docs/profile — every surface, EN+MM.

## The gate

```bash
ZEPA_RUN_FIXPOINT=1 bash scripts/bootstrap/seed_self_build_gate.sh
# or directly, with an existing seed1:
ZEPA_SEED1_BIN=/path/to/seed1 bash scripts/bootstrap/verify_b4_seed_fixpoint.sh
```

Exit 0 = seed2.c == seed3.c byte-identical and seed2/seed3 pass
the direct acceptance smoke; 1 = regression/mismatch; 3 = blocked
(no seed/cc, or fixpoint not executed). The gate writes
`evidence.json` (hashes, platform, seed1 provenance). Seed1
provenance is recorded honestly: a Python-host-produced seed1 is
bootstrap input, not self-host proof — proof starts at seed2.

## Flip rule

Flip `self_hosted` only in a batch that contains: CI fixpoint
evidence on that master (Linux+Windows minimum, macOS stated
honestly), seed2 repo-gate results, the scope decision, and the
full EN+MM docs sweep. A local pass, a B4 pass, or a release date
is not a flip condition.
