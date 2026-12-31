# Zepa Standard Library Public Modules

**Verified baseline:** Zepa v2.11.18 development line
**ရည်ရွယ်ချက်:** Language user နှင့် package author များအတွက် public standard-library reference ဖြစ်ပြီး stability rule များကို ချိတ်ဆက်ထားသော policy က ပိုင်ဆိုင်သည်။
**လမ်းညွှန်:** [Documentation hub](DOCUMENTATION_NAVIGATION_MM.md) · [လေ့လာရေး guide](LEARN_ZEPA_MM.md) · [Syntax reference](SYNTAX_GUIDE.md) · [Language specification](LANGUAGE_SPEC_MM.md) · [Package author guide](PACKAGE.md) · [Stability policy](STDLIB_POLICY_MM.md)

Zepa ၏ standard library ကို အများပြည်သူအသုံးပြုနိုင်သော domain များအဖြစ် စနစ်တကျ ခွဲခြားထားပါသည်။ Runtime dispatch ကို compatibility အတွက် ဗဟိုမှ ဆက်လက်လုပ်ဆောင်သော်လည်း ဤ index သည် documentation၊ tooling နှင့် နောင်တွင် ထည့်သွင်းမည့် package modules များအတွက် တည်ငြိမ်သော public organization ကို သတ်မှတ်ပေးပါသည်။ Normative stability၊ deprecation၊ semver၊ platform၊ limit၊ timeout၊ error နှင့် schema-2 determinism-class rule များကို [standard-library stability policy](STDLIB_POLICY_MM.md) တွင် သတ်မှတ်ထားပါသည်။

| Public module | အသုံးပြုနိုင်သောအပိုင်း | အဓိက API များ |
|---|---|---|
| `text` | စာသားပြောင်းလဲခြင်းနှင့် စီမံခြင်း | `len`, `str`, `type`, `upper`, `lower`, `trim`, `split`, `join`, `contains`, `replace`, `char_at`, `substring`, `codepoints` |
| `math` | ကိန်းဂဏန်းလုပ်ဆောင်ချက်များ | `abs`, `min`, `max`, `pow`, `sqrt` |
| `collections` | List နှင့် map များ | `sum`, `range`, `keys`, `entries`, `enumerate`, `count`, `reverse`, `sort`, `get` |
| `filesystem` | ကန့်သတ်ထားသော text၊ line နှင့် Web asset I/O | `read_text`, `write_text`, `read_lines`, `write_lines`, `exists`, `file_metadata`, `atomic_write`, `web_static`, `web_static_spa` |
| `web` | Bounded typed request validation နှင့် Result-aware response boundary | `web_validate_request` |
| `json` | JSON ပြောင်းလဲခြင်းနှင့် runtime category စစ်ဆေးခြင်း | `json`, `from_json`, `from_json_typed` |
| `system` | Environment၊ configuration နှင့် path များ | `env`, `has_env`, `env_get`, `config_dir`, `config_path`, `stdin_read_line`, `stdin_read_exact`, `stdout_write`, `stdout_flush`, `path_join`, `basename`, `dirname`, `now`, `sleep` |
| `time` | UTC timestamp နှင့် sign ပါသော duration ခွဲခြမ်းခြင်း | `utc_now`, `duration_parts`, `duration_between` |
| `logging` | Deterministic structured log record နှင့် JSON line များ | `log_record`, `log_json` |
| `runtime` | Assertion၊ bounded memory diagnostics၊ lifecycle counter နှင့် capability reporting | `assert`, `memory_stats` |
| `async` | Deterministic executor-backed task၊ cancellation၊ timeout နှင့် capability reporting | `spawn`, `task_join`, `task_is_ready`, `task_cancel`, `task_join_timeout`, `async_capabilities` |
| `network` | URL စီမံခြင်း၊ ကန့်သတ်ထားသော HTTP request နှင့် local server | `url_parse`, `url_encode`, `url_decode`, `http_get`, `http_request`, `http_serve_once`, `web_serve`, `http_serve`, `http_serve_options`, `tcp_exchange`, `tcp_exchange_b64`, `tcp_open`, `tcp_send`, `tcp_send_b64`, `tcp_recv`, `tcp_recv_b64`, `tcp_close` |
| `process` | Shell မသုံးသော process execution | `process_run` |
| `crypto` | Argon2id password hashing, CSPRNG bytes နှင့် binary auth helper များ (base64 in/out) | `password_hash`, `password_verify`, `password_needs_rehash`, `random_bytes`, `sha256_b64`, `hmac_sha256_b64`, `pbkdf2_hmac_sha256_b64`, `sha1_b64`, `xor_bytes_b64` |

