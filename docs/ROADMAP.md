# Zepa Roadmap

Honest status: v2.16.0 released (2027-01-02, tag `f38ffa2`;
Linux+Windows archives only, macOS archive/signatures/manifest
pending); registry index has 79 packages live (signing
pending, checksum-only; `web` 0.2.0); B4 partial (Linux+Windows, CI #1466 green 22/22), macOS pending — not full 3-platform B4 / not full green; last full 3-platform evidence CI #1303 on `6a471fa`; `self_hosted=false`; macOS asset pending; shipped
CLI is still the Rust reference (`self_hosted=false`). Language first — compiler correctness before
ecosystem features.

B4 status (literal): B4 partial (Linux+Windows, CI #1466 green 22/22), macOS pending — not full 3-platform B4 / not full green; last full 3-platform evidence CI #1303 on `6a471fa`; `self_hosted=false`; shipped CLI is the Rust reference (`self_hosted=false`).


## Now (compiler maturity)
- [ ] Parser completeness / arbitrary-input diagnostics parity (owned parser guard landed)
- [ ] Type inference depth + typed IR coverage
- [ ] Deterministic diagnostics everywhere (landed for named-args; sweep remaining)
- [ ] Seed / C-backend parity follow-ups (e.g. sorted `keys()`)

## Next (reliability + packages)
- [x] Package registry backend + `zepa add / search / publish --dry-run` (live; signing pending, signature `unverified`)
- [x] Official packages live (79 in the registry index, signing pending/checksum-only; the first 10 were http, json, sqlite, test, log, env, datetime, csv, markdown, jwt)
- [ ] Reproducible package resolution (offline, pinned)
- [ ] VM differential testing wired to seed

## Later (ecosystem + adoption)
- [ ] Self-hosting: Zepa builds itself (`self_hosted=true` only when proven)
- [ ] Zepa course on AtuThin, example gallery, Studio share links
- [ ] Registry/SDK hardening (npm 2FA + Trusted Publishing)

## RFC process
Language changes that affect syntax/semantics need an RFC:
1. Copy `docs/rfcs/0000-template.md` to `docs/rfcs/NNNN-short-name.md` in a PR.
2. Discuss in the PR + link a Discussion thread (EN/MM both welcome).
3. Maintainer accepts/rejects with reasons; accepted RFCs get a milestone.
Small fixes, docs, examples and tests need no RFC — just a PR.

## Milestones (GitHub)
Create: `compiler-maturity`, `packages-v1`, `self-hosting`, `docs-and-course`.
Issues/PRs are tagged to a milestone so progress is visible without asking.
