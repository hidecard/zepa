# Rust မပါသော Shipped Binary — အစီအစဉ်နှင့် အကောင်အထည်

**အခြေအနေ: mechanism အကောင်အထည်ဖော်ပြီး၊ release မထွက်သေးပါ။**
`self_hosted=false` အတိုင်းပဲ ရှိသေးသည်။ ဒီစာမျက်နှာသည် shipped
`zepa` binary ကို Rust ဖြင့်မဟုတ်ဘဲ seed chain ဖြင့် build ရန်
အစီအစဉ်၊ အကောင်အထည်ဖော်ပြီးသည့်အရာများနှင့် release တင်နိုင်သည့်
အခြေအနေအတိအကျကို မှတ်တမ်းတင်ထားသည်။

## ဆုံးဖြတ်ချက်

Shipped binary သည် **seed2** ဖြစ်သည် —
`bootstrap/b4/seed_main.zp` ကို seed1 က compile လုပ်ပြီး
(owned lowering + owned C backend emit၊ `cc` ဖြင့် link)
ရရှိသောဖိုင်ဖြစ်သည်။ Shipped binary နှင့် ၎င်း၏ runtime ထဲတွင်
Rust လည်းမပါ၊ Python လည်းမပါ။ Rust သည် reference oracle
အဖြစ် repo ထဲတွင်ကျန်ပြီး ၎င်း၏ test suite နှင့် CLI behaviour
ကို seed နှင့် တိုင်းတာသည်။

Chain ကို ရိုးသားစွာ ဖော်ပြရလျှင် —

1. **seed1** ကို Python bootstrap host
   (`host/zepa-bootstrap/produce_zepa_seed.py`) က ထုတ်သည်။
   ၎င်းသည် bootstrap *input* သာဖြစ်ပြီး self-host proof မဟုတ်ပါ။
2. **seed2** ကို seed1 က Zepa seed subject မှ compile လုပ်သည်။
   ၎င်းသည် shipped binary ဖြစ်သည်။
3. **seed3** ကို seed2 က subject တူမှ compile လုပ်သည်။
   `seed2.c == seed3.c` byte-identical မဖြစ်လျှင် release ကို
   ငြင်းပယ်သည် (ship လုပ်မည့် compiler အပေါ် fixpoint)။

## အကောင်အထည်ဖော်ပြီးသည်များ

| အပိုင်း | ဖိုင် |
|---|---|
| Seed release build (seed1 → seed2 shipped → seed3 fixpoint၊ acceptance smoke၊ dependency audit၊ `evidence.json`) | `scripts/build_seed_release_binary.sh` |
| CLI parity gate (Rust reference vs seed-built — exit code၊ stdout၊ stderr၊ file tree) | `scripts/bootstrap/verify_seed_cli_parity.sh` |
| Declared divergence contract (ratchet — row များ လျော့သာလျော့ရမည်) | `bootstrap/contracts/CLI_PARITY_DIVERGENCES.tsv` |
| Release workflow — `seed-parity` job (Linux+Windows) က Rust-free `build` job ကို gate လုပ်သည် | `.github/workflows/release.yml` |
| Windows link hygiene — shipped exe သည် MinGW runtime DLL မလိုရန် `-static-libgcc` | `bootstrap/b4/seed_entry.zp`၊ `host/zepa-bootstrap/c_backend.py` |

Release flow —

- `quality` — Rust reference tests/lint/audit (oracle)၊ မပြောင်းပါ။
- `seed-parity` (Linux + Windows) — Rust reference build၊ seed
  release binary build၊ parity gate နှင့် seed2 repo gates (F8)
  ကို shipped candidate အပေါ် run သည်။ Undeclared divergence
  ရှိလျှင် release ပိတ်သည်။ **Silent Rust fallback မရှိပါ** —
  Rust ပြန် ship ရန် workflow ကို မြင်သာအောင် revert ရမည်။
- `build` (Linux + macOS + Windows) — cargo မပါ။ Python (seed1
  host) + `cc` သာ။ seed2 ကို `bin/zepa[.exe]` အဖြစ် package
  လုပ်ပြီး `RELEASE.txt` တွင် builder မှတ်ကာ archive ထဲတွင်
  `SEED_EVIDENCE.json` ထည့်သည်။
- Signing/manifest/publish job များ မပြောင်းပါ။ Windows target
  label `x86_64-pc-windows-msvc` သည် toolchain မဟုတ်ဘဲ platform
  ကိုသာ ဆိုလိုတော့သည် (seed exe ကို MinGW `cc` ဖြင့် in-box
  `winsqlite3.dll`/`ws2_32` နှင့် link ထားသည်)။

## Parity gate စည်းမျဉ်း

- Corpus သည် seed usage line ထဲက command အားလုံးနှင့် edge case
  များ (args မပါ၊ unknown command၊ bad/type-bad source၊ LSP
  initialize) ကို လွှမ်းခြုံသည်။
- Case တိုင်းတွင် binary နှစ်ခုစလုံးကို fixture tree မိတ္တူအသစ်
  ထဲတွင် run ပြီး exit code၊ stdout၊ stderr၊ ရလာသော file path
  နှင့် text content များ တူရမည်။
- Normalization သည် identity သာဖြစ်သည် — sandbox/binary path၊
  `(native)`/`(seed)` version suffix၊ JSON/text scope label၊
  CRLF။ Semantics ကို ဘယ်တော့မှ normalize မလုပ်ပါ။
