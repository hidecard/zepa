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
  b1 parser diagnostics in the `zepa.diagnostics` shape, exit 0
  always; `bootstrap ast <file>` — the b1 parser artifact verbatim
  (schema 1, canonical statement/expression shapes, no scope
  label); `bootstrap typed-ir <file>` — the b2 typed-IR artifact
  verbatim (candidate schema 4, `candidate_only: true`, coverage
  `owned_ast_with_checker_inferred_types`; type diagnostics ride
  inside the artifact, a parse rejection is an error).
- `driver status` — exact boundary JSON (seed path from
  `ZEPA_BOOTSTRAP_BIN`, still candidate/`delegation_ready: false`);
  `driver check|build|run|test <file.zp>` — the owned
  `compiler_driver.zp` `driver_command` itself, native-compiled in
  the seed (the reference CLI runs the same module on its
  evaluator): parse + typecheck + typed-IR promotion + lowering +
  VM execution, exact envelope with typed-IR + bytecode artifacts
  (check: typed-IR only), no scope field, `status != ok` also
  prints `ZEPA-DRIVER-004` to stderr with exit 1. `driver check`
  now fails on type diagnostics too (`driver_typecheck_source`
  no longer ignores the diagnostics inside the typed-IR artifact,
  so check and build agree on ill-typed source).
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

## Native cores rewired (2027-01-01, on master 5c10f01)

`seed_tooling.zp` now imports `bootstrap/b4/compiler_driver.zp`,
pulling the b1 parser, b2 typecheck/typed-IR, b3 lower/VM and the
driver into the seed subject (zero function-name collisions with
the existing seed chain). That was impossible before tagged
values: the owned C runtime used bare longs (false/none/0 shared
0), so the native-compiled parser misdiagnosed trivial source
(`inconsistent dedent at line 1` for `say 1`) and `json()`
rendered false/none as 0. With tagged values the cores run
native-compiled and match the reference delegation exactly,
because it is literally the same `driver_command` module.

Joining the chain grew the seed subject by ~12.7k source lines
(emitted C 237,392 → 395,226 lines) and first OOMed the seed
compiling itself (>5.5 GiB peak, no-GC runtime retaining every
intermediate). Three memory fixes landed with the rewire, each
semantics-preserving: `seed_lowering_concat` appends in place
(copy variant kept where the left list is reused; jump-target
lengths precomputed where they were re-read after concat) —
copying the growing program list per function retained O(n²)
instruction arrays; string-literal tokenizing, diagnostic
masking and formatting build chunked slices + one `join` instead
of char-by-char concat (O(n²) retained intermediates on the
kilobyte-long runtime-string lines); the owned C runtime
hash-conses strings (one copy per distinct string, mirroring the
Python host runtime; equality was already by value). Seed
self-emit peak is now 2.74 GiB. One parser line also changed:
the sole `return if … then … else …` expression in
`bootstrap/b1/parser.zp` became if/return, because the Python
seed compiler cannot lower if-expressions and seed1 must compile
the parser now.

## Declared divergences

- LSP: capability trim above; diagnostics are b1 parser + b2
  typecheck + style; document version 0 is treated as
  absent in publishDiagnostics;
  symbols are top-level declarations only (no nested children,
  still line-classified, not AST-derived).
- `bootstrap typed-ir` is the b2 candidate schema 4 artifact,
  not the reference-only schema 1 inference; `bootstrap ast` is
  the b1 parser artifact (canonical shapes).
- `driver run/test` execute through the driver pipeline (lower +
  owned VM), so a source importing other files is not resolved —
  the same boundary as the reference driver command. Guest
  execution output is the VM output list inside the envelope.
- `conformance`: `process_run` capture caps and a per-case
  deadline (`ZEPA_PROCESS_TIMEOUT_MS`, default 120 s) where Rust
  has neither.
- `explain route`: `routes()` runs on the seed VM slice; callable
  handlers render as their VM text form, not Rust `Value::show`.
- Error lines keep Rust prefixes (`Zepa inspect error: …`,
  `ZEPA-DRIVER-00x: …`) and route to stderr via `seed_main`.

## Evidence

Gate `scripts/bootstrap/verify_b4_seed_tooling.sh` (black-box,
seed binary as subject; 83/83 on seed2 after the rewire,
including native AST/typed-IR shapes, driver typed-IR+bytecode
artifacts, driver check/build type-error rejection and LSP type
diagnostics) plus the seed fixpoint (seed2.c == seed3.c
byte-identical, 395,226 lines). Windows branches (binary-mode
stdio, `.exe` candidates, MSVC/MinGW link of the larger seed C)
are unverified locally; CI Linux+Windows after apply-check on
current master, one push, gates wired next to the fixpoint gate.
`self_hosted` stays `false`.
