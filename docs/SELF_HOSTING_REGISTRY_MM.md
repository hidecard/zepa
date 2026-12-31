# Self-hosting batch 4: seed registry (local pre-do)

Full self-host plan (`~/workspace/zepa-full-selfhost/PLAN.md`) batch 4
ကို batch3 project-core tree ပေါ်မှာ လုပ်ထားတာပါ။
**ဒီ batch မှာ push မလုပ်ပါ၊ local ပဲ။**
`self_hosted` က `false` ပဲ ဆက်ရှိပါတယ် — LSP, web/db, tooling
command တွေက Rust ပိုင်ဆိုင်မှုအောက်မှာပဲ ရှိသေးတယ်
(batch 5–6)၊ shipped binary ကလည်း batch 8 flip မလုပ်ခင်အထိ
Rust build ပဲ ဖြစ်ပါတယ်။

## Seed subject ထဲ ရောက်လာတာတွေ

`bootstrap/b4/seed_registry.zp` (အသစ်၊ `seed_entry.zp` က
`seed_project.zp` နောက်မှာ import လုပ်တယ်) — audited base က
`native/src/cli.rs`, `native/src/registry.rs`,
`native/src/registry_index.rs`, `native/src/project.rs`,
`native/src/new_project.rs` ကို mirror လုပ်ထားတယ်။
`seed_project.zp` က registry resolution
(lock/update/lock-migrate/install) နဲ့ `registry:` template တွေကို
ဒီဖိုင်ဆီ delegate လုပ်ပါတယ်။

- `search <query>` / `info <name>` `[--json] [--registry <url>]
  [--offline] [--refresh] [--require-signature]` — index parsing +
  validation (required field, checksum, yanked boolean, dependency,
  metadata bound, keyword, known permission, official boolean,
  name/version rule, duplicate), latest-non-yanked ရွေးချယ်မှု,
  official/exact/substring/keyword/description ranking, yanked
  ပါတဲ့ version listing, signature policy, cached-index fallback။
- `add <name>[@<req>] [dir] [--yes] [--json] [--no-install]
  [--registry <url>]` နဲ့ legacy `add <name> <ver> [dir]` —
  backtracking dependency resolution (requirement စုစည်းမှု,
  yanked ဖယ်ထား, cycle/conflict diagnostic, deterministic
  order), near-match suggestion, resolved graph တစ်ခုလုံးပေါ်
  permission gate, failure မှာ snapshot/restore နဲ့ manifest
  edit, re-lock, install။
- `remove <name> [dir] [--json] [--registry <url>]` — ကျန်တဲ့
  line တွေ မပျက်အောင် manifest edit, failure မှာ restore နဲ့
  re-lock, cache pruning, extracted package ဖယ်ရှားမှု
  (`.zepa/packages`, legacy `.zap/packages`)။
- `publish --dry-run [dir] [--json] [--registry <url>]` —
  library-only validation (required field, publish name/version,
  SPDX license, repository URL, `src/main.zp`, `[permissions]`
  မဖြစ်မနေ, path dependency မရ), `src/main.zp` capability scan,
  deterministic ustar `.pkg` (sorted entry, mode 0644, zero
  uid/gid/mtime), registry PR metadata JSON, already-published
  refusal, index မရောက်ရင် warning။ သာမန် `publish` က Phase 1
  message အတိုင်း ဆက်ရှိတယ်။
- `registry check|fetch|cache|gc|cache list|cache verify|serve|
  publish|trust list|add|remove|credential list|set|remove` —
  index validation, local fetch, package caching, cache
  listing/verification (rehash), `.tmp`/unreferenced file GC,
  trust policy + credential store (config file, legacy fallback,
  default origin အမြဲ trusted, token ဘယ်တော့မှ မပြ)။
- `new registry:<package>[@<version>]` template — exact/latest
  resolution, batch3 ustar guard တွေနဲ့ checksum-verified
  extraction, `{{name}}` substitution, staged rename, permission
  ကို ပြပေမယ့် grant မလုပ်, template code ဘယ်တော့မှ မ run။
- `lock`/`update`/`lock-migrate`/`install` က registry dependency
  တွေကို local index (`ZEPA_REGISTRY_INDEX` ဒါမှမဟုတ် add/remove
  က thread လုပ်ပေးတဲ့ `--registry` source) နဲ့ resolve လုပ်တယ်။
