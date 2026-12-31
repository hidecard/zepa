# Self-hosting batch 4: seed registry (local pre-do)

Full self-host plan (`~/workspace/zepa-full-selfhost/PLAN.md`) batch 4,
on the batch3 project-core tree. **No push in this batch; local only.**
`self_hosted` stays `false`: LSP, web/db and tooling commands are
still Rust-owned (batches 5–6), and the shipped binary is still the
Rust build until the batch 8 flip.

## What landed in the seed subject

`bootstrap/b4/seed_registry.zp` (new, imported by `seed_entry.zp`
after `seed_project.zp`), mirroring `native/src/cli.rs`,
`native/src/registry.rs`, `native/src/registry_index.rs`,
`native/src/project.rs` and `native/src/new_project.rs` at the audited
base. `seed_project.zp` now delegates registry resolution
(lock/update/lock-migrate/install) and `registry:` templates here.

- `search <query>` / `info <name>` `[--json] [--registry <url>]
  [--offline] [--refresh] [--require-signature]` — index parsing and
  validation (required fields, checksum, yanked boolean, dependencies,
  metadata bounds, keywords, known permissions, official boolean,
  name/version rules, duplicates), latest-non-yanked selection,
  official/exact/substring/keyword/description ranking, yanked-aware
  version listing, signature policy, cached-index fallback.
- `add <name>[@<req>] [dir] [--yes] [--json] [--no-install]
  [--registry <url>]` and legacy `add <name> <ver> [dir]` —
  backtracking dependency resolution (accumulated requirements,
  yanked excluded, cycle/conflict diagnostics, deterministic order),
  near-match suggestions, permission gate over the resolved graph,
  manifest edit with snapshot/restore on failure, re-lock, install.
- `remove <name> [dir] [--json] [--registry <url>]` — manifest edit
  preserving other lines, re-lock with restore on failure, cache
  pruning, extracted-package removal (`.zepa/packages`, legacy
  `.zap/packages`).
- `publish --dry-run [dir] [--json] [--registry <url>]` — library-only
  validation (required fields, publish name/version, SPDX license,
  repository URL, `src/main.zp`, `[permissions]` required, no path
  dependencies), capability scan of `src/main.zp`, deterministic ustar
  `.pkg` (sorted entries, mode 0644, zero uid/gid/mtime), registry PR
  metadata JSON, already-published refusal, unreachable-index warning.
  Plain `publish` keeps the Phase 1 message.
- `registry check|fetch|cache|gc|cache list|cache verify|serve|
  publish|trust list|add|remove|credential list|set|remove` — index
  validation, local fetch, package caching, cache listing/verification
  (rehash), GC of `.tmp`/unreferenced files, trust policy and
  credential store (config file, legacy fallback, default origin
  always trusted, tokens never printed).
- `new registry:<package>[@<version>]` templates — exact/latest
  resolution, checksum-verified extraction with the batch3 ustar
  guards, `{{name}}` substitution, staged rename, permissions
  reported but not granted, template code never executed.
- `lock`/`update`/`lock-migrate`/`install` resolve registry
  dependencies against a local index (`ZEPA_REGISTRY_INDEX` or the
  `--registry` source threaded through add/remove).
- `doctor` scope line now says frontend + project + registry; Rust
  still owns lsp/web/db. Usage line lists the new commands.

`bootstrap/contracts/CLI_SURFACE_GAPS.tsv` shrinks by the six
batch-4 rows (`add`, `remove`, `publish`, `search`, `info`,
`registry`); only web/tooling rows remain.

## Local boundary (declared, never silent)

The seed has **no network primitive** — no HTTP client, no TLS, no TCP
listener in the owned runtime or VM manifest. Everything local works:
local index files and `file://` sources, package artifacts from local
paths (relative to the index), the on-disk index cache read side,
trust/credential config, cache list/verify/gc, publish dry-run
packing. Every HTTP(S) fetch, upload and serve path fails closed with
a message naming the missing primitive instead of pretending:

