# Self-hosting batch 5: seed LSP/tooling (local pre-do)

Full self-host plan (`~/workspace/zepa-full-selfhost/PLAN.md`) batch 5
ကို batch4 registry tree ပေါ်မှာ လုပ်ထားတာပါ။
**ဒီ batch မှာ push မလုပ်ပါ၊ local ပဲ။**
`self_hosted` က `false` ပဲ ဆက်ရှိပါတယ် — `dev`/`web`/`db` က
Rust ပိုင်ဆိုင်မှုအောက်မှာပဲ ရှိသေးတယ် (batch 6)၊ shipped binary
ကလည်း batch 8 flip မလုပ်ခင်အထိ Rust build ပဲ ဖြစ်ပါတယ်။

## Primitives အရင်

LSP အတွက် stdio လိုပါတယ်၊ owned runtime မှာ မရှိခဲ့ပါ —
`lsp_core.zp` က `stdin_read_line`/`stdin_read_exact`/
`stdout_write`/`stdout_flush` နဲ့ `codepoints` ရှိတယ်လို့ ယူဆပြီး
ရေးထားပေမယ့် Rust evaluator မှာပဲ ရှိခဲ့တယ်။ ဒီ batch မှာ
ငါးခုလုံးကို owned C backend (`bootstrap/b4/c_backend.zp`)၊
Python host backend (`host/zepa-bootstrap/c_backend.py`)၊ seed VM
delegation (`bootstrap/b3/vm.zp`) ထဲ ထည့်ပါတယ် — builtin
manifest parity 77 → 82။ Semantics က Rust အတိုင်း — line read က
LF/CRLF ဖယ်ပြီး EOF မှာ `none` ပြန်တယ်၊ exact read က byte
အရေအတွက်အတိအကျ (LSP Content-Length unit) ဖတ်ပြီး partial
ဖြစ်ရင် fail တယ်၊ 8 MiB cap၊ Windows မှာ framing byte-exact
ဖြစ်အောင် stream တွေကို binary mode တစ်ခါ ပြောင်းပါတယ်။

## Seed subject ထဲ ရောက်လာတာတွေ

`bootstrap/b4/seed_tooling.zp` (အသစ်၊ `seed_entry.zp` က
`seed_registry.zp` နောက်မှာ import လုပ်တယ်) — audited base က
`native/src/cli.rs`, `bootstrap.rs`, `lsp.rs`, `project.rs`
`run_conformance` ကို mirror လုပ်ထားတယ်။

- `inspect --bytecode <file.json>` — Rust rendering အတိအကျ
  (kind/schema/count, `%04d` instruction, sorted key)၊ tagged
  `reg_json_*` parser က bool/null ကို ခွဲထားပေးတယ်။
- `async-check` — owned VM async/await slice ကို အရင် သက်သေပြပြီး
  Rust ready line အတိအကျ ထုတ်တယ်။
- `bootstrap status|vm-demo` — artifact shape အတိအကျ၊
  `bootstrap tokens <file>` — owned b1 lexer artifact
  (`zepa.token_stream` schema 1)၊ `bootstrap diagnostics <file>` —
  seed diagnostic ကို `zepa.diagnostics` shape နဲ့၊ exit 0 အမြဲ၊
  `bootstrap ast|typed-ir <file>` — seed-frontend statement
  artifact, `scope: seed_frontend` လို့ label တပ်ထားတယ်
  (typed-ir က candidate schema 4, owned b2 core လိုပဲ)။
