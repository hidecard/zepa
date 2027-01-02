# Self-Hosting Fixpoint — သက်သေနှင့် Flip စံနှုန်းများ

**အခြေအနေ: `self_hosted=false`။** ဤစာမျက်နှာသည် ဘာကို
သက်သေပြပြီးပြီ၊ ဘာကို မပြရသေးဘူး၊ flag ကို ဘယ်အခြေအနေတွင်သာ
ပြောင်းရမည်ကို တိတိကျကျ မှတ်တမ်းတင်သည်။ ၎င်းကိုယ်တိုင်
ဘာကိုမျှ မပြောင်းပါ။

## "Self-hosted" ဆိုသည်မှာ ဤနေရာတွင် ဘာကို ဆိုလိုရမည်

မတူညီသော ဆိုချက်နှစ်ခု ရောထွေးလေ့ရှိသည်:

1. **Seed compiler က မိမိကိုယ်ကို ပြန်ဆောက်သည်** — Zepa-owned
   seed chain (`bootstrap/b4/seed_main.zp` → `seed_entry.zp` →
   `seed_lowering.zp` + `c_backend.zp` + seed VM) က မိမိ source ကို
   C သို့ compile လုပ်ပြီး link လုပ်သည်၊ ရလာသော binary က
   ထိုအလုပ်ကိုပင် ထပ်လုပ်ပြီး emitted C byte-identical ဖြစ်သည်
   (seed2.c == seed3.c)။
2. **Shipped CLI သည် Zepa-owned ဖြစ်သည်** — ထုတ်ဝေထားသော
   `zepa` binary ၏ surface အပြည့်အစုံ (project/registry/LSP/
   `new`/`add`/`publish`/`http_serve`, package resolution,
   diagnostics parity) ကို Rust reference မဟုတ်ဘဲ Zepa code က
   ပိုင်သည်။

ဆိုချက် ၁ သည် M5 fixpoint ဖြစ်သည်။ ဆိုချက် ၂ သည် ယနေ့
မမှန်သေးသော်လည်း ကွာဟချက် ကျဉ်းလာပြီ: seed `doctor` က
`scope: seed_frontend+project+registry+tooling+web+db` ဟု
ကြေညာထားသော divergence များနှင့် report လုပ်ပြီး (registry
HTTP(S) fail closed, LSP provider diagnostic/formatting/symbols
သာ, dev/web/db seed VM + primitive များပေါ်တွင်), seed CLI
surface-gap စာရင်း
(`bootstrap/contracts/CLI_SURFACE_GAPS.tsv`) 0 row ဖြစ်ကာ
`bootstrap`/`driver` သည် owned parser/typecheck/driver core
များကို ပြေးသည် — သို့သော် shipped binary သည် Rust reference
မှ ဆောက်ထားဆဲ, driver status candidate/`delegation_ready:
false`, release artifact မည်သည်မျှ seed-built binary မဟုတ်ပါ။ Scope မသတ်မှတ်ဘဲ
`self_hosted=true` ဟု ပြောင်းခြင်းသည် ဆိုချက် ၂ ကို
အတည်ပြုရာရောက်သောကြောင့် flip အတွက် ဆိုချက် ၂ ပြည့်စုံရန်
သို့မဟုတ် flag ၏ အဓိပ္ပာယ်ကို ရှင်းလင်းစွာ ကျဉ်းမြောင်းသတ်မှတ်ရန်
(ပိုင်ရှင် ဆုံးဖြတ်ချက်၊ `bootstrap/contracts/VERSIONS.toml` တွင်
flag နှင့်အတူ မှတ်တမ်းတင်ရန်) လိုအပ်သည်။

## ရှိပြီးသား သက်သေ

- M5 master ပေါ် ရောက်ပြီး (`5ecd317`, 2026-12-29): dynamic owned
  C runtime, `list_dir` (manifest 63), seed `build` က
  `process_run(..., 120000)` ဖြင့် `cc` ကို ခေါ်သည်၊ lowering
  class/fall-off (opcode 77), configurable `process_run` deadline။
  Partial B4 (Linux+Windows, macOS မပါ, budget ထပ်ဖြည့်ရန် မရှိ)
  သည် v2.14.0 line တွင် CI 22/22 အောင်ခဲ့သည်; ၎င်းသည် B4
  သက်သေဖြစ်ပြီး fixpoint သက်သေ မဟုတ်ပါ။
- Landing မတိုင်မီ local Linux fixpoint (2026-12-29, integrated
  tree `44cd91b9`): seed2 acceptance failures=0, seed3 acceptance
  failures=0, seed2.c == seed3.c byte-identical
  (sha256 `b9b2877e…`, 3,494,358 bytes), ထိုစက်ပေါ်တွင်
  seed2/seed3 binary များလည်း byte-identical။ Harness verdict
  သည် `INCOMPLETE F8`: repo M2–M4/B4 gate များကို seed2/seed3
  နှင့် မစမ်းရသေးဘဲ Linux စက်တစ်လုံးတည်း၊ landing မတိုင်မီ
  tree ပေါ်တွင်သာ ဖြစ်သည်။