- `doctor` scope line က frontend + project + registry လို့
  ပြောပါတယ်၊ Rust က lsp/web/db ဆက်ပိုင်တယ်။ Usage line မှာ
  command အသစ်တွေ ပါလာတယ်။

`bootstrap/contracts/CLI_SURFACE_GAPS.tsv` က batch-4 row ခြောက်ခု
(`add`, `remove`, `publish`, `search`, `info`, `registry`)
လျော့သွားပြီး web/tooling row တွေပဲ ကျန်ပါတယ်။

## Local boundary (ကြေညာထားတယ်၊ တိတ်တိတ်မလုပ်ပါ)

Seed မှာ **network primitive မရှိပါ** — HTTP client, TLS, TCP
listener တစ်ခုမှ owned runtime / VM manifest မှာ မရှိဘူး။
Local လုပ်လို့ရသမျှ အကုန်လုပ်တယ်: local index file နဲ့
`file://` source, local path က package artifact (index နဲ့
relative), on-disk index cache read side, trust/credential
config, cache list/verify/gc, publish dry-run packing။
HTTP(S) fetch, upload, serve path တိုင်းက မရှိတဲ့ primitive ကို
နာမည်တပ်ပြောပြီး fail closed လုပ်ပါတယ်၊ ဟန်မဆောင်ပါ:

- Default HTTPS index နဲ့ `search`/`info`/`add`/`lock`/`install`/
  `new registry:` က fail closed ဖြစ်တယ် (trust ကို အရင်
  စစ်တယ်၊ ဒါကြောင့် untrusted origin က untrusted အဖြစ်
  refuse ခံရပြီး insecure `http://` က Rust အတိုင်း
  `ZEPA_ALLOW_INSECURE_HTTP=1` မဟုတ်ရင် refuse ခံရတယ် —
  ခွင့်ပြုထားရင်တောင် primitive မရှိလို့ fetch fail ဖြစ်တယ်)။
- `registry fetch <https-url>`, `registry publish <url> …`
  (trust, transport, checksum စစ်ပြီးမှ), `registry serve`
  (token/signing-secret env စစ်ပြီးမှ) က အဲဒီလိုပဲ fail closed
  ဖြစ်တယ်။
- Cache ထဲက remote index (Rust CLI က အရင်ရေးထားတာ) ကိုတော့
  ဆက်သုံးတယ်: offline mode နဲ့ fetch failure မှာ warning နဲ့
  fallback လုပ်ပြီး corrupt/mismatched entry တွေကို warning နဲ့
  discard လုပ်တယ်။ Seed က index cache ကို ဘယ်တော့မှ
  မဖြည့်ပါ၊ remote fetch ကပဲ ရေးတာမို့လို့ပါ။

Flip မလုပ်ခင် network primitive batch တစ်ခု ကျန်ပါသေးတယ်၊
အဲဒီအချိန်အထိ seed registry က local-registry implementation
ဖြစ်ပြီး remote မဟုတ်ပါ။

## ကြေညာထားတဲ့ divergence တွေ

- Stdin primitive မရှိ: `add` က permission အတွက် prompt
  မလုပ်နိုင်လို့ permission ကြေညာထားတဲ့ resolved graph က
  text/JSON နှစ်မျိုးလုံးမှာ `--yes` လိုတယ် (Rust က text mode
  TTY မှာ prompt လုပ်ပြီး JSON mode မှာတော့ အဲဒီ message
  အတိုင်းပဲ `--yes` လိုပြီးသား)။
- Clock primitive မရှိ: cached index သုံးရင် `age_seconds` ကို
  0, `stale` ကို true လို့ ပြတယ်၊ warning line က cached index
  သုံးနေတယ်ဆိုတာ ပြောပါတယ်။ TTL fresh-cache shortcut က
  Rust လို (fail ဖြစ်မယ့်) fetch attempt ကို ဘယ်တော့မှ
  မကျော်လို့ ရလဒ်က index အတူတူပဲ၊ warning တစ်ခု ပိုပါတယ်။
