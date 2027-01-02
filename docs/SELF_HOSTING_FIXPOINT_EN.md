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

Claim 1 is the M5 fixpoint. Claim 2 is still false today, but the
gap has narrowed: seed `doctor` reports
`scope: seed_frontend+project+registry+tooling+web+db` with
declared divergences (registry HTTP(S) fails closed, LSP providers
diagnostic/formatting/symbols only, dev/web/db on seed VM +
primitives), the seed CLI surface-gap list
(`bootstrap/contracts/CLI_SURFACE_GAPS.tsv`) is at 0 rows, and
`bootstrap`/`driver` run the owned parser/typecheck/driver cores
— yet the shipped binary is still built from the Rust reference,
driver status is candidate/`delegation_ready: false`, and no
release artifact is the seed-built binary.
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

- Batches 2–6 + tagged values + native rewire (2027-01-01, on
  master `56d4ad1`, CI #1459 green Linux+Windows): seed subject
  covers project/registry/tooling/web/db, CLI surface gaps 0 rows,
  manifest 86, tagged 64-bit values, owned b1/b2/driver cores
  native-compiled in the seed; local fixpoint seed2.c == seed3.c
  byte-identical (395,226 emitted-C lines). The seed fixpoint gate
  is wired into the CI B4 job (Linux+Windows matrix, evidence.json
  artifact per target).

## Flip audit (2027-01-01, v2.15.0 prep) — not ready

`self_hosted=false` stands. Claim 1 evidence is strong; claim 2
is not met. Update 2027-01-02: v2.15.0 released (tag `f38ffa2`, CI #1466 green 22/22 Linux+Windows) with the Rust reference as shipped CLI; `self_hosted=false` stands. Remaining, in order: (a) read the current-master CI fixpoint
`evidence.json` per platform and confirm seed2==seed3 status on
both Linux and Windows (a green run whose fixpoint job was
skipped/cancelled is not evidence); (b) repo gates against seed2
on this master; (c) shipped-artifact switch — mechanism landed
(release workflow seed build + parity gate, see
`docs/RUST_FREE_SHIPPED_BINARY_EN.md`); a published seed-built
release with downloaded-asset smoke is still owed;
(d) macOS fixpoint/B4/asset when budget exists (partial wording
until then); (e) full EN+MM docs flip in the same batch.

## Evidence still owed (exact gaps)

1. Fixpoint `evidence.json` status read per platform from the
   current-master CI run (gate is wired; artifact verdict, not
   just the run colour, is the evidence).
2. **macOS** fixpoint when a runner/budget exists. Until then any
   wording must say Linux+Windows partial, like partial B4.
3. Repo gates (M2–M4 seed CLI, B4 evidence) run **against seed2**
   (the self-built binary) on current master, not only the
   Python-produced seed1 or a pre-landing tree.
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