Public builtin အားလုံးသည် argument များကို တိကျစွာ စစ်ဆေးပြီး မမှန်ကန်သော input များကို မျက်ကွယ်မပြုဘဲ structured runtime error ပြန်ပေးပါသည်။ `runtime` domain တွင် fail-fast validation အတွက် `assert(condition, message)` နှင့် live object၊ object allocation/deallocation၊ validation/cleanup lifecycle၊ logical budget၊ value-size limit နှင့် deferred capability fields များပါသော `memory_stats()` ကို ပေးထားပါသည်။ `memory_stats()` သည် `cycle_policy=explicit_clear_object_fields` ကိုလည်း ဖော်ပြသည်။ Logical budget failure များသည် stable `ZEPA-MEMORY-001` diagnostic ကို အသုံးပြုပါသည်။ Public weak reference များကို unsupported နှင့် tracing collection ကို not implemented ဟု ဖော်ပြထားပါသည်။ Public builtin boundary များသည် oversized သို့မဟုတ် အလွန်နက်ရှိုင်း/စက်ဝိုင်းပါသော value graph များကို deterministic အတိုင်း ငြင်းပယ်ပါသည်။ Filesystem၊ JSON နှင့် HTTP response operation များတွင် 8 MiB safety limit ကို အသုံးပြုပါသည်။ `web_static` သည် requested asset ကို သတ်မှတ်ထားသော root အတွင်းတွင်သာ ချုပ်ထားပြီး text asset ကို တိုက်ရိုက်ပြန်ပေးကာ supported binary asset များကို bounded base64 response boundary မှတစ်ဆင့် ပြန်ပေးပါသည်။ `web_static_spa(asset, root, fallback)` သည် asset ရှိလျှင် ထို asset ကို serve လုပ်ပြီး မရှိလျှင် validated fallback document ကို serve လုပ်သဖြင့် JavaScript toolchain ကို run မလုပ်ဘဲ React/Vue/Svelte client-side route များကို explicit လုပ်နိုင်ပါသည်။ `web_validate_request(body, schema)` သည် bounded JSON object သို့မဟုတ် map ကို လက်ခံပြီး schema field 64 ခုအထိ ကန့်သတ်ကာ declared primitive type များကို စစ်ဆေးပါသည်။ Unknown/missing field များကို reject လုပ်ပြီး request error အတွက် `ResultOk` သို့မဟုတ် bounded `ResultErr` map ကို ပြန်ပေးပါသည်။ Native Web server သည် safe Result error များကို JSON response အဖြစ် centrally ပြောင်းပေးပြီး direct response-map compatibility ကို ဆက်လက်ထိန်းထားပါသည်။ URL input များကို 8 KiB အထိသာ ခွင့်ပြုပါသည်။ `process_run` သည် shell interpretation မလုပ်ဘဲ program ကို တိုက်ရိုက်ခေါ်ယူပြီး text command နှင့် text argument list ကိုသာ လက်ခံကာ UTF-8 stdout/stderr ကို ဖမ်းယူပါသည်။ Output 1 MiB ကျော်လျှင် ငြင်းပယ်ပါသည်။ Deadline ကို ပြင်ဆင်နိုင်ပါသည်- `process_run(command, args, timeout_ms)` တွင် optional positive integer millisecond deadline (cap 3600000) ပေးနိုင်ပြီး ၎င်းသည် `ZEPA_PROCESS_TIMEOUT_MS` environment variable (legacy `ZAP_PROCESS_TIMEOUT_MS`) ထက် ဦးစားပေးပါသည်။ နှစ်ခုစလုံး မရှိပါက deadline သည် 10000 ms ဖြစ်ပြီး ကျော်လွန်ပါက `process_run exceeded the N second limit` (whole-second မဟုတ်ပါက `millisecond`) ဖြင့် fail ဖြစ်ပါသည်။ HTTP request များသည် `http` နှင့် `https` URL များကိုသာ လက်ခံပြီး connect၊ read နှင့် write timeout များကို ကန့်သတ်ထားပါသည်။ `http_serve_once` သည် `127.0.0.1` loopback တွင် bind လုပ်ကာ request တစ်ခုတည်းကိုသာ serve ပြီး request 64 KiB၊ response 8 MiB နှင့် wait time 10 စက္ကန့် ကန့်သတ်ချက်များကို အသုံးပြုပါသည်။ Stdio primitive များသည် protocol server များအတွက် ဖြစ်သည်- `stdin_read_line()` သည် newline မပါသော စာကြောင်းတစ်ကြောင်း (input ကုန်လျှင် `none`) ပြန်ပေးသည်၊ `stdin_read_exact(n)` သည် UTF-8 byte အတိအကျ `n` ခု (LSP Content-Length unit; input သန့်ရှင်းစွာ ကုန်လျှင် `none`၊ တစ်ဝက်တစ်ပျက် ဖတ်ရလျှင် error) ပြန်ပေးသည်၊ `stdout_write(text)` သည် newline မထည့်ဘဲ raw byte ရေးပြီး byte အရေအတွက် ပြန်ပေးသည်၊ `stdout_flush()` သည် flush လုပ်သည်။ Call တစ်ခုချင်းစီ 8 MiB အထိ ကန့်သတ်ထားပြီး လေးခုလုံး untrusted mode တွင် ပိတ်ထားသည်။ `env_get` သည် process environment ကို မပြောင်းလဲဘဲ default text တန်ဖိုး ပြန်ပေးပါသည်။ `config_dir` သည် Unix-like system များတွင် XDG configuration စည်းမျဉ်း၊ macOS တွင် `Application Support` နှင့် Windows တွင် `APPDATA`/`LOCALAPPDATA` ကို အသုံးပြုပါသည်။ `config_path` သည် relative file name တစ်ခုတည်းကိုသာ လက်ခံပြီး path separator နှင့် traversal component များကို ငြင်းပယ်ပါသည်။ `time` API များသည် UTC နှင့် integer millisecond precision ကို အသုံးပြုပါသည်။ `utc_now()` သည် `unix_seconds` နှင့် `unix_millis` ကို ပြန်ပေးသည်။ `duration_parts(milliseconds)` သည် sign ကို ထိန်းသိမ်းထားသော `days`၊ `hours`၊ `minutes`၊ `seconds`၊ `millis` နှင့် `milliseconds` များကို ပြန်ပေးသည်။ `duration_between(end_millis, start_millis)` သည် စစ်ဆေးထားသော `end_millis - start_millis` ကွာခြားချက်ကို ခွဲခြမ်းပေးသည်။ Overflow ဖြစ်ပါက wrap မလုပ်ဘဲ runtime error ပြန်ပေးပါသည်။ `logging` API များသည် pure record builder များဖြစ်ပါသည်။ `log_record(level, message, fields)` သည် `level`၊ `message` နှင့် `fields` ပါသော map ကို ပြန်ပေးပြီး `log_json(level, message, fields)` သည် field name များကို အက္ခရာစဉ်အလိုက် စီထားသော canonical JSON line တစ်ကြောင်းကို ပြန်ပေးပါသည်။ Level များကို `trace`၊ `debug`၊ `info`၊ `warn` နှင့် `error` များသာ ခွင့်ပြုထားပြီး message ကို 8 KiB၊ fields ကို 64 ခု၊ field name ကို 256 bytes နှင့် encoded output ကို 64 KiB အထိ ကန့်သတ်ထားပါသည်။ ဤ API များသည် process stream များသို့ တိုက်ရိုက်မရေးသဖြင့် output သည် deterministic ဖြစ်ပြီး application က မိမိလိုအပ်သော sink ကို ရွေးချယ်နိုင်ပါသည်။

