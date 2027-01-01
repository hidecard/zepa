# Full self-hosting: shipped CLI ကို Zepa seed ဖြင့် build လုပ်ခြင်း

ရည်မှန်းချက်: shipped `zepa` / `zepa.exe` (Linux + Windows) ကို Rust
reference မဟုတ်ဘဲ Zepa seed chain ဖြင့် build လုပ်ရန်။ အောက်ပါ
criterion အားလုံး မပြည့်စုံမချင်း `self_hosted` ကို `false` အတိုင်း
ထားမည်; တိုးတက်မှုတစ်စိတ်တစ်ပိုင်းကို seed scope ဟုသာ ဖော်ပြမည်။

## လက်ရှိအခြေအနေ

- Seed subject (`bootstrap/b4/seed_main.zp`) သည် CLI surface
  အပြည့်ကို လွှမ်းခြုံသည် — batch 2-6 (project/registry/tooling/
  web/db) + tagged values + native parser/typecheck/driver rewire
  တို့ 2027-01-01 တွင် land ဖြစ်ပြီး
  `bootstrap/contracts/CLI_SURFACE_GAPS.tsv` သည် 0 row ဖြစ်သည်။
  Declared divergence များ ကျန်သေးသည် (registry HTTP(S) fail
  closed၊ LSP providers diagnostics/formatting/symbols သာ၊
  dev/web/db seed VM + primitives၊ help/doctor wording)။
- Shipped-artifact switch mechanism land ဖြစ်ပြီ — release
  workflow က shipped binary ကို seed chain ဖြင့် build လုပ်ပြီး
  (`scripts/build_seed_release_binary.sh`၊ fixpoint-checked) CLI
  parity gate (`scripts/bootstrap/verify_seed_cli_parity.sh` +
  `bootstrap/contracts/CLI_PARITY_DIVERGENCES.tsv`) ဖြင့် gate
  လုပ်သည်။ Seed-built release မထွက်သေးပါ။ အစီအစဉ်၊ စည်းမျဉ်း၊
  မသက်သေပြရသေးသည်များ — `docs/RUST_FREE_SHIPPED_BINARY_MM.md`။

## Gate များ

- `verify_b4_seed_fixpoint.sh`: seed1 -> seed2 -> seed3, emitted-C
  byte identity, seed2/seed3 acceptance။
- `verify_b4_seed2_repo_gates.sh` (F8): self-built seed2 binary ပေါ်
  တိုက်ရိုက် repo acceptance + CLI gap ratchet။
- `verify_seed_cli_parity.sh`: Rust reference vs seed-built CLI
  case အလိုက် (exit code၊ stdout၊ stderr၊ file tree) —
  undeclared divergence fail၊ declared row များ လျော့သာလျော့ရမည်။
- `build_seed_release_binary.sh`: seed2 shipped candidate + seed3
  fixpoint + dependency audit — mismatch ရှိလျှင် ship ငြင်းသည်။

## Flip criterion (အားလုံးလိုအပ်, Linux + Windows)

1. Published release က seed-built binary ကို အမှန် ship လုပ်ရမည်
   (mechanism land ဖြစ်ပြီး၊ ပထမ tag run + downloaded-asset smoke
   ကျန်သေးသည်)။ Rust က reference-only ဖြစ်ရမည်။
2. Fixpoint + F8 gate များ CI Linux/Windows တွင် green ဖြစ်ရမည်။
3. Gap TSV ဗလာဖြစ်ရမည်: documented command တိုင်း parity test နှင့်
   seed တွင် အလုပ်လုပ်ရမည်၊ သို့မဟုတ် owner approval ဖြင့် shipped
   surface မှ ဖယ်ရှားပြီး docs/help ကို release တစ်ခုတည်းတွင်
   update လုပ်ရမည်။
4. Version, doctor, help, README (EN+MM), VERSIONS.toml, org docs/
   profile, VS Code extension တို့ကို sweep တစ်ခုတည်းတွင် ပြောင်းပြီး
   platform scope (macOS runner budget စောင့်ဆိုင်း) ဖော်ပြရမည်။
