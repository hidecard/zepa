# Full self-hosting: shipped CLI built by the Zepa seed

Goal: the shipped `zepa` / `zepa.exe` (Linux + Windows) is built by the
Zepa seed chain, not the Rust reference. `self_hosted` stays `false`
until every criterion below holds; partial progress is labelled seed
scope, never rounded up.

## Current state

- Seed subject (`bootstrap/b4/seed_main.zp`) covers `run`, `build`
  (file -> C -> native link), `check`, `fmt`, `lint`, `test`, `doctor`
  at seed-frontend scope. Fixpoint (seed2.c == seed3.c) is gated by
  `scripts/bootstrap/verify_b4_seed_fixpoint.sh`.
- The shipped Rust CLI additionally owns project/package/registry
  (`lock`, `add`, `remove`, `install`, `update`, `search`, `info`,
  `registry`, `new`, `init`, `clean`, `publish`), web/db (`dev`, `web`,
  `explain`, `db`), and tooling (`lsp`, `inspect`, `driver`,
  `bootstrap`, `conformance`, `async-check`). Each open command is
  pinned in `bootstrap/contracts/CLI_SURFACE_GAPS.tsv`.
- Seed `build <file.zp>` and Rust `build [dir]` are different commands;
  both forms must work before the shipped binary flips.
- Missing seed primitives block ports: env read, stderr, platform/exe
  suffix, binary IO, network, full stdlib in the owned runtime.

## Gates

- `verify_b4_seed_fixpoint.sh`: seed1 -> seed2 -> seed3, emitted-C
  byte identity, acceptance on seed2 and seed3.
- `verify_b4_seed2_repo_gates.sh` (F8): repo acceptance run directly
  on the self-built seed2 binary, plus the CLI gap ratchet — a gap
  command that starts working fails the gate until its TSV row is
  removed in the same batch that adds parity tests. While gaps remain,
  `doctor` must not claim `self_hosted: true`.

## Flip criteria (all required, Linux + Windows)

1. Release packaging ships the seed-built binary; Rust is reference-only.
2. Fixpoint + F8 gates green in CI on Linux and Windows.
3. Gap TSV empty: every documented command works in the seed with
   parity tests, or was removed from the shipped surface with owner
   approval and docs/help updated in the same release.
4. Version, doctor, help, README (EN+MM), VERSIONS.toml, org docs and
   profile, and the VS Code extension flipped in one sweep, with
   platform scope stated (macOS pending runner budget).
