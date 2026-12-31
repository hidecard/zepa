# Self-hosting batch 3: seed project core (local pre-do)

Full self-host plan (`~/workspace/zepa-full-selfhost/PLAN.md`) batch 3
ကို batch2 primitives tree ပေါ်မှာ လုပ်ထားတာပါ။
**ဒီ batch မှာ push မလုပ်ပါ၊ local ပဲ။**
`self_hosted` က `false` ပဲ ဆက်ရှိပါတယ် — registry (batch 4),
LSP, web/db, tooling command တွေက Rust ပိုင်ဆိုင်မှုအောက်မှာပဲ
ရှိသေးတယ်၊ shipped binary ကလည်း batch 8 flip မလုပ်ခင်အထိ
Rust build ပဲ ဖြစ်ပါတယ်။

## Seed subject ထဲ ရောက်လာတာတွေ

`bootstrap/b4/seed_project.zp` (အသစ်၊ `seed_entry.zp` က import
လုပ်တယ်) — audited base က `native/src/cli.rs`,
`native/src/project.rs`, `native/src/new_project.rs` ကို mirror
လုပ်ပြီး batch2 primitives + b3 package helper
(`semver_satisfies`) ပေါ်မှာ တည်ဆောက်ထားတယ်:

- `new <dir>` — legacy complete Web project scaffold (file 15 ခု၊
  `create_web_project` ကနေ embed လုပ်ထား၊ package name က
  directory နာမည်ကနေ)။
- `new <name> [--template hello|cli|api|library] [--path <dir>]
  [--json]`, `new --list [--json]`, `new --help` — bundled
  template တွေ `native/templates/` ကနေ embed၊ slug validation,
  overwrite refusal, stable error code, `--json` မှာ JSON
  document တစ်ခု။ `registry:` template က batch-4 registry
  module ဆီ delegate လုပ်တယ်
  (`docs/SELF_HOSTING_REGISTRY_MM.md`)။
- `init <dir>` — generic project (`zepa.toml`, `main.zp`,
  `tests/smoke_test.zp`)၊ ရှိပြီးသား path ကို refuse။
- `check [--json] [dir|file.zp]` — project form: manifest syntax,
  `[permissions]`, `[database]`, package metadata, `[web]`,
  `[frontend]`, `[module]`, main file, lockfile canonicity,
  explicit-import graph (project-local, `modules/`, `lib/`,
  sibling, installed-package, dotted form, cycle detection),
  bounded static type check (unknown annotation, literal return
  mismatch — Rust message ပုံစံအတိုင်း), seed-frontend syntax
  diagnostics။ File form က ရှိပြီးသား seed behaviour အတိုင်း။
  JSON မှာ `"scope":"seed_frontend"` ဆက်ပါတယ်။
- `build [dir]` / `build --locked [dir]` — Rust project form
  (`built Zepa project: …`)။ Seed file form
  `build <file.zp> [--emit-c][-o][--cc][--emit-only]` လည်း
  ဆက်အလုပ်လုပ်တယ်၊ file-form flag ဒါမှမဟုတ် `.zp`
  positional ရှိရင် file form ကို ရွေးတယ်။ `build` semantic
  clash ကို form နှစ်ခုလုံး support လုပ်ပြီး ဖြေရှင်းထားတယ်။
- `lock [dir]` / `update [dir]` — canonical `zepa.lock` (offline
  မှာ v1 requirements-only, `[resolved]` ပါရင် v2), local-path
  dependency graph validation + cycle, legacy
  `zap.toml`/`zap.lock` read fallback + warning။
- `lock-migrate [dir]` — already-v2 နဲ့ registry dependency
  မရှိတဲ့ no-op တွေ၊ index မရှိရင် error၊ index-backed
  migration က batch-4 registry module (local index) နဲ့
  resolve လုပ်တယ်။
- `install [--locked] [dir]` — offline locked-cache path:
  lockfile validation, locked-set requirement check (b3 semver),
  cache SHA-256 verify, ustar `.pkg` extraction
  (`parse_ustar_package` mirror: checksum အရင်, header checksum,
  typeflag/link/mode guard, top-folder + safe-component rule,
  cap တွေ), `.zepa/packages/<name>-<version>/` ထဲ staged
  rename နဲ့ ထည့်တယ်။
- `clean [dir] [--json]` — `.zepa/{packages,cache,build,tmp}` နဲ့
  legacy `.zap/…` ဖျက်တယ်၊ empty parent cleanup, manifest
  လိုတယ်၊ root/home refusal, Rust JSON ပုံစံ။
- `doctor` scope line က batch 3 မှာ frontend + project core
  လို့ ပြောင်းပြီး (batch 4 မှာ registry ထပ်ပါလာတယ်) Rust က
  lsp/web/db ဆက်ပိုင်တယ်လို့ ပြောတယ်။
  Usage line မှာ command အသစ်တွေ ပါလာတယ်။