- Batch 2–6 + tagged values + native rewire (2027-01-01, master
  `56d4ad1`, CI #1459 green Linux+Windows): seed subject သည်
  project/registry/tooling/web/db ကို ဖုံးအုပ်ပြီး CLI surface
  gap 0 row, manifest 86, tagged 64-bit value များ, owned
  b1/b2/driver core များ seed ထဲတွင် native-compile; local
  fixpoint seed2.c == seed3.c byte-identical (emitted-C
  395,226 line)။ Seed fixpoint gate ကို CI B4 job တွင်
  ချိတ်ထားပြီး (Linux+Windows matrix, target အလိုက်
  evidence.json artifact)။

## Flip audit (2027-01-01, v2.16.0 prep) — မရသေးပါ

`self_hosted=false` ဆက်ရှိသည်။ ဆိုချက် ၁ သက်သေ အားကောင်း
သော်လည်း ဆိုချက် ၂ မပြည့်စုံပါ။ Update 2027-01-02: v2.16.0 ထုတ်ပြီး (tag `f38ffa2`, CI #1466 green 22/22 Linux+Windows), shipped CLI သည် Rust reference; `self_hosted=false` ဆက်ရှိ။ ကျန်သည်များ အစဉ်လိုက်:
(a) current-master CI fixpoint `evidence.json` ကို platform အလိုက်
ဖတ်ပြီး Linux နှင့် Windows နှစ်ခုလုံးတွင် seed2==seed3 status
အတည်ပြုရန် (fixpoint job skipped/cancelled ဖြစ်သော green run
သည် သက်သေ မဟုတ်ပါ); (b) ဤ master တွင် seed2 နှင့် repo
gate များ; (c) shipped-artifact switch — mechanism ရောက်ပြီး
(release workflow seed build + parity gate, `docs/RUST_FREE_SHIPPED_BINARY_MM.md` ကြည့်ပါ); publish လုပ်ထားသော seed-built release + downloaded-asset smoke ကျန်သေး; (d) budget ရှိလာသောအခါ macOS
fixpoint/B4/asset (ထိုအချိန်အထိ partial စကားလုံး); (e) batch
တစ်ခုတည်းတွင် EN+MM docs flip အပြည့်အစုံ။

## လိုအပ်နေသေးသော သက်သေ (အတိအကျ ကွာဟချက်များ)

1. Current-master CI run မှ fixpoint `evidence.json` status ကို
   platform အလိုက် ဖတ်ရန် (gate ချိတ်ပြီး; run အရောင်သာမက
   artifact verdict သည် သက်သေ)။
2. Runner/budget ရှိလာသောအခါ **macOS** fixpoint။ ထိုအချိန်အထိ
   စကားလုံးတိုင်းတွင် partial B4 ကဲ့သို့ Linux+Windows partial ဟု
   ပြောရမည်။
3. Repo gate များ (M2–M4 seed CLI, B4 evidence) ကို current
   master တွင် Python-produced seed1 သို့မဟုတ် pre-landing tree
   နှင့်သာမက **seed2** (self-built binary) နှင့် စမ်းရန်။
4. Shipped-CLI ownership scope ဆုံးဖြတ်ချက် (အထက်ဆိုချက် ၂) နှင့်
   ကြေညာထားသော seed divergence များ: reproducibility
   normalization မရှိ (binary byte-identity သည် platform အပေါ်
   မူတည်သော သက်သေ၊ emitted-C identity သည် စံနှုန်း), MSVC
   discovery မရှိ, env builtin မရှိ (`--cc` သည် override surface)။
5. Flag နှင့် batch တစ်ခုတည်းတွင် docs flip: README/README_MM,
   CURRENT_STATUS_EN/MM, FAQ_EN/MM, `VERSIONS.toml`, seed `doctor`
   output, org docs/profile — surface တိုင်း၊ EN+MM။

## Gate

```bash
ZEPA_RUN_FIXPOINT=1 bash scripts/bootstrap/seed_self_build_gate.sh
# သို့မဟုတ် ရှိပြီးသား seed1 ဖြင့် တိုက်ရိုက်:
ZEPA_SEED1_BIN=/path/to/seed1 bash scripts/bootstrap/verify_b4_seed_fixpoint.sh
```

Exit 0 = seed2.c == seed3.c byte-identical နှင့် seed2/seed3 က
direct acceptance smoke အောင်သည်; 1 = regression/mismatch;
3 = blocked (seed/cc မရှိ, သို့မဟုတ် fixpoint မrun ရသေး)။
Gate သည် `evidence.json` (hash များ, platform, seed1 provenance)
ကို ရေးသည်။ Seed1 provenance ကို ရိုးသားစွာ မှတ်တမ်းတင်သည်:
Python-host-produced seed1 သည် bootstrap input ဖြစ်ပြီး
self-host သက်သေ မဟုတ်ပါ — သက်သေသည် seed2 မှ စတင်သည်။

## Flip စည်းမျဉ်း

`self_hosted` ကို အောက်ပါတို့ ပါဝင်သော batch တွင်သာ ပြောင်းပါ:
ထို master ပေါ် CI fixpoint သက်သေ (အနည်းဆုံး Linux+Windows,
macOS ကို ရိုးသားစွာ ဖော်ပြရန်), seed2 repo-gate ရလဒ်များ,
scope ဆုံးဖြတ်ချက်, EN+MM docs sweep အပြည့်အစုံ။ Local pass,
B4 pass, သို့မဟုတ် release ရက်စွဲသည် flip အခြေအနေ မဟုတ်ပါ။
