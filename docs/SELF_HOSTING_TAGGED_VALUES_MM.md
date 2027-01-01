# Self-host tagged values (owned C runtime)

Batch6 web/db tree ပေါ်က local pre-do ပါ။ Land မလုပ်ရသေးဘူး၊
push မလုပ်ရသေးဘူး။ `self_hosted=false` ပဲ ဆက်ရှိတယ် — ဒါက
native-compiled parser/typecheck/driver အတွက် ကြေညာထားတဲ့
value-model blocker ကို ဖယ်ပေးတာပဲ ဖြစ်ပြီး batch 7 stdlib
parity၊ Windows CI evidence နဲ့ batch 8 ship flip တွေ ကျန်သေးတယ်။

## Representation

Owned-C emission (`bootstrap/b4/c_backend.zp`) မှာ Zepa value
တိုင်းက 64-bit word တစ်ခုပဲ — `typedef int64_t zepa_value`၊
အောက် 4 bits က tag၊ အပေါ် 60 bits က payload ဖြစ်တယ်။

| Tag | Value | Payload |
|---|---|---|
| 0 | number | signed 60-bit integer |
| 1 | none | 0 |
| 2 | bool | 0/1 |
| 3 | text | string table index |
| 4 | list | list table index |
| 5 | map / object | map table index (object = string class slot) |
| 6 | option (some) | option table index |
| 7 | error | error table index |
| 8 | closure | closure table index |
| 9 | task | task table index |
| 10 | module | module table index |
| 11 | float | reserved — float const တွေ reject လုပ်ဆဲပါ |

Side table တွေ၊ never-free lifetime၊ heap-grown array တွေ၊
frame/handler machinery နဲ့ one-word stack က မပြောင်းဘူး —
encoding ပဲ ပြောင်းတယ် (handle range `ZEPA_*_BASE` တွေ မရှိတော့ဘူး)။
Packing ကို `uint64_t` နဲ့ explicit sign extension သုံးပြီး
လုပ်ထားလို့ Linux နဲ့ Windows မှာ encoding အတူတူပဲ (`long`
width က အရေးမပါတော့ဘူး)။ Python host backend နဲ့ seed VM က
representation ပြောင်းစရာ မလိုဘူး — သူတို့က semantic oracle
တွေပါ။ Bytecode မပြောင်းဘူး။

## သတ်မှတ်ထားတဲ့ semantics

- `none`၊ `false`၊ `0`၊ `true`၊ `1` အကုန် ကွဲတယ် — variable၊
  list item၊ map value၊ function return၊ missing map key
  (missing key က `none`၊ stored `none` ကို `has_key` နဲ့ ခွဲတယ်)
  အကုန်လုံးမှာ ကွဲတယ်။ 268435456 (old list base) လို number က
  number ပဲ ဖြစ်တယ်။
- `json(none)` က `null`၊ `json(false)`/`json(true)` က
  `false`/`true`၊ nested value တွေ recurse ဖြစ်တယ်၊
  `json(some(x))` က `json(x)`၊ `json(error(m))` က quoted
  message ဖြစ်တယ်။ `from_json` က `null`/`false`/`true` ကို
  ကွဲအောင် decode လုပ်တယ်။
- `type()` က `none`/`bool`/`number`/`text`/`list`/`map`/class
  name/`option`/`result`/`future` ပြန်တယ်။ `str()`/`print` က
  `none`/`true`/`false`၊ `some(x)`၊ `error("m")`၊ list နဲ့ map
  တွေကို Python host `fmt` လို render လုပ်တယ်။
- Truthiness က helper တစ်ခုတည်း `zepa_truthy` — jump၊
  `and`/`or`/`not` နဲ့ `assert` အကုန် သုံးတယ်။ Falsy က
  `none`၊ `false`၊ number 0၊ empty text၊ `"false"` text နဲ့
  empty list ဖြစ်တယ် (seed VM `vm_assert_truthy` table)။
- Equality က tag-strict ဖြစ်ပြီး list/map/option/error အတွက်
  deep ဖြစ်တယ် (map key order က အရေးမပါဘူး) — Python host နဲ့
  ကိုက်တယ်။ Ordering က number နှစ်ခု (သို့) text နှစ်ခု လိုတယ်။
  Arithmetic က number လိုတယ် (text `+` က concat ဆက်ဖြစ်တယ်)၊
  မဟုတ်ရင် fail closed ဖြစ်တယ်။
