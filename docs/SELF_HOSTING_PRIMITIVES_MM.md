# Self-hosting batch2 primitives (env / stderr / platform / binary IO / sha256 / dir ops)

`488c0708` audit tree ပေါ်မှာ local pre-do (full self-host plan,
batch 2)။ Push မလုပ်ရသေးပါ၊ current master နဲ့ apply-check
လုပ်ပြီး CI (Linux+Windows) run ပြီးမှ land ရပါမယ်။
`self_hosted` က `false` ပဲ ဆက်ရှိပါတယ် — shipped CLI က Rust
reference ပဲ ဖြစ်နေဆဲပါ။

## Local မှာ ပြီးသွားတာ

Builtin အသစ် 14 ခု၊ manifest parity **63 → 77**၊ layer 4 ခုလုံး
(Rust host evaluator, seed VM dispatch, Python C backend, owned C
backend) မှာ ပါပါတယ်:

| Builtin | Contract |
|---|---|
| `env(name)` | value, မရှိရင် `""` (Rust parity) |
| `has_env(name)` | bool; မရှိတာနဲ့ empty ကို ခွဲပေးတယ် |
| `env_get(name, fallback)` | value ဒါမှမဟုတ် fallback |
| `stderr_write(text)` | stderr ကို raw text ရေးပြီး ရေးလိုက်တဲ့ byte အရေအတွက် ပြန်ပေးတယ် (8 MiB cap) |
| `platform()` | `"windows"` / `"linux"` / `"macos"` / `"unknown"` |
| `exe_suffix()` | Windows မှာ `".exe"`, ကျန်တာ `""` |
| `read_bytes(path)` | int 0–255 list (8 MiB cap), မရရင် error value `read_bytes_failed` |
| `write_bytes(path, list)` | bool; file မဖွင့်ခင် byte range စစ်တယ် |
| `sha256_bytes(list)` | byte list ရဲ့ hex digest |
| `sha256_file(path)` | hex digest, မရရင် error value `sha256_file_failed` |
| `make_dir(path)` | bool; directory ရှိသွားရင် true |
| `remove_file(path)` | bool; directory ကို ဖျက်မပေးဘူး |
| `remove_dir(path)` | bool; empty directory ပဲ |
| `rename_path(from, to)` | bool; `rename(2)` semantics |

Value model မှာ bytes type မရှိလို့ bytes က int list အနေနဲ့
ဖြတ်သွားပါတယ်။ ရှိပြီးသား `sha256(text)` မပြောင်းပါ။
`sha256_bytes`/`sha256_file` က NUL byte မှာ ပြတ်သွားမယ့်
binary data အတွက်ပါ။

Seed wiring: `seed build` compiler ရွေးတာ `--cc` > `ZEPA_CC` >
`CC` > probe ဖြစ်သွားပြီး default exe path မှာ `exe_suffix()`
ပါလာပါတယ်။ `seed_main` က `error: ` နဲ့ စတဲ့ line တွေကို
stderr ပို့ပါတယ် (`seed_dispatch` က pure ပဲ ဆက်ရှိပါတယ်)။
Seed VM မှာ `list_dir` အတွက် C-host error value detect
လုပ်တာလည်း ထည့်ထားပါတယ် (အရင်က VM အောက်မှာ
`is_error(list_dir(missing))` က false ဖြစ်နေတဲ့ gap ပါ)။

## Declared divergences

- Rust host: capability gate (environment / stdio / filesystem)
  နဲ့ workspace confinement ရှိတယ်။ C seed နှစ်ခုလုံးမှာ မရှိပါ
  (`read_file` / `list_dir` / `process_run` လိုပဲ)။
- Owned-C bool က `true`/`false` print ထွက်တယ် (tagged values၊
  Python backend နဲ့ seed VM နဲ့ ကိုက်တယ်)။
- `sha256_file` က Rust မှာ stream လုပ်တယ်၊ C backend နှစ်ခုက
  file တစ်ခုလုံး ဖတ်တယ် (digest အတူတူပဲ၊ memory ပဲ ကွာတယ်)။
- Publish capability table (`native/src/project.rs`) မှာ နာမည်
  အသစ်တွေ ထည့်ထားပါတယ်။ Registry repo ရဲ့
  `tools/validate.py` table ကိုလည်း landing window အတူတူမှာ
  sync လုပ်ရပါမယ်။

## Local evidence (Linux, ဒီ tree)

- Gate `scripts/bootstrap/verify_b4_c_backend_primitives.sh`:
  manifest parity 77, Python-C fixture, seed-VM fixture, owned-C
  fixture, error-to-stderr routing — အကုန် PASS။
- Subject အသစ်နဲ့ fixpoint ပြန် run: seed1 (Python-produced) →
  seed2 → seed3, `seed2.c == seed3.c` byte-identical
  (sha256 `8135a05c…`, 84,020 lines)။ Binary တွေကတော့ အရင်လိုပဲ
  မတူပါ (reproducibility normalization မလုပ်ရသေးပါ၊ binary IO
  ရလာလို့ အခု လုပ်လို့ရပါပြီ)။ `ZEPA_CC` env compiler
  selection လည်း စမ်းထားပါတယ်။
- Negative checks: byte value 256, non-list `sha256_bytes`,
  non-text `env` key, `platform(1)` arity — documented message
  တွေနဲ့ fail closed ဖြစ်ပါတယ်။
- Rust change တွေကို local မှာ **compile-test မလုပ်ရသေးပါ**
  (prep environment မှာ cargo မရှိပါ)။ `list_dir` /
  `stdout_write` / `env` pattern တွေအတိုင်း ရေးထားတာပါ။
  Land မလုပ်ခင် CI မှာ cargo test + primitives gate ကို
  Linux+Windows run ရပါမယ်။ Windows C branch တွေ
  (`_mkdir`/`_rmdir`, `GetFileAttributesA`) က အဲဒီအထိ
  unverified ပါ။
