# Full self-hosting: shipped CLI built by the Zepa seed

Goal: the shipped `zepa` / `zepa.exe` (Linux + Windows) is built by the
Zepa seed chain, not the Rust reference. `self_hosted` stays `false`
until every criterion below holds; partial progress is labelled seed
scope, never rounded up.

## Current state

- Seed subject (`bootstrap/b4/seed_main.zp`) covers the full CLI
  surface: batches 2-6 (project/registry/tooling/web/db) +
  tagged values + native parser/typecheck/driver rewire landed
  2027-01-01; `bootstrap/contracts/CLI_SURFACE_GAPS.tsv` is at
  0 rows. Declared divergences remain (registry HTTP(S) fails
  closed, LSP providers diagnostics/formatting/symbols only,
  dev/web/db on seed VM + primitives, help/doctor wording).
- The shipped-artifact switch mechanism has landed: the release
  workflow builds the shipped binary from the seed chain
  (`scripts/build_seed_release_binary.sh`, fixpoint-checked) and
  gates it on the CLI parity gate
  (`scripts/bootstrap/verify_seed_cli_parity.sh` +
  `bootstrap/contracts/CLI_PARITY_DIVERGENCES.tsv`). No seed-built
  release has published yet. Plan, rules, and unproven items:
  `docs/RUST_FREE_SHIPPED_BINARY_EN.md`.

## Gates

- `verify_b4_seed_fixpoint.sh`: seed1 -> seed2 -> seed3, emitted-C
  byte identity, acceptance on seed2 and seed3.
- `verify_b4_seed2_repo_gates.sh` (F8): repo acceptance run directly
  on the self-built seed2 binary, plus the CLI gap ratchet.
- `verify_seed_cli_parity.sh`: Rust reference vs seed-built CLI
  per case (exit code, stdout, stderr, file tree); undeclared
  divergence fails, declared rows only shrink.
- `build_seed_release_binary.sh`: seed2 shipped candidate +
  seed3 fixpoint + dependency audit; refuses to ship on mismatch.

## Flip criteria (all required, Linux + Windows)

1. A published release actually ships the seed-built binary (mechanism landed; first tag run + downloaded-asset smoke owed); Rust is reference-only.
2. Fixpoint + F8 gates green in CI on Linux and Windows.
3. Gap TSV empty: every documented command works in the seed with
   parity tests, or was removed from the shipped surface with owner
   approval and docs/help updated in the same release.
4. Version, doctor, help, README (EN+MM), VERSIONS.toml, org docs and
   profile, and the VS Code extension flipped in one sweep, with
   platform scope stated (macOS pending runner budget).
