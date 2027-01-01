# Self-hosting batch 6: seed dev/web/db (local pre-do)

Full self-host plan (`~/workspace/zepa-full-selfhost/PLAN.md`) batch 6 ကို
batch5 tooling tree ပေါ်မှာ လုပ်ထားပါတယ်။ **ဒီ batch မှာ push မလုပ်ပါ၊
local only ဖြစ်တယ်။** `self_hosted` က `false` ပဲ ဆက်ဖြစ်နေတယ် —
shipped binary က batch 8 flip မလုပ်မချင်း Rust build ပဲ ဖြစ်ပြီး
stdlib parity (batch 7) နဲ့ tagged values တွေလည်း ကျန်သေးတယ်။

## Primitive အရင်

`dev` အတွက် socket server လိုတယ်၊ owned runtime မှာ မရှိခဲ့ဘူး။
ဒီ batch မှာ `http_listen` / `http_accept_request` / `http_respond` /
`http_close` ကို owned C backend (`bootstrap/b4/c_backend.zp`)၊
Python host backend (`host/zepa-bootstrap/c_backend.py`) နဲ့ seed VM
delegation (`bootstrap/b3/vm.zp`) မှာ ထည့်ထားတယ်။ Builtin manifest
parity 82 → 86 ဖြစ်တယ်။ ဒါတွေက Rust `web_serve` surface အောက်က
seed-only primitive တွေ ဖြစ်တယ် (Rust evaluator မှာ `http_*` မရှိလို့
Rust host အောက်က `web_serve` က fail closed ဖြစ်တယ်) — `127.0.0.1`
ပဲ bind လုပ်တယ်၊ Rust request-parse limit တွေ (65536-byte cap၊
HTTP/1.0|1.1၊ lowercase header name၊ duplicate/transfer-encoding
rejection၊ content-length body၊ safe absolute path၊ 2 s timeout)
လိုက်နာတယ်၊ failure အစား result map ပြန်တယ်၊ handle ကို ပြန်မသုံးဘူး
(socket အများဆုံး 64 ခု)။ Windows မှာ `ws2_32` link လုပ်တယ်
(MSVC pragma + `compile_c` နဲ့ seed `build` link step နှစ်ခုလုံးမှာ
MinGW link flag)။

## Seed subject ထဲ ရောက်လာတာတွေ

- VM (`bootstrap/b3/vm.zp`): `web_serve(routes, port[, max])` ကို
  `vm_run` မှာ intercept လုပ်တယ် (guest handler ခေါ်ဖို့ program
  လိုလို့)။ Rust routing၊ `:param`/`*wildcard` matching၊ request map
  (`method/path/body/request_id/headers/params`)၊ response rendering
  (status/body/body_base64/content_type/headers၊ reserved-header
  rejection၊ Result ok/err response)၊ 400/404/405/500 error body နဲ့
  request-id rule တွေ ပါပါတယ်။ `web_static` / `web_static_spa`
  (percent-decode၊ safe relative path၊ extension allowlist၊ 2 MiB cap၊
  binary အတွက် base64)၊ `web_validate_request` (schema
  type/required/max_len၊ validation error code အတိအကျ)၊ Result value
  `ok`/`err`/`is_ok`/`is_err`/`unwrap` ကို tagged VM map အဖြစ်
  ထည့်ထားတယ်။
- Runner (`bootstrap/b4/runner_entry.zp`): import တွေကို importing
  file နဲ့ relative ဖြေရှင်းပြီး `.zp` suffix fallback ပါပါတယ်
  (scaffold `server.zp` က `"web"`, `"routes/routes"` import လုပ်တယ်)၊
  ပြီးမှ cwd (seed subject repo-root import)။ `dev` အောက်မှာ
  `web_static` root တွေ project dir နဲ့ ဖြေရှင်းနိုင်အောင် `base_dir`
  threading ပါပါတယ်။
- `bootstrap/b4/seed_web.zp` (အသစ်): `dev [dir]`၊ `web check [dir]`၊
  `web routes [dir] [--json]` ကို Rust `cli.rs` shape/prefix/exit code
  အတိုင်း လုပ်ထားတယ်။ Route loading ကို `explain route` နဲ့
  `tool_load_web_routes` ကနေ မျှသုံးတယ်။
