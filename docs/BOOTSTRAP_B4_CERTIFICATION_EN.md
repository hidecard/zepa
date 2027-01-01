# Bootstrap B4 Certification (English)

| Current release line | `v2.15.0` |

Action plan: [B4_CERTIFICATION_ACTION_PLAN.md](B4_CERTIFICATION_ACTION_PLAN.md)

## Purpose

B4 certification records that the self-hosted bootstrap compiler chain (B0-B3) reproduces itself and passes the differential corpus gates against the reference implementation, including the mega-11 span+payload AST shape for `say`, `raise`, and expression statements.

## Certification criteria

- B0-B2 bootstrap gate passes, including the B1 parser candidate differential corpus.
- B3 self-host rebuild is byte-stable across consecutive generations.
- Version and documentation policy checks pass on the release line above.
- Full CI is dispatched on `master` and completes without failed jobs.

## Evidence

Evidence is the GitHub Actions run history for `master`: the dispatched full-CI run, its B0-B2 bootstrap job, and the version/docs policy job. A certification claim must cite a completed run, not a queued or cancelled one.