`bootstrap/contracts/CLI_SURFACE_GAPS.tsv` က batch-3 row ၇ ခု
(`lock`, `lock-migrate`, `clean`, `install`, `update`, `new`,
`init`) လျော့သွားတယ်။ မှတ်ချက်: အဲဒီ file က batch1 overlay
နဲ့ လာတာမို့ ဒီ tree မှာ merge အတွက် post-batch3 version ကို
ထည့်ထားတယ်။

## Offline boundary (ရှင်းရှင်းပြောထား၊ တိတ်တိတ်မလုပ်ပါ)

Batch 3 မှာ registry dependency တွေကို ရှိပြီးသား canonical
`zepa.lock` + verified cache ကနေပဲ resolve လုပ်တယ်။ Batch 4
(`docs/SELF_HOSTING_REGISTRY_MM.md`) က lock/update/lock-migrate/
install အတွက် local-index resolution နဲ့ registry template
တွေ ထပ်ထည့်တယ်၊ HTTP(S) fetch ကတော့ fail closed ဆက်ဖြစ်တယ်
(network primitive မရှိလို့)။

## Declared divergence တွေ

- `lstat`/canonicalize primitive မရှိလို့ symlinked
  `.zepa`/`.zap` state parent နဲ့ install destination ကို Rust
  လို refuse မလုပ်နိုင်သေးပါ။ Clean က known state path ၈ ခုပဲ
  ဖျက်တယ်၊ install က checksum verify ပြီးမှ ရေးပြီး staged
  rename သုံးတယ်။ Flip မလုပ်ခင် symlink primitive လိုတယ်။
- Owned C runtime မှာ `list_dir` က entry 64 cap ရှိတယ်၊
  directory probe တွေက batch လုပ်ပြီး ကျော်တယ်။ Windows မှာ
  (`exists()` က file-only) entry 64 ထက်များတဲ့ scaffold
  target က unreadable လို ထင်ရနိုင်တယ်၊ ဒါပေမယ့် scaffold
  write က ရှိပြီးသား target file မှန်သမျှ refuse လုပ်လို့
  ဘာမှ overwrite မဖြစ်ပါ။
- `read_bytes` က 8 MiB cap မို့ 8 MiB ထက်ကြီးတဲ့ install
  archive (Rust က 16 MiB ရ) က extraction မလုပ်ခင် fail
  closed ဖြစ်တယ်။
- Source validation က Rust call-graph type checker အပြည့်
  မဟုတ်သလို b2 typed-IR engine လည်း မဟုတ်ပါ: b2 ကို seed
  subject ထဲ import လုပ်ရင် single-global-scope name
  (`span` စသည်) collision ဖြစ်ပြီး fixpoint subject က
  ~6k line ကြီးသွားမယ်။ Bounded check + seed diagnostics ပဲ၊
  `seed_frontend` label နဲ့။
- Legacy-config warning တွေက process-global once-set မဟုတ်ဘဲ
  ရှေ့ဆုံး `warning: …` line တွေအဖြစ် ပြန်တယ်။
- C seed မှာ `write_text` failure က fatal (`zepa_fail`) မို့
  scaffold/install က parent/target ကို ကြိုစစ်တယ်၊ ဒါပေမယ့်
  mid-write I/O failure က error line ပြန်မယ့်အစား abort
  ဖြစ်နိုင်သေးတယ်။

## Evidence (Linux, ဒီ tree)

- Gate `scripts/bootstrap/verify_b4_seed_project.sh` က seed
  binary ကို black box အဖြစ် မောင်းတယ်: init/check/build/lock/
  update/install/clean lifecycle, check negative တွေ (unknown
  section, missing name/main, unknown annotation, return
  mismatch, syntax, missing import, stale lock), local-path
  dependency + cycle, registry offline v1 + index refusal,
  locked-cache ustar install + tamper + traversal refusal + cache
  miss, Web scaffold + lifecycle, bundled template ၄ ခုလုံး +
  list/JSON/error, build file form, unknown command, honest
  doctor။ Result တွေကို batch README မှာ မှတ်ထားတယ်။
- Push မလုပ်ခင် enlarged subject နဲ့ fixpoint ပြန်မောင်းရမယ်
  (seed2.c == seed3.c က criterion)၊ recorded run ကို batch
  README မှာ ကြည့်ပါ။
- Windows branch တွေ local မှာ unverified၊ current master
  (http_serve/argon2id/TCP နဲ့ ရွေ့သွားပြီ) ပေါ် apply-check
  လုပ်ပြီးရင် CI Linux+Windows လိုတယ်။ Plan အတိုင်း push
  တစ်ခု၊ CI wait တစ်ခု။
