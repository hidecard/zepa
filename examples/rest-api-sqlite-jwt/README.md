# REST API + SQLite + JWT auth starter

A small but real Zepa service skeleton: JSON routes, SQLite storage via
the `db_open`/`db_exec`/`db_query` builtins (bound parameters only), and
HS256 JWT auth built from `base64url_encode`, `hmac_sha256_base64url`,
and `constant_time_equals`. The handler is a pure function, so tests run
fully offline against in-memory SQLite; the same handler can serve on
loopback through `web_serve`.

## Routes

| Method | Path             | Auth | Result |
| ------ | ---------------- | ---- | ------ |
| GET    | `/health`        | no   | 200 `{"status":"ok",...}` |
| POST   | `/register`      | no   | 201, or 400/409 |
| POST   | `/login`         | no   | 200 `{"token":...}`, or 401 |
| GET    | `/tasks`         | yes  | 200, only the caller's tasks |
| POST   | `/tasks`         | yes  | 201, or 400 |
| POST   | `/tasks/:id/done`| yes  | 200, or 400/404 |

## Run / test (from this directory)

```sh
zepa check .
zepa test .
zepa run main.zp
ZEPA_EXAMPLE_PORT=3000 zepa run main.zp   # loopback server
curl -s http://127.0.0.1:3000/health
```

Configuration is environment-only: `ZEPA_EXAMPLE_SECRET` (JWT signing
secret), `ZEPA_EXAMPLE_DB` (SQLite path, default `:memory:`),
`ZEPA_EXAMPLE_PORT`, `ZEPA_EXAMPLE_MAX_REQUESTS`.

## Honest limitations

- `Authorization: Bearer <token>` works over a real socket (verified
  against zepa 2.13.0); `X-Auth-Token: <token>` is also accepted.
  Note the runtime redacts the Authorization value if a handler echoes
  the headers map back as JSON, which can look like the header never
  arrived.
- Password storage is demo-grade salted SHA-256. A production service
  needs a slow password hash (bcrypt/argon2), which Zepa does not
  expose yet.
- Malformed JSON inside a `{...}` body raises a runtime error instead
  of returning 400; there is no try/catch or safe-parse builtin yet.
- No TLS, rate limiting, refresh tokens, or migrations framework; the
  two tables are created with `CREATE TABLE IF NOT EXISTS`.

---

# REST API + SQLite + JWT auth starter (မြန်မာ)

JSON route များ၊ `db_open`/`db_exec`/`db_query` builtin များဖြင့် SQLite
သိုလှောင်မှု (bound parameter သာ သုံးသည်) နှင့် `base64url_encode`၊
`hmac_sha256_base64url`၊ `constant_time_equals` တို့ဖြင့် တည်ဆောက်ထားသော
HS256 JWT auth ပါဝင်သည့် Zepa service skeleton ဖြစ်သည်။ Handler သည် pure
function ဖြစ်သောကြောင့် test များကို in-memory SQLite ဖြင့် offline လုံးဝ
run နိုင်ပြီး handler တူညီစွာပင် `web_serve` ဖြင့် loopback တွင် serve လုပ်နိုင်သည်။

## Run / test (ဤ directory မှ)

```sh
zepa check .
zepa test .
zepa run main.zp
ZEPA_EXAMPLE_PORT=3000 zepa run main.zp
curl -s http://127.0.0.1:3000/health
```

Config ကို environment ဖြင့်သာ ပေးရသည် — `ZEPA_EXAMPLE_SECRET` (JWT signing
secret)၊ `ZEPA_EXAMPLE_DB` (SQLite path၊ default `:memory:`)၊
`ZEPA_EXAMPLE_PORT`၊ `ZEPA_EXAMPLE_MAX_REQUESTS`။

## ကန့်သတ်ချက်များ (အမှန်အတိုင်း)

- `Authorization: Bearer <token>` သည် socket အစစ်ပေါ်တွင် အလုပ်လုပ်သည်
  (zepa 2.13.0 ဖြင့် စစ်ဆေးပြီး)၊ `X-Auth-Token: <token>` ကိုလည်း လက်ခံသည်။
  Handler က headers map ကို JSON အဖြစ် ပြန်ထုတ်လျှင် runtime က Authorization
  တန်ဖိုးကို redact လုပ်သည်ကို သတိပြုပါ။
- Password သိုလှောင်မှုသည် demo အဆင့် salted SHA-256 သာ ဖြစ်သည်။
  Production အတွက် slow password hash (bcrypt/argon2) လိုအပ်ပြီး Zepa တွင်
  မရှိသေးပါ။
- `{...}` body အတွင်း JSON ပျက်နေလျှင် 400 မပြန်ဘဲ runtime error တက်သည်။
  try/catch သို့မဟုတ် safe-parse builtin မရှိသေးပါ။
- TLS၊ rate limit၊ refresh token၊ migration framework မပါဝင်ပါ။
