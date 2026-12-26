# Structured logging + assert tests

Canonical JSON log lines via the stdlib `log_json`, with a minimum-level filter, redaction of sensitive field names (`password`, `token`, `api_key`, ...) before anything is written, and human duration formatting. Tests use the builtin `assert` that `zepa test` runs — the pattern to copy before reaching for a test framework.

## Run / test (from this directory)

```sh
zepa check .
zepa test .
zepa run main.zp
ZEPA_LOG_LEVEL=warn zepa run main.zp
```

## Honest limitations

- Redaction is by field name, not value scanning — do not put secrets in the message text. The registry `log`/`test` packages (`zepa add log`) offer more; this example is stdlib-only so it runs offline.
- Requires Zepa 2.13.0+; stdlib only, no dependencies to install.

---

# Structured logging + assert tests (မြန်မာ)

Stdlib `log_json` ဖြင့် JSON log line များ ထုတ်ပြီး level filter၊ sensitive field များ (`password`၊ `token`၊ `api_key`) ကို ဖုံးကွယ်ခြင်းနှင့် duration ဖော်ပြခြင်း ပါဝင်သည်။ Test များသည် `zepa test` run သော builtin `assert` ကို သုံးသည်။

## Run / test (ဤ directory မှ)

```sh
zepa check .
zepa test .
zepa run main.zp
ZEPA_LOG_LEVEL=warn zepa run main.zp
```

## ကန့်သတ်ချက်များ (အမှန်အတိုင်း)

- Redaction သည် field name အပေါ် အခြေခံသည် — message ထဲတွင် secret မထည့်ပါနှင့်။ Registry `log`/`test` package များလည်း ရှိသည်။
- Zepa 2.13.0+ လိုအပ်သည်။ Stdlib သာ သုံးပြီး install လုပ်စရာ မလိုပါ။