Async domain သည် context-owned executor-backed `ScheduledFuture` များကို အသုံးပြုသော language-level task facade ကို ပေးထားပါသည်။ `async_capabilities()` သည် ဘယ်အလုပ်က deterministic၊ worker-backed၊ bounded၊ cancellable၊ deferred သို့မဟုတ် unsupported ဖြစ်သည်ကို report လုပ်ပေးပြီး runtime-state scheduling၊ cooperative language cancellation နှင့် poll-budget timeout များကို ဖော်ပြပါသည်။ Typed resource-limit preflight ကို enforce လုပ်ထားပြီး ၎င်းသည် descriptive သာဖြစ်ကာ worker၊ network သို့မဟုတ် process operation တစ်ခုမျှ မစတင်ပါ။ Public catalog သည် deterministic ဖြစ်ပါသည်။ Builtin တစ်ခုစီသည် တစ်ကြိမ်သာ ပါဝင်ပြီး domain တစ်ခုတည်းနှင့်သာ သက်ဆိုင်ပါသည်။ Native runtime ထဲတွင် tooling နှင့် tests များအသုံးပြုသော catalog ပါရှိသဖြင့် documentation နှင့် implementation တို့ကို တစ်ပြေးညီ ထိန်းသိမ်းနိုင်ပါသည်။