- Bool ပြန်တဲ့ builtin တွေက bool ပြန်တယ်၊ count ပြန်တဲ့
  builtin တွေက number ပြန်တယ်၊ `assert`/`write_text`/
  `stdout_flush` က `none` ပြန်တယ်၊ EOF
  `stdin_read_line`/`stdin_read_exact` က `none` ပြန်တယ်။
  `none()` က plain `none`၊ `is_none`/`option_is_none` က plain
  `none` ကို စစ်တယ်၊ `is_some` က option handle ကို စစ်တယ်။
- DB: `none` က SQL NULL bind ဖြစ်တယ်၊ bool က 0/1၊ number က
  int64၊ text က text bind ဖြစ်တယ်။ NULL column တွေက `none`
  အဖြစ် ပြန်ရတယ်။ Db handle ကိုယ်တိုင်က number ပဲ (Python host
  parity)။ `process_run` `success` က bool၊ `status` က number။
  HTTP `ok`/`parse_error`/handle/conn က number ပဲ ဆက်ရှိတယ်
  (seed VM `web_serve` contract က 1 နဲ့ နှိုင်းလို့)။

## ကြေညာထားတဲ့ divergence တွေ

- Number က 60-bit signed ဖြစ်တယ်။ ±576460752303423488 အပြင်က
  integer const တွေကို emission မှာ reject လုပ်တယ် (fail
  closed)၊ runtime arithmetic က modulo 2^60 wrap ဖြစ်တယ်။
  Python host က ပိုကြီးတဲ့ integer နဲ့ float const တွေကို text
  အဖြစ် အတိအကျ ထိန်းထားတယ်။
- Float const တွေ reject လုပ်ဆဲပါ၊ `from_json` non-integer
  number တွေက fail closed ဖြစ်တယ် (`ZEPA_TAG_FLOAT` က နောင်
  float side table အတွက် reserved)။
- `"0"` (truthy) နဲ့ empty list (falsy) truthiness က seed VM
  အတိုင်းပါ — Python `to_bool` (သို့) Rust `Value::truthy`
  အတိုင်း မဟုတ်ဘူး။ Empty map နဲ့ error value က truthy ဖြစ်တယ်
  (VM လိုပဲ)။
- Missing map key က `none` ပြန်တယ် (seed VM နဲ့ Python
  `map_get` ကိုက်တယ်၊ Python index syntax က ကွဲတယ်)။
- `int(bool/none/container)` က handle ပြန်မပေးဘဲ fail closed
  ဖြစ်တယ်။ `json()` map key order က insertion order ဖြစ်တယ်
  (seed VM က key sort လုပ်တယ်)။ Cyclic list/map `json()` က
  cycle နေရာမှာ payload number render လုပ်တယ် (အရင်လိုပဲ)။

## Local evidence (Linux, clang)

- Gate `scripts/bootstrap/verify_b4_tagged_values.sh` ကို seed2
  နဲ့ seed3 မှာ run ထားတယ် — scalar/json/type/str/truthiness/
  builtin-tag fixture တွေ၊ db NULL/bool binding၊ `process_run`
  bool နဲ့ native-compiled b1 parser parity (seed VM နဲ့ semantic
  JSON ကိုက်တယ်၊ `say 1` အတွက် `inconsistent dedent` မရှိတော့ဘူး)။
- Native-compiled `compiler_driver` harness
  (`driver_parse_source`/`driver_typecheck_source`) က seed VM နဲ့
  semantic ကိုက်တယ်။
- Fixpoint: seed2.c == seed3.c byte-identical (237,392 lines၊
  sha256 a92f9dda…a52 — batch6 က 237,188 lines)။ Seed2 binary
  4,282,432 bytes။ Seed2 self-build က ဒီ VM မှာ 66 s လောက်။
- Seed2 regression တွေ: web/db gate 58/58၊ project gate PASS၊
  registry gate 153/153၊ tooling gate 76/76၊ primitives gate
  PASS (owned bool က `true`/`false` print ထွက်ပြီ)၊ list_dir
  gate PASS၊ dynamic-runtime guest output က direct seed2 build
  နဲ့ အတိအကျ (gate script ရဲ့ VM driver က ဒီ VM မှာ OOM
  ဖြစ်တယ်)။ Web/db gate က seed3 မှာလည်း 58/58။
- Emitted fixture C မှာ `-Wall -Wextra -Wconversion` warning
  class အသစ် မရှိဘူး (pre-existing unused-label/function နဲ့
  sha256 sign-conversion warning တွေ ကျန်တယ်)။

Land မလုပ်ခင် ကျန်တာ: current master ပေါ် apply-check၊ CI
Linux+Windows (int64 packing၊ `PRId64`၊ winsock/sqlite branch
တွေ)၊ fixpoint gate နားမှာ gate wiring။