- `driver status` — boundary JSON အတိအကျ (seed path က
  `ZEPA_BOOTSTRAP_BIN` က၊ candidate/`delegation_ready: false` ပဲ)၊
  `driver check|build|run|test <file.zp>` — owned
  `compiler_driver.zp` ရဲ့ `driver_command` ကိုယ်တိုင်ကို seed ထဲမှာ
  native-compiled run တယ် (reference CLI ကလည်း module တူတူကို
  သူ့ evaluator ပေါ် run တာပါ) — parse + typecheck + typed-IR
  promotion + lowering + VM execution, envelope အတိအကျ
  typed-IR + bytecode artifact နဲ့ (check က typed-IR ပဲ), scope
  field မပါ၊ `status != ok` ဆို `ZEPA-DRIVER-004` ကို stderr ပို့ပြီး
  exit 1။ `driver check` က type diagnostic ရှိရင်လည်း fail
  တော့တယ် (`driver_typecheck_source` က typed-IR artifact ထဲက
  diagnostic ကို လျစ်လျူမရှုတော့ဘူး၊ check နဲ့ build က ill-typed
  source မှာ သဘောတူတယ်)။
- `conformance [dir]` — P0-01 port အပြည့် — manifest, native
  binary candidate, legacy Python, normalized-stdout SHA-256,
  policy decision, line shape အတိအကျ။
- `explain route <path> [dir] [--json]` — Web route explanation
  (batch 6 surface ကို ကြိုလုပ်တာ) — batch3 project core နဲ့
  manifest/web validation, `routes()` ကို seed VM ပေါ် run,
  route-table validation နဲ့ `:param`/`*wildcard` matching ကို
  Rust evaluator က port လုပ်ထားတယ်။
- `lsp` — stdio JSON-RPC server။ `seed_main` က exact form ကို
  line dispatch မတိုင်ခင် ကြားဖြတ်လို့ framing byte တွေ stdout ကို
  မပျက်ဘဲ ရောက်တယ်။ Framing/lifecycle/incremental sync က
  `lsp_core.zp` က၊ ဒီ batch မှာ publish/pull diagnostics အစစ်
  (b1 parser + b2 typecheck + style), formatting, document symbol, workspace
  symbol ထည့်ပြီး advertised capability ကို လုပ်နိုင်တာနဲ့
  ကိုက်အောင် ဖြတ်ထားတယ်။ Completion/hover/definition/rename/
  codeAction/signatureHelp/references/documentHighlight/
  prepareRename ကို advertise မလုပ်ဘဲ `-32601` ပြန်တယ်။
- `doctor`/usage က frontend+project+registry+tooling လို့
  ပြောတော့တယ်၊ Rust က dev/web/db ကို ဆက်ပိုင်တယ်။

`bootstrap/contracts/CLI_SURFACE_GAPS.tsv` က ခုနစ်ကြောင်း
လျော့သွားတယ် (`inspect`, `lsp`, `async-check`, `driver`,
`bootstrap`, `conformance`, `explain`) — `dev`, `web`, `db` ပဲ
ကျန်တော့တယ်။

## Native core တွေ rewire လုပ်ပြီး (2027-01-01, master 5c10f01 ပေါ်)

`seed_tooling.zp` က `bootstrap/b4/compiler_driver.zp` ကို import
လုပ်တော့တယ် — b1 parser, b2 typecheck/typed-IR, b3 lower/VM နဲ့
driver က seed subject ထဲ ဝင်လာတယ် (ရှိပြီးသား seed chain နဲ့
function name တိုက်တာ မရှိဘူး)။ Tagged values မဝင်ခင်က ဒါ
မဖြစ်နိုင်ခဲ့ဘူး — owned C runtime က bare long သုံးခဲ့တယ်
(false/none/0 က 0 တစ်ခုတည်း)၊ native-compiled parser က trivial
source ကိုတောင် မှားပြောခဲ့တယ်။ Tagged values နဲ့ဆို core တွေက
native-compiled run ပြီး reference delegation နဲ့ အတိအကျ ကိုက်တယ်
— `driver_command` module တူတူပဲ ဖြစ်လို့ပါ။