- ကွာခြားမှုကို fix လုပ်ရမည် သို့မဟုတ်
  `CLI_PARITY_DIVERGENCES.tsv` တွင် class + reason ဖြင့် declare
  လုပ်ရမည်။ Declare လုပ်ထားသော case က တူလာလျှင် row ကို
  batch တူထဲတွင် မဖျက်မချင်း gate fail ဖြစ်သည်။ Declare
  လုပ်ခြင်းသည် parity မဟုတ်ပါ — user မြင်ရမည့် shipped-surface
  ကွာခြားမှုများဖြစ်သည်။

ပထမဆုံး တိုင်းတာမှု (Linux, 2027-01-02, ဒီ implementation) —
**case 73 ခု — 39 ခု exact match, 34 ခု declared divergence,
0 failed။** အောက်ပါ default-parameter နှင့်
`url_parse`/`config_dir`/`config_path` language-feature break
များကို seed lowering/VM နှင့် C backend နှစ်ခုလုံးတွင် fix
လုပ်ပြီး (builtin manifest 89) `run-greet` နှင့် `run-builtins`
row များ ဖျက်လိုက်သဖြင့် ထို batch တွင် **41 ခု exact match,
32 ခု declared, 0 failed** ဖြစ်ရမည် (Linux တွင် batch
evidence ဖြင့် verify လုပ်ပြီး၊ Windows leg အတွက် Windows CI
က proof ဖြစ်သည်)။ TSV က source of truth ဖြစ်သည်။ Class
များ —

- **language-feature**: အထက်ပါ fix ပြီးနောက် declared မရှိတော့ပါ
  — default parameter value များ seed VM နှင့် C backend
  နှစ်ခုလုံးတွင် အလုပ်လုပ်သည် (`examples/default_parameters.zp`
  seed binary တွင် run နိုင်သည်)၊ `url_parse`/`config_dir`/
  `config_path` guest builtin များ ရှိလာပြီး
  (`scripts/p3_smoke.zp` pass ဖြစ်သည်)။
- **typecheck-scope**: seed `check <file>` သည် frontend-only
  ဖြစ်ပြီး Rust ငြင်းသော type error ကို လက်ခံသည် (seed
  `driver check` ကတော့ typecheck လုပ်သည်)။
- **help-text / doctor-scope**: one-line seed usage နှင့် seed
  doctor scope vs full Rust help/native doctor။
- **registry-network**: seed တွင် registry HTTP(S) fail closed
  (local index/file source အလုပ်လုပ်သည်)၊ Rust က fetch လုပ်သည်။
- **lsp-providers**: seed LSP က diagnostics/formatting/symbols
  သာ ကြေညာသည်။
- **diagnostic-wording / json-schema / artifact-schema /
  test-surface**: exit code တူသော်လည်း wording၊ key order၊
  field များ၊ typed-IR candidate schema 4 vs reference schema 1၊
  test output format ကွာသည်။
- **seed-superset** (seed က ပိုလုပ်နိုင်သည်၊ break မဟုတ်):
  `run` argv passthrough၊ `test` file args၊ `build <file.zp>`
  native link၊ repo cwd ပြင်ပတွင် standalone `driver`။

## Shipped seed binary ၏ runtime dependency များ

System C runtime၊ SQLite — `libsqlite3.so.0` (Linux)၊ in-box
`winsqlite3.dll` (Windows)၊ in-box `libsqlite3` (macOS)၊
Windows တွင် `ws2_32`။ Build script က `ldd` / `objdump` DLL
imports / `otool` ဖြင့် audit လုပ်ပြီး MinGW runtime DLL သို့မဟုတ်
missing library ရှိလျှင် fail closed ဖြစ်သည်။
`zepa build <file.zp>` အတွက် user `cc`/`gcc`/`clang` ထပ်လိုသည်
(declared seed scope၊ MSVC ကို named error ဖြင့် ငြင်းသည်)။

## မသက်သေပြရသေးသည်များ

1. **Seed-built release မထွက်သေးပါ။** Workflow အသစ်၏ ပထမ tag
   run ကသာ သက်သေဖြစ်သည်။ Asset များ ရှိလာပြီး downloaded
   archive မှ smoke test မလုပ်မချင်း claim 2 သည်
   mechanism-ready သာဖြစ်ပြီး done မဟုတ်ပါ။
2. **macOS** — build job က seed build ကြိုးစားမည်ဖြစ်သော်လည်း
   macOS parity leg နှင့် fixpoint evidence မရှိသေးပါ (runner
   budget)။ Partial wording အတိုင်း ထားရမည်။
3. **Parity သည် corpus parity သာ** ဖြစ်ပြီး input အားလုံးအပေါ်
   proof မဟုတ်ပါ။
4. Binary byte-reproducibility ကို မဆိုပါ။ Emitted-C identity
   ကသာ fixpoint criterion ဖြစ်သည်။

## Flip rule (မပြောင်း)

`self_hosted` ကို နောက် batch တွင်သာ flip ရမည် — published
seed-built release (Linux+Windows assets + downloaded-asset
smoke)၊ ထို run မှ per-platform parity + fixpoint evidence၊
EN+MM docs sweep အပြည့်အစုံ ပါဝင်ရမည်။ ဒီ implementation batch
က တမင် မ flip ပါ။