```zepa
let endpoint = url_parse("https://example.com:8443/api?q=zepa")
say endpoint["host"]
say url_encode("a b/c")

let result = process_run("printf", ["zepa"])
say result["success"]
say result["stdout"]

let fallback = env_get("ZEPA_OPTIONAL_SETTING", "default")
let settings = config_path("settings.json")

let current = utc_now()
let elapsed = duration_between(current["unix_millis"], current["unix_millis"] - 1500)
say elapsed["milliseconds"]

let event = log_record("info", "server started", {"port": 8080, "mode": "dev"})
say log_json(event["level"], event["message"], event["fields"])

# Loopback တွင် request တစ်ခု serve ပြီး metadata ပြန်ပေးသည်။
let served = http_serve_once(8080, "Hello from Zepa")
say served["path"]
```

လက်ရှိ release line တွင် API များကို direct builtin များအဖြစ် အသုံးပြုနိုင်ပါသည်။ ဖော်ပြထားသော domain နှင့် builtin အားလုံးကို v2.11.18 development line အတွက် stable၊ active deprecation window မရှိ၊ release-target platform matrix ကို ထောက်ပံ့ပြီး explicit schema-2 determinism class ပါရှိသည်ဟု catalog တွင် မှတ်တမ်းတင်ထားပါသည်။ Change checklist အတွက် [stability policy](STDLIB_POLICY_MM.md) ကို ကြည့်ပါ။ Namespace import syntax နှင့် remote standard-library package များကို P1 verification ပြီးနောက် Ecosystem milestone အတွက် ဆက်လက်လုပ်ဆောင်ပါမည်။

## Handler-form HTTP server (`http_serve`)