- `bootstrap/b4/seed_db.zp` (အသစ်): `db check|plan|inspect|migrate`
  ကို `database.rs` အတိုင်း လုပ်ထားတယ် — config/default/env URL
  resolution၊ literal-only `export fn migration()` parsing (လုံးဝ
  execute မလုပ်ဘူး)၊ identifier/definition validation၊ deterministic
  SQL၊ checksum = sorted-key migration JSON ရဲ့ sha256၊ dependency
  ordering၊ legacy `__zap_migrations` dual-read + rename၊ ledger နဲ့
  transactional apply၊ drift detection၊ plan/inspect text နဲ့ JSON
  shape အတိအကျ။
- `doctor`/usage က frontend+project+registry+tooling+web+db လို့
  ပြောတယ်။

`bootstrap/contracts/CLI_SURFACE_GAPS.tsv` က နောက်ဆုံး row သုံးခု
(`dev`, `web`, `db`) လျော့ပြီး gap row မကျန်တော့ဘူး။ ဒါက
`self_hosted=true` ဖြစ်သွားတာ မဟုတ်ဘူး — batch 7 stdlib parity၊
tagged values၊ Windows CI evidence နဲ့ batch 8 ship flip တွေ
ကျန်သေးတယ်။

## ကြေညာထားတဲ့ divergence တွေ

- Bool/none/0 conflation (owned bare-long runtime): JSON `true` က
  number `1` အဖြစ် ရောက်လာတယ်၊ `json(false)` က `0` render ဖြစ်တယ်၊
  schema type `"bool"` က JSON boolean တွေနဲ့ match မဖြစ်နိုင်ဘူး။
  Tagged-values design note က fix path ဖြစ်တယ်။
- `db_open` က relative `.db`/`.sqlite`/`.sqlite3` path ပဲ လက်ခံတယ် —
  absolute project dir (သို့) `ZEPA_DATABASE_URL` က fail closed
  ဖြစ်တယ် (Rust က နှစ်ခုလုံး လက်ခံတယ်)။ ရှိပြီးသား database ပေါ်က
  read-only plan/inspect က read-write ဖွင့်တယ် (read-only primitive
  မရှိ)။ မရှိသေးတဲ့ database ကို လုံးဝ မဖန်တီးဘူး၊ Rust နဲ့ ကိုက်တယ်။
  `applied_at` က SQLite `strftime('%s','now')` သုံးတယ်
  (epoch-seconds text အတူတူပဲ)။
- `web_static` မှာ workspace confinement (သို့) symlink-escape check
  မရှိဘူး (seed `read_file` လိုပဲ)။ `dev` အောက်က ကျန် guest file IO
  က cwd-relative ပဲ။ Handler closure capture တွေကို လျစ်လျူရှုတယ်
  (handler name ပဲ)။ Request-id counter က `web_serve` call တိုင်းမှာ
  ပြန်စတယ်။ Handler output က request တိုင်းပြီးမှ flush ဖြစ်တယ်။
- Native-compiled guest program တွေ `web_serve`/`web_static`/
  `ok`/`err` ခေါ်တာက owned-C manifest ထဲ မရောက်သေးဘူး
  (batch 7 stdlib parity)။ Seed VM (`run`/`dev`) မှာတော့ အလုပ်လုပ်တယ်။
- Error line တွေက Rust prefix တွေ ဆက်သုံးပြီး `seed_main` ကနေ
  stderr ကို သွားတယ်။

## Evidence

Gate `scripts/bootstrap/verify_b4_seed_web_db.sh` (black-box seed
binary: scaffold၊ web check/routes၊ db check/plan/inspect/migrate
drift/unsafe/non-literal/env အပါအဝင်၊ guest web builtin တွေ၊
အမှန်တကယ် HTTP `dev` run) အပြင် batch3/4/5 gate တွေနဲ့ seed
fixpoint — ရလဒ်တွေကို batch README မှာ မှတ်ထားတယ်။ Windows
branch တွေ (winsock၊ `ws2_32` link) က local မှာ unverified ဖြစ်တယ်။
Current master ပေါ် apply-check လုပ်ပြီးမှ CI Linux+Windows၊ push
တစ်ကြိမ်၊ gate တွေကို fixpoint gate ဘေးမှာ wire လုပ်ရမယ်။
