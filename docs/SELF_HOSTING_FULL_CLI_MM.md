# Full self-hosting: shipped CLI ကို Zepa seed ဖြင့် build လုပ်ခြင်း

ရည်မှန်းချက်: shipped `zepa` / `zepa.exe` (Linux + Windows) ကို Rust
reference မဟုတ်ဘဲ Zepa seed chain ဖြင့် build လုပ်ရန်။ အောက်ပါ
criterion အားလုံး မပြည့်စုံမချင်း `self_hosted` ကို `false` အတိုင်း
ထားမည်; တိုးတက်မှုတစ်စိတ်တစ်ပိုင်းကို seed scope ဟုသာ ဖော်ပြမည်။

## လက်ရှိအခြေအနေ

- Seed subject (`bootstrap/b4/seed_main.zp`) တွင် `run`, `build`
  (file -> C -> native link), `check`, `fmt`, `lint`, `test`, `doctor`
  တို့ seed-frontend scope ဖြင့် ပါဝင်သည်။ Fixpoint
  (seed2.c == seed3.c) ကို `verify_b4_seed_fixpoint.sh` ဖြင့် စစ်သည်။
- Shipped Rust CLI တွင် project/package/registry (`lock`, `add`,
  `remove`, `install`, `update`, `search`, `info`, `registry`, `new`,
  `init`, `clean`, `publish`), web/db (`dev`, `web`, `explain`, `db`),
  tooling (`lsp`, `inspect`, `driver`, `bootstrap`, `conformance`,
  `async-check`) တို့ ထပ်ပါသေးသည်။ ကျန်နေသော command တိုင်းကို
  `bootstrap/contracts/CLI_SURFACE_GAPS.tsv` တွင် pin လုပ်ထားသည်။
- Seed `build <file.zp>` နှင့် Rust `build [dir]` သည် command မတူပါ;
  shipped binary မပြောင်းမီ နှစ်မျိုးလုံး အလုပ်လုပ်ရမည်။
- ပျောက်နေသော seed primitive များ: env read, stderr, platform/exe
  suffix, binary IO, network, owned runtime ထဲ full stdlib။

## Gate များ

- `verify_b4_seed_fixpoint.sh`: seed1 -> seed2 -> seed3, emitted-C
  byte identity, seed2/seed3 acceptance။
- `verify_b4_seed2_repo_gates.sh` (F8): self-built seed2 binary ပေါ်
  တိုက်ရိုက် repo acceptance + CLI gap ratchet — gap command တစ်ခု
  အလုပ်စလုပ်လာလျှင် parity test ပါသော batch တွင်ပင် TSV row
  ဖယ်ရှားမှသာ gate pass မည်။ Gap ကျန်နေသရွေ့ `doctor` က
  `self_hosted: true` ဟု မပြောရ။

## Flip criterion (အားလုံးလိုအပ်, Linux + Windows)

1. Release packaging က seed-built binary ကို ship လုပ်ပြီး Rust က
   reference-only ဖြစ်ရမည်။
2. Fixpoint + F8 gate များ CI Linux/Windows တွင် green ဖြစ်ရမည်။
3. Gap TSV ဗလာဖြစ်ရမည်: documented command တိုင်း parity test နှင့်
   seed တွင် အလုပ်လုပ်ရမည်၊ သို့မဟုတ် owner approval ဖြင့် shipped
   surface မှ ဖယ်ရှားပြီး docs/help ကို release တစ်ခုတည်းတွင်
   update လုပ်ရမည်။
4. Version, doctor, help, README (EN+MM), VERSIONS.toml, org docs/
   profile, VS Code extension တို့ကို sweep တစ်ခုတည်းတွင် ပြောင်းပြီး
   platform scope (macOS runner budget စောင့်ဆိုင်း) ဖော်ပြရမည်။