`http_serve(port, handler)` သည် `127.0.0.1` တွင် bind လုပ်ပြီး request တစ်ခုချင်းစီအတွက် `handler(request)` ကို အစဉ်လိုက် ခေါ်ပါသည်။ `http_serve(port, handler, max_requests)` သည် သတ်မှတ်ထားသော request အရေအတွက် ပြီးလျှင် ပြန်လာပါသည် (`0` = အမြဲ)။ `http_serve_options(handler, {"host": "127.0.0.1", "port": 8000, "max_requests": 0, "body_limit_bytes": 1048576, "read_timeout_ms": 10000})` ဖြင့် option များ သတ်မှတ်နိုင်ပြီး မသိသော key၊ IP မဟုတ်သော `host` သို့မဟုတ် range ပြင်ပ တန်ဖိုးများသည် bind မလုပ်မီ error ဖြစ်ပါသည်။ နှစ်ခုစလုံး network-access capability လိုအပ်ပြီး (untrusted mode တွင် ပိတ်ထားသည်) `{"address", "served", "shutdown_reason"}` ပြန်ပေးပါသည်။ Handler သည် function သို့မဟုတ် function name ဖြစ်နိုင်ပြီး web package ပုံစံ `fn app(request): return web_dispatch(routes, middleware, request)` ကို တိုက်ရိုက် သုံးနိုင်ပါသည်။

Request map သည် `{method, path, query, query_params, query_string, headers, body, params, user, request_id, remote_addr, scheme}` ဖြစ်ပါသည်။ `path` တွင် query string မပါဝင်ပါ၊ `query`/`query_params` သည် parse လုပ်ထားသော map (web package `web_parse_query` နှင့် အဓိပ္ပာယ်တူသည်- key ကို မူလအတိုင်း၊ value ကို percent-decode၊ `+` ကို မူလအတိုင်း၊ နောက်ဆုံးတန်ဖိုး အနိုင်ရသည်)၊ `query_string` သည် မူလ string၊ header များသည် lower-case၊ `scheme` သည် `"http"` ဖြစ်ပါသည်။ Response map သည် `{status, body, headers}` (သို့မဟုတ် `body` အစား `body_base64`) ဖြစ်ပြီး host က `content-length` ကို ပြန်တွက်ကာ `connection: close` ပို့ပါသည်။

ကန့်သတ်ချက်များ- header block 64 KiB၊ header အများဆုံး 100 ခု၊ body ပုံမှန် 1 MiB (option range 1 KiB–8 MiB၊ ကျော်လွန်လျှင် `413`)၊ read/write timeout ပုံမှန် 10 စက္ကန့် (100 ms–60 s)၊ မမှန်သော သို့မဟုတ် transfer-encoded request များအတွက် `400`၊ handler error အတွက် error စာသား မပေါက်ကြားဘဲ `500 {"error":"handler_error"}` ပြန်ပြီး server ဆက်လက် အလုပ်လုပ်ပါသည်။ Loopback မဟုတ်သော `host` သုံးလျှင် development-server သတိပေးချက် ထုတ်ပြပါသည်။ ရိုးသားသော ကန့်သတ်ချက်များ- TLS မရှိ၊ concurrency မရှိ (တစ်ကြိမ်လျှင် request တစ်ခု)၊ keep-alive မရှိ၊ chunked request body မရ၊ graceful Ctrl-C shutdown မရသေးပါ — production အတွက် reverse proxy ရှေ့တွင် ထားပါ။ `examples/http_serve_hello.zp` ကို ကြည့်ပါ။

## Password hashing နှင့် random bytes (`password_*`, `random_bytes`)

`password_hash(password)` က argon2id PHC string
(`$argon2id$v=19$m=19456,t=2,p=1$...`, OWASP minimum: 19 MiB, t=2, p=1,
32-byte output, 16-byte CSPRNG salt) ကို RustCrypto `argon2` crate ကနေ
ပြန်ပေးပါတယ် — password hashing ကို ကိုယ်တိုင် လက်ရေးမရေးပါ။ Password
က 1–1024 bytes ဖြစ်ရပါမယ်။ `password_verify(password, stored)` က
`true`/`false` ပဲ ပြန်ပေးပါတယ်: password မှားတာ၊ stored string ပျက်နေတာ၊
stored parameter အလွန်ကြီးတာ (မ compute ခင် m ≤ 256 MiB, t ≤ 10, p ≤ 8
ကန့်သတ်ထားလို့ hostile stored string က login ကို DoS လုပ်မရပါ) အားလုံး
`false` ပဲ ပြန်ပြီး ဘယ်ဟာလဲ မပေါက်ကြားပါ။
`password_needs_rehash(stored)` က legacy/other-algorithm သို့မဟုတ်
floor အောက် hash တွေအတွက် `true` ဖြစ်လို့ login မှာ
verify-then-upgrade လုပ်နိုင်ပါတယ်။ `random_bytes(n)` (1–1024) က OS
CSPRNG ကနေ base64url text ပြန်ပေးပါတယ် — `random_bytes(32)` က session
id ပါ။ လေးခုလုံး crypto-access capability လိုအပ်ပြီး (hashing က
CPU/memory surface ဖြစ်လို့ untrusted mode မှာ ပိတ်ထားပါတယ်)
no-host/WASM build မှာ fail closed ဖြစ်ပါတယ်။