- `search`/`info`/`add`/`lock`/`install`/`new registry:` against the
  default HTTPS index fail closed (trust is still checked first, so an
  untrusted origin is refused as untrusted, and insecure `http://` is
  refused exactly like Rust unless `ZEPA_ALLOW_INSECURE_HTTP=1` — and
  even then the missing primitive fails the fetch).
- `registry fetch <https-url>`, `registry publish <url> …` (after
  trust, transport and checksum checks) and `registry serve` (after
  the token/signing-secret env checks) fail closed the same way.
- A cached remote index (written earlier by the Rust CLI) is still
  consumed: offline mode and fetch failure fall back to it with a
  warning, corrupt/mismatched entries are discarded with a warning.
  The seed never populates the index cache, because only a remote
  fetch writes it.

A network primitive batch is owed before the flip; until then the
seed registry is a local-registry implementation, not a remote one.

## Declared divergences

- No stdin primitive: `add` cannot prompt for permissions, so a
  resolved graph declaring permissions requires `--yes` in both text
  and JSON modes (Rust prompts on a TTY in text mode; its JSON mode
  already requires `--yes` with the same message).
- No clock primitive: cached-index `age_seconds` is reported as 0 and
  `stale` as true whenever a cached index is used; the warning line
  says the cached index is being used and why. The TTL fresh-cache
  shortcut therefore never skips the (failing) fetch attempt the way
  Rust's does; the observable result is the same index with an extra
  warning.
- No OpenPGP verifier (same as Rust today): signature policy is
  identical, including fail-closed malformed/required cases and
  `unverified` status for valid armor.
- `read_bytes` caps at 8 MiB: package archives above 8 MiB fail
  closed (Rust allows 16 MiB); cache-list sizes are measured by
  reading the file, so an over-cap entry errors.
- `list_dir` caps at 64 entries: cache/gc walks fail closed with a
  read error on a directory with more than 64 entries.
- No `lstat`/canonicalize: symlinked publish files, cache entries and
  extracted-template targets cannot be refused the way Rust refuses
  them.
- JSON is parsed by a bounded parser in the seed subject (wrapped
  values, so null/false/0 stay distinct in the owned C
  representation); invalid-JSON error details are seed wording after
  the same `registry index JSON is invalid:` prefix Rust uses.
- Legacy zap warnings are leading `warning: …` lines, not a
  process-global once-set.
- Python-host seed producer bug (found by this batch): a function
  whose first statement is a `while` loop miscompiles in
  `host/zepa-bootstrap` (loop back-edge jumps to the entry label,
  re-storing params from an empty stack — `stack underflow`). The
  owned `c_backend.zp` handles it. `reg_json_skip_ws` carries a
  leading statement as a workaround; keep a statement before any
  leading `while` loop in the seed subject until the host producer
  is fixed.

## Evidence (Linux, this tree)

- Gate `scripts/bootstrap/verify_b4_seed_registry.sh` drives a seed
  binary as a black box against a local registry fixture
  (`index.json` + ustar `.pkg` artifacts): search/info ranking,
  yanked handling, signature policy, HTTPS/insecure/untrusted
  fail-closed paths, cached-index fallback and corruption discard,
  legacy + resolving add (transitive lockfile v2, cache, extraction,
  permissions gate, failure restore), remove with pruning,
  lock/update/install/lock-migrate against a local index, publish
  dry-run (artifact checksum, metadata, already-published, capability
  scan, license/path-dependency refusals), registry
  check/fetch/cache/list/verify/gc/trust/credential/serve/publish,
  registry templates, honest doctor/usage. Results recorded in the
  batch README.
- Batch3 gate `verify_b4_seed_project.sh` re-run with updated
  expectations (untrusted HTTPS index refusal, registry-template
  HTTPS fail-closed).
- Fixpoint re-run with the enlarged subject is required before any
  push (seed2.c == seed3.c is the criterion); see batch README for
  the recorded run.
- Windows branches unverified locally; CI Linux+Windows required
  after apply-check on current master (which has moved:
  http_serve/argon2id/TCP — note the TCP driver on master may change
  the network-primitive picture and must be re-checked at apply
  time). One push, one CI wait, per plan.
