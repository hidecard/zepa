# Env-configured HTTP client (offline mock)

Config from environment variables with validation and secret masking, deterministic request building (`url_parse`/`url_encode`), and a retry policy (429/5xx only, exponential backoff) exercised against a mock transport — zero network. Swap `mock_transport` for the stdlib `http_request` builtin and set `network = true` to go live.

## Run / test (from this directory)

```sh
zepa check .
zepa test .
zepa run main.zp
ZEPA_API_BASE_URL=https://api.example.com ZEPA_API_KEY=secret1234 zepa run main.zp
```

## Honest limitations

- Backoff is reported, not slept, so the demo and tests are instant. The registry `env`/`http` packages (`zepa add http`) cover the same ground; this example is stdlib-only so it runs offline.
- Requires Zepa 2.13.0+; stdlib only, no dependencies to install.

---

# Env-configured HTTP client (offline mock) (မြန်မာ)

Environment variable များမှ config ဖတ်၍ စစ်ဆေးခြင်း၊ secret ဖုံးကွယ်ခြင်း၊ request တည်ဆောက်ခြင်းနှင့် retry policy (429/5xx သာ၊ exponential backoff) ကို mock transport ဖြင့် စမ်းသပ်သည် — network လုံးဝ မသုံးပါ။ အမှန်တကယ် သုံးရန် `mock_transport` ကို `http_request` ဖြင့် အစားထိုး၍ `network = true` ထားပါ။

## Run / test (ဤ directory မှ)

```sh
zepa check .
zepa test .
zepa run main.zp
ZEPA_API_BASE_URL=https://api.example.com ZEPA_API_KEY=secret1234 zepa run main.zp
```

## ကန့်သတ်ချက်များ (အမှန်အတိုင်း)

- Backoff ကို စောင့်မနေဘဲ ဖော်ပြသာဖြစ်သည်။ Registry `env`/`http` package များလည်း ရှိသည်။
- Zepa 2.13.0+ လိုအပ်သည်။ Stdlib သာ သုံးပြီး install လုပ်စရာ မလိုပါ။
