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
  `ZEPA_BOOTSTRAP_BIN` က)၊ `driver check|build|run|test <file.zp>` —
  driver envelope shape/status/exit code ကို seed pipeline ပေါ်မှာ
  (bytecode artifact ပဲ၊ typed-IR artifact မပါ)။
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
  (seed syntax + style), formatting, document symbol, workspace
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

## b1/b2/driver core တွေကို ဘာလို့ import မလုပ်တာလဲ

Seed frontend slice နဲ့ compile ရပေမယ့် `none`/`false`/`0`
ကွဲတဲ့ Rust host value model အတွက် ရေးထားတာပါ။ Owned C
runtime က bare long သုံးခဲ့တယ် (false/none/0 က 0 တစ်ခုတည်း)၊
ဒါကြောင့် native-compiled b1 parser က `say 1` လို trivial
source ကိုတောင် `inconsistent dedent at line 1` လို့ မှားပြောခဲ့တယ်
(`indentation_stack_find` က 0 ပြန်ပြီး `0 == none` ဖြစ်လို့)၊
`json()` ကလည်း false/none ကို 0 လို့ render လုပ်လို့
AST/typed-IR/driver artifact တွေ ပျက်ခဲ့တယ်။ Tagged values က
owned runtime မှာ ဝင်ပြီးပြီ (SELF_HOSTING_TAGGED_VALUES_MM.md
ကြည့်ပါ)၊ native-compiled parser/typecheck/driver က seed VM နဲ့
semantic ကိုက်တာ gate harness မှာ သက်သေပြပြီးသား — ဒီ surface ကို
rewire + re-gate မလုပ်မချင်း driver/bootstrap artifact တွေက
seed-frontend scope ဖြစ်ပြီး label တပ်ထားဆဲပါ။ Rename တစ်ခုတော့
လုပ်ခဲ့တယ် — b2 `diagnostic()` → `typecheck_diagnostic()`
(owned C backend မှာ `diagnostic` builtin arity နဲ့ တိုက်လို့)။

## ကြေညာထားတဲ့ divergence တွေ

- LSP: အပေါ်က capability trim၊ diagnostics က seed syntax/style
  ပဲ (type diagnostic မပါ)၊ publishDiagnostics မှာ document
  version 0 ကို absent လို့ သဘောထားတယ်၊ symbol က top-level
  declaration ပဲ (nested
  children မပါ)။
- `bootstrap ast` statement shape နဲ့ `typed-ir` node တွေက
  canonical B0/Rust-reference artifact မဟုတ်ပါ။
- `driver check` က syntax-only၊ build/run/test artifact မှာ
  typed-IR artifact မပါ၊ envelope မှာ `scope: seed_frontend`
  ပါတယ်။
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
seed binary ကို subject အဖြစ်)၊ batch3/4 project/registry gate
တွေနဲ့ seed fixpoint — ရလဒ်ကို batch README မှာ မှတ်ထားတယ်။
Windows branch တွေ (binary-mode stdio, `.exe` candidate) ကို
local မစမ်းရသေးပါ — current master ပေါ် apply-check ပြီးရင် CI
Linux+Windows, push တစ်ခု၊ gate တွေကို fixpoint gate ဘေးမှာ
wire လုပ်ရမယ်။