Chain ကြီးလာတာနဲ့ seed subject က source line ~12.7k တိုးလာပြီး
(emitted C 237,392 → 395,226 line) seed က ကိုယ့်ကိုယ်ကို compile
လုပ်တာ အရင် OOM ဖြစ်ခဲ့တယ် (peak >5.5 GiB, no-GC runtime က
intermediate တိုင်းကို ထိန်းထားတယ်)။ Memory fix သုံးခု rewire နဲ့
အတူ ဝင်တယ်၊ semantics မပြောင်းဘူး — `seed_lowering_concat` က
in-place append လုပ်တယ် (left list ပြန်သုံးတဲ့နေရာမှာ copy variant
ထိန်းထား၊ concat နောက် length ပြန်ဖတ်တဲ့ jump target တွေကို
ကြိုတွက်ထား)၊ string literal tokenize/masking/formatting က
char-by-char concat အစား chunked slice + `join` တစ်ခါ၊ owned C
runtime က string တွေကို hash-cons လုပ်တယ် (Python host runtime
အတိုင်း၊ equality က value အတိုင်းပဲ ဖြစ်ပြီးသား)။ Seed self-emit
peak က အခု 2.74 GiB ပဲ။ Parser line တစ်ခုလည်း ပြောင်းတယ် —
`bootstrap/b1/parser.zp` ထဲက တစ်ခုတည်းသော
`return if … then … else …` ကို if/return ပြောင်းတယ်၊ Python seed
compiler က if-expression ကို lower မလုပ်နိုင်လို့ seed1 က parser ကို
compile လုပ်ရတော့မှာမို့ပါ။

## ကြေညာထားတဲ့ divergence တွေ

- LSP: အပေါ်က capability trim၊ diagnostics က b1 parser + b2
  typecheck + style၊ publishDiagnostics မှာ document
  version 0 ကို absent လို့ သဘောထားတယ်၊ symbol က top-level
  declaration ပဲ (nested children မပါ၊ line-classified ပဲ၊
  AST-derived မဟုတ်)။
- `bootstrap typed-ir` က b2 candidate schema 4 artifact ပါ၊
  reference-only schema 1 inference မဟုတ်ပါ၊ `bootstrap ast` က
  b1 parser artifact (canonical shape) ပါ။
- `driver run/test` က driver pipeline (lower + owned VM) နဲ့
  execute လုပ်တယ်၊ တခြား file import လုပ်တဲ့ source ကို resolve
  မလုပ်ဘူး — reference driver command နဲ့ boundary တူတူပဲ။
- `conformance`: Rust မှာ မရှိတဲ့ `process_run` capture cap နဲ့
  per-case deadline (`ZEPA_PROCESS_TIMEOUT_MS`, default 120 s)
  ပါတယ်။
- `explain route`: `routes()` က seed VM slice ပေါ် run တယ်၊
  callable handler က Rust `Value::show` အစား VM text form နဲ့
  render ဖြစ်တယ်။
- Error line တွေက Rust prefix (`Zepa inspect error: …`,
  `ZEPA-DRIVER-00x: …`) ထိန်းပြီး `seed_main` က stderr ကို
  ပို့ပေးတယ်။

## သက်သေ

Gate `scripts/bootstrap/verify_b4_seed_tooling.sh` (black-box,
seed binary ကို subject အဖြစ်၊ rewire နောက် seed2 မှာ 83/83 —
native AST/typed-IR shape, driver typed-IR+bytecode artifact,
driver check/build type-error reject, LSP type diagnostic အပါ)၊
seed fixpoint (seed2.c == seed3.c byte-identical, 395,226 line)။
Windows branch တွေ (binary-mode stdio, `.exe` candidate, seed C
ကြီးလာတာကို MSVC/MinGW link) ကို local မစမ်းရသေးပါ — current
master ပေါ် apply-check ပြီးရင် CI Linux+Windows, push တစ်ခု၊
gate တွေကို fixpoint gate ဘေးမှာ wire လုပ်ရမယ်။
`self_hosted` က `false` ပဲ။