## Binary auth crypto (`sha256_b64`, `hmac_sha256_b64`, `pbkdf2_hmac_sha256_b64`, `sha1_b64`, `xor_bytes_b64`)

Database auth (Postgres/MongoDB SCRAM-SHA-256, MySQL
`caching_sha2_password` fast path နှင့် legacy `mysql_native_password`)
က *binary* key/message တွေပေါ် hash/HMAC လိုပါတယ် — text
`sha256`/`hmac_sha256` နဲ့ မရပါ။ ဒီ helper တွေက standard base64
(padded, canonical — `tcp_recv_b64` convention; non-canonical ဆို
error) ယူပြီး ပြန်ပေးပါတယ်: `sha256_b64(data)`,
`hmac_sha256_b64(key, message)` (key မလွတ်ရပါ),
`pbkdf2_hmac_sha256_b64(password, salt, iterations)` — derived-key
length 32 bytes fixed (SCRAM size), password အများဆုံး 1024 bytes,
salt 1–1024 bytes, iterations 1–1000000 (hostile server က ပေးတဲ့
count က client ကို hang မလုပ်နိုင်ပါ; package တွေကလည်း ကိုယ့် floor
သတ်မှတ်သင့်ပါတယ်)။ `xor_bytes_b64(a, b)` က length တူတဲ့ input
တွေကို XOR လုပ်ပါတယ် (SCRAM client proof / MySQL scramble step;
guest language မှာ bitwise operator မရှိပါ)။ `sha1_b64(data)` က
**legacy only** ပါ — `mysql_native_password` scramble အတွက်သာ:
SHA-1 က collision-broken ဖြစ်လို့ signature အသစ်, integrity,
password storage အတွက် လုံးဝ မသုံးရပါ; MongoDB SCRAM-SHA-1 ကို
မထောက်ပံ့ပါ — package တွေက SCRAM-SHA-256 ကိုပဲ တောင်းရပါမယ်။
ငါးခုလုံး crypto-access capability လိုပါတယ် (untrusted mode မှာ
ပိတ်ထားပါတယ်; PBKDF2 က CPU surface ပါ) error တွေက input byte
တွေကို မပြပါ။ `examples/scram_crypto_hello.zp` (RFC 7677 proof
math) ကို ကြည့်ပါ။ ဒီ helper တွေနဲ့ connection handle တွေက driver
auth ကို ဖွင့်ပေးပေမယ့် driver တွေကိုယ်တိုင်က per-database package
တွေ real-server CI အောင်မှ live ဖြစ်မှာဖြစ်ပြီး v1 မှာ DB TLS
မပါသေးပါ။

## TCP exchange (`tcp_exchange`, `tcp_exchange_b64`)

