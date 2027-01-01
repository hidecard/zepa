# Self-hosting batch 5: seed LSP/tooling (local pre-do)

Full self-host plan (`~/workspace/zepa-full-selfhost/PLAN.md`) batch 5,
on the batch4 registry tree. **No push in this batch; local only.**
`self_hosted` stays `false`: `dev`/`web`/`db` are still Rust-owned
(batch 6), and the shipped binary is still the Rust build until the
batch 8 flip.

## Primitives first

LSP needs stdio, and the owned runtime had none: `lsp_core.zp`
assumed `stdin_read_line`/`stdin_read_exact`/`stdout_write`/
`stdout_flush` plus `codepoints`, but only the Rust evaluator
implemented them. This batch adds all five to the owned C backend
(`bootstrap/b4/c_backend.zp`), the Python host backend
(`host/zepa-bootstrap/c_backend.py`) and the seed VM delegation
(`bootstrap/b3/vm.zp`); builtin manifest parity 77 → 82.
Semantics mirror Rust: line reads strip LF/CRLF and return `none`
at EOF, exact reads are byte-counted (the LSP Content-Length
unit) and fail on a partial read, 8 MiB caps, Windows streams are
switched to binary mode once so framing is byte-exact.

## What landed in the seed subject

`bootstrap/b4/seed_tooling.zp` (new, imported by `seed_entry.zp`
after `seed_registry.zp`), mirroring `native/src/cli.rs`,
`bootstrap.rs`, `lsp.rs` and `project.rs` `run_conformance` at the
audited base:

- `inspect --bytecode <file.json>` — exact Rust rendering
  (kind/schema/count, `%04d` instructions, sorted keys); the
  tagged `reg_json_*` parser keeps bool/null distinct.
- `async-check` — proves the owned VM async/await slice, then the
  exact Rust ready line.
- `bootstrap status|vm-demo` — exact artifact shapes;
  `bootstrap tokens <file>` — owned b1 lexer artifact
  (`zepa.token_stream` schema 1); `bootstrap diagnostics <file>` —
  seed diagnostics in the `zepa.diagnostics` shape, exit 0 always;
  `bootstrap ast|typed-ir <file>` — seed-frontend statement
  artifacts, labelled `scope: seed_frontend` (typed-ir is
  candidate schema 4, like the owned b2 core).
- `driver status` — exact boundary JSON (seed path from
  `ZEPA_BOOTSTRAP_BIN`); `driver check|build|run|test <file.zp>` —
  driver envelope shape/status/exit codes on the seed pipeline
  (bytecode artifact only, no typed-IR artifact).
- `conformance [dir]` — full P0-01 port: manifest, native binary
  candidates, legacy Python, normalized-stdout SHA-256, policy
  decisions, exact line shapes.
- `explain route <path> [dir] [--json]` — Web route explanation
  (batch 6 surface, pulled forward): manifest/web validation via
  the batch3 project core, `routes()` executed on the seed VM,
  route-table validation and `:param`/`*wildcard` matching ported
  from the Rust evaluator.
- `lsp` — stdio JSON-RPC server. `seed_main` intercepts the exact
  form before line dispatch so framing bytes reach stdout
  untouched. Framing/lifecycle/incremental sync come from
  `lsp_core.zp`; this batch adds real publish/pull diagnostics
  (seed syntax + style), formatting, document symbols and
  workspace symbols, and trims advertised capabilities to what is
  implemented. Completion/hover/definition/rename/codeAction/
  signatureHelp/references/documentHighlight/prepareRename are
  not advertised and answer `-32601`.
- `doctor`/usage now say frontend+project+registry+tooling; Rust
  still owns dev/web/db.

`bootstrap/contracts/CLI_SURFACE_GAPS.tsv` shrinks by seven rows
(`inspect`, `lsp`, `async-check`, `driver`, `bootstrap`,
`conformance`, `explain`); only `dev`, `web`, `db` remain.

## Why the b1/b2/driver cores are not imported

They compile through the seed frontend slice, but they are written
for the Rust host value model where `none`/`false`/`0` are
distinct. The owned C runtime used bare longs (false/none/0 shared
0), so the native-compiled b1 parser misdiagnosed trivial source
(`inconsistent dedent at line 1` for `say 1`, because
`indentation_stack_find` returns 0 and `0 == none`) and `json()`
rendered false/none as 0, corrupting AST/typed-IR/driver
artifacts. Tagged values have since landed in the owned runtime
(see SELF_HOSTING_TAGGED_VALUES_EN.md) and the native-compiled
parser/typecheck/driver now match the seed VM semantically on the
gate harness; driver/bootstrap artifacts here remain seed-frontend
scope and labelled until that surface is rewired and re-gated.
One rename landed anyway: b2 `diagnostic()` →
`typecheck_diagnostic()` (it collided with the `diagnostic`
builtin arity in the owned C backend).

## Declared divergences

- LSP: capability trim above; diagnostics are seed syntax/style
  only (no type diagnostics); document version 0 is treated as
  absent in publishDiagnostics;
  symbols are top-level declarations only (no nested children).
- `bootstrap ast` statement shapes and `typed-ir` nodes are not
  the canonical B0/Rust-reference artifacts.
- `driver check` is syntax-only; build/run/test artifacts omit
  the typed-IR artifact; envelope carries `scope: seed_frontend`.
- `conformance`: `process_run` capture caps and a per-case
  deadline (`ZEPA_PROCESS_TIMEOUT_MS`, default 120 s) where Rust
  has neither.
- `explain route`: `routes()` runs on the seed VM slice; callable
  handlers render as their VM text form, not Rust `Value::show`.
- Error lines keep Rust prefixes (`Zepa inspect error: …`,
  `ZEPA-DRIVER-00x: …`) and route to stderr via `seed_main`.

## Evidence

Gate `scripts/bootstrap/verify_b4_seed_tooling.sh` (black-box,
seed binary as subject) plus the batch3/4 project/registry gates
and the seed fixpoint; results recorded in the batch README.
Windows branches (binary-mode stdio, `.exe` candidates) are
unverified locally; CI Linux+Windows after apply-check on current
master, one push, gates wired next to the fixpoint gate.