- OpenPGP verifier မရှိ (Rust မှာလည်း အခုထိ မရှိ): signature
  policy အတူတူပဲ၊ malformed/required fail-closed နဲ့ valid
  armor အတွက် `unverified` status ပါပါတယ်။
- `read_bytes` cap 8 MiB: 8 MiB ထက်ကြီးတဲ့ package archive က
  fail closed ဖြစ်တယ် (Rust က 16 MiB ရတယ်), cache-list size
  ကို file ဖတ်ပြီး တိုင်းလို့ over-cap entry က error ဖြစ်တယ်။
- `list_dir` cap 64 entry: entry 64 ထက်များတဲ့ directory မှာ
  cache/gc walk က read error နဲ့ fail closed ဖြစ်တယ်။
- `lstat`/canonicalize မရှိ: symlinked publish file, cache
  entry, extracted-template target တွေကို Rust လို refuse
  မလုပ်နိုင်ပါ။
- JSON ကို seed subject ထဲက bounded parser နဲ့ parse လုပ်တယ်
  (wrapped value မို့ owned C representation မှာ null/false/0
  ကွဲပြားနေတယ်), invalid-JSON error detail က Rust သုံးတဲ့
  `registry index JSON is invalid:` prefix နောက်မှာ seed
  wording ဖြစ်ပါတယ်။
- Legacy zap warning တွေက process-global once-set မဟုတ်ဘဲ
  ရှေ့ဆုံးက `warning: …` line တွေ ဖြစ်ပါတယ်။
- Python-host seed producer bug (ဒီ batch က တွေ့တာ): ပထမ
  statement က `while` loop ဖြစ်တဲ့ function က
  `host/zepa-bootstrap` မှာ miscompile ဖြစ်တယ် (loop back-edge
  က entry label ကို ခုန်ပြီး param တွေကို empty stack ကနေ
  ပြန် store လုပ်တယ် — `stack underflow`)။ Owned
  `c_backend.zp` က ကိုင်တွယ်နိုင်တယ်။ `reg_json_skip_ws` မှာ
  workaround အဖြစ် leading statement တစ်ခုထားတယ်၊ host
  producer မပြင်ရသေးခင် seed subject မှာ leading `while`
  loop ရှေ့မှာ statement တစ်ခု အမြဲထားပါ။

## Evidence (Linux, ဒီ tree)

- Gate `scripts/bootstrap/verify_b4_seed_registry.sh` က seed
  binary ကို local registry fixture (`index.json` + ustar
  `.pkg` artifact) နဲ့ black box အဖြစ် drive လုပ်တယ်:
  search/info ranking, yanked handling, signature policy,
  HTTPS/insecure/untrusted fail-closed path, cached-index
  fallback + corruption discard, legacy + resolving add
  (transitive lockfile v2, cache, extraction, permission gate,
  failure restore), pruning နဲ့ remove, local index နဲ့
  lock/update/install/lock-migrate, publish dry-run (artifact
  checksum, metadata, already-published, capability scan,
  license/path-dependency refusal), registry
  check/fetch/cache/list/verify/gc/trust/credential/serve/publish,
  registry template, honest doctor/usage။ ရလဒ်တွေကို batch
  README မှာ မှတ်ထားတယ်။
- Batch3 gate `verify_b4_seed_project.sh` ကို expectation
  အသစ်တွေနဲ့ ပြန် run ထားတယ် (untrusted HTTPS index refusal,
  registry-template HTTPS fail-closed)။
- Push မလုပ်ခင် enlarged subject နဲ့ fixpoint ပြန် run ရမယ်
  (seed2.c == seed3.c က criterion), recorded run ကို batch
  README မှာ ကြည့်ပါ။
- Windows branch တွေ local မှာ မစစ်ရသေးပါ၊ current master
  (ရွေ့သွားပြီ: http_serve/argon2id/TCP — master က TCP driver
  က network-primitive အခြေအနေကို ပြောင်းနိုင်လို့ apply
  လုပ်ချိန်မှာ ပြန်စစ်ရမယ်) ပေါ် apply-check လုပ်ပြီးမှ CI
  Linux+Windows လိုပါတယ်။ Plan အတိုင်း push တစ်ခု၊ CI
  စောင့်ချိန် တစ်ခု။