`tcp_exchange(host, port, payload[, options])` က payload တစ်ခုပို့ပြီး
response text ပြန်ပေးပါတယ်။ `tcp_exchange_b64` က standard base64
(padded, canonical — `body_base64` convention) နဲ့ နှစ်ဖက်လုံး
ပို့/လက်ခံတာဖြစ်ပြီး bytes type မရှိတဲ့ runtime မှာ binary database
frame တွေ ဒီလိုဖြတ်ပါတယ်။ Options: `timeout_ms` (100–60000, default
5000, overall deadline), `max_bytes` (1–8388608, default 1048576;
ကျော်ရင် truncation မဟုတ်ဘဲ error ပါ), `read_until_close` (default
`true`), `idle_timeout_ms` (default 0 = ပိတ်; data ရောက်ပြီးနောက်
အဲဒီလောက် တိတ်နေရင် ပြန်လာပါတယ် — Redis က connection ကို
ဖွင့်ထားတတ်လို့ RESP caller တွေ ဒါကို သတ်မှတ်ရပါတယ်),
`expect_bytes` (default 0 = ပိတ်), `shutdown_write` (default `false`)။
မသိသော option တွေက socket မစခင် error ဖြစ်ပါတယ်။ Network-access
capability လိုအပ်ပြီး `http_request` နဲ့မတူဘဲ loopback/private
destination တွေကို တမင်ခွင့်ပြုထားပါတယ် (database တွေ အဲဒီမှာနေလို့ပါ)။
Redis က ဒီနေ့ အလုပ်လုပ်ပါတယ် (RESP က text ဖြစ်ပြီး AUTH + command
တွေကို payload တစ်ခုတည်းမှာ pipeline လုပ်နိုင်ပါတယ်)။ ရိုးသားသော
ကန့်သတ်ချက်များ: connection တစ်ခုမှာ request/response တစ်ကြိမ်ပဲ၊
**v1 မှာ database connection အတွက် TLS မပါပါ** (loopback/VPC သာ)။

Multi-round protocol တွေက connection handle သုံးပါတယ်:
`tcp_open(host, port[, options])` က opaque handle ပြန်ပေးပြီး
`tcp_send`/`tcp_send_b64(handle, payload[, options])` က ပို့လိုက်တဲ့
byte အရေအတွက်၊ `tcp_recv`/`tcp_recv_b64(handle[, options])` က
framing mode တစ်ခုတည်းနဲ့ လက်ခံပါတယ် — `expect_bytes` (segment
တွေဖြတ်ပြီး အတိအကျ၊ ကျော်မဖတ်ပါ; database header/body mode),
`idle_timeout_ms`, `read_until_close`, ဒါမှမဟုတ် ဘာမှမသတ်မှတ်ရင်
`max_bytes` အများဆုံး chunk တစ်ခု (ကျန်တာ socket ထဲမှာ ကျန်ပါတယ်) —
`tcp_close(handle)` က live handle ပိတ်လိုက်သလား ပြန်ပေးပါတယ်။
Handle တွေကို run က ပိုင်ပါတယ် (အများဆုံး 16 ခု၊ reset မှာ ပိတ်ပြီး
ပြန်မသုံးပါ), network-access capability အတူတူလိုပြီး send/recv error
တိုင်းက handle ကို ပိတ်ပါတယ် (stream desync ဖြစ်နိုင်လို့ပါ)။ ဒါက
Postgres/MySQL/MongoDB handshake/SCRAM framing ကို ဖွင့်ပေးပေမယ့်
အပေါ်က binary crypto helper တွေက SCRAM/MySQL auth math ကို
ကာမိပြီဖြစ်ပေမယ့် per-database package တွေနဲ့ real-server CI
လိုသေးပြီး **v1 မှာ TLS မပါလို့** loopback/VPC
သာဖြစ်ပါတယ် — package တွေက TLS လိုတဲ့ option မှာ error ပြရပါမယ်၊
တိတ်တိတ် downgrade မလုပ်ရပါ။ Guest frame helper များ: `base64_encode_bytes([0, 0, 0, 8, ...])` က byte number တွေကနေ frame ဆောက်ပြီး `base64_decode_bytes(text)` က length/type parse လုပ်ဖို့ byte number တွေ ပြန်ပေးပါတယ်၊ နှစ်ခုလုံး canonical standard base64, 8 MiB cap အတူတူပါ။
`examples/redis_tcp_hello.zp` နဲ့ `examples/tcp_handle_hello.zp` ကို ကြည့်ပါ။
