<!-- Preparation note (remove before publishing): prepared 2027-01-01
on master 56d4ad1, CI #1459 green (Linux+Windows). Before tagging,
re-run CI on the bump head and fill in that verdict + the exact
published asset count below; a release is its assets, not its tag.
Do not publish these notes as "Latest" until the Linux+Windows
archives + per-archive .sha256 are attached and smoke-verified
from the downloaded bytes. -->

# Zepa v2.15.0 — release notes

v2.14.0 နောက်ပိုင်း language၊ runtime နှင့် self-hosting
တိုးတက်မှု။ 2027-01-01 တွင် master `56d4ad1` ပေါ် ပြင်ဆင်ပြီး
(CI #1459 green, Linux+Windows)။ B4 အထောက်အထား partial
(Linux+Windows), macOS ကျန်သေး — full 3-platform B4 မဟုတ်,
full green မဟုတ်; နောက်ဆုံး full 3-platform အထောက်အထား
CI #1303 (`6a471fa`); `self_hosted=false`။

## အဓိကအချက်များ

- **`http_serve` / `http_serve_options` ပါဝင်လာပြီ။**
  Handler-form HTTP serving (network capability;
  `ZEPA_UNTRUSTED=1` တွင် ပိတ်ထားသည်)။ Dev server ဖြစ်သည်:
  sequential, TLS မပါ, keep-alive မပါ, chunked body မပါ,
  graceful Ctrl-C မပါ — production အတွက် reverse proxy
  ရှေ့မှာထားပါ။ Example: `examples/http_serve_hello.zp`
  (opt-in serve)။
- **Argon2id password hashing။** `password_hash` /
  `password_verify` / `password_needs_rehash` (PHC
  `$argon2id$v=19$m=19456,t=2,p=1$`, OWASP minimum, verify-side
  parameter cap များ; မှား/ပျက်/ပြင်ထားသော input က `false`
  ပြန်သည်) နှင့် `random_bytes(n)` CSPRNG။ `crypto access`
  capability အသစ်: untrusted mode တွင် ပိတ်ထား, WASM/no-host
  တွင် fail-closed, `zepa.toml` တွင် `crypto` publish
  permission ပါလာသဖြင့် ဤ builtin များသုံးသော package များ
  declare လုပ်ရမည်။
- **TCP exchange + connection handle များ။** `tcp_exchange` /
  `tcp_exchange_b64` (bounded socket,
  timeout/max-bytes/idle/expect framing) နှင့် handle များ
  `tcp_open` / `tcp_send` / `tcp_send_b64` / `tcp_recv` /
  `tcp_recv_b64` / `tcp_close` (network capability)။ Redis RESP
  ကို fake server ဖြင့် သက်သေပြပြီး; real-server CI ကျန်သေး။
  Example: `examples/redis_tcp_hello.zp`,
  `examples/tcp_handle_hello.zp` (နှစ်ခုလုံး opt-in)။
- **Binary auth crypto helper များ။** `sha256_b64` /
  `hmac_sha256_b64` / `pbkdf2_hmac_sha256_b64` (dkLen 32 fixed,
  iterations 1..=1000000) / `xor_bytes_b64` နှင့် legacy-only
  `sha1_b64` (MySQL `mysql_native_password`; MongoDB
  SCRAM-SHA-1 မထောက်ပံ့ပါ — SCRAM-SHA-256 ပဲ တောင်းရပါမယ်)။
  Canonical base64 in/out, crypto capability, RFC
  3174/4231/7914/7677 vector များ, crate အသစ် မပါပါ။
  Example: `examples/scram_crypto_hello.zp`။
- **Self-hosting batch 2–6 + tagged values + native rewire။**
  Zepa-owned seed သည် project core, registry, tooling
  (LSP/explain/inspect/driver/bootstrap/conformance) နှင့် web/db
  surface များကို ဖုံးအုပ်လာပြီး seed CLI surface-gap စာရင်း
  **0 row** ဖြစ်သွားပြီ (builtin manifest 86)။ Owned-C value
  များသည် tagged 64-bit word များ (low 4-bit tag + 60-bit
  payload; `none`/`false`/`0`/`true`/`1` သီးခြား; number များ
  60-bit, float မပါ)။ Seed `bootstrap ast|typed-ir|diagnostics`
  နှင့် `driver check|build|run|test` သည် owned b1 parser / b2
  typecheck / compiler-driver core များကို seed ထဲတွင်
  native-compile လုပ်၍ ပြေးသည်။ Local fixpoint: seed2.c ==
  seed3.c byte-identical။ ဤသည်မှာ seed parity တိုးတက်မှုသာ
  ဖြစ်ပြီး self-hosting မဟုတ်သေးပါ: shipped CLI သည် Rust
  reference ပင်, driver status candidate/`delegation_ready:
  false`, `self_hosted=false` (flip audit ကို
  `docs/SELF_HOSTING_FIXPOINT_MM.md` တွင် ကြည့်ပါ)။
- **Registry: package 79 ခု live** —
  https://zepalang-dev.github.io/zepa-packages/index.json
  (`web` 0.2.0; release နေ့တွင် count live ပြန်စစ်ပါ), signing
  ကျန်, checksum-only။ `zepa add <name> <version>` syntax။
- **Editor/docs။** VS Code grammar တွင် builtin အသစ်များ
  ပါဝင်ပြီး extension သည် version သီးခြား (Marketplace v0.3.1
  live — "extension 2.15.0" မရှိပါ)။ EN+MM glossary cross-link
  လုပ်ပြီး။ Zepa Studio WASM သည် v2.14.0 တွင် pin ဆက်ရှိနေ
  သဖြင့် host builtin အသစ်များ ထိုတွင် မရသေးပါ။ SDK v0.3.0
  ဆက်ရှိ; zepa-skills v0.3.1။

## B4 အခြေအနေ — partial, အတိအကျဖတ်ပါ

ဤ tree အတွက် B4 အထောက်အထားက **partial** ဖြစ်သည်: CI
**#1459** green က **Linux + Windows** ကို ဖုံးအုပ်ပြီး **macOS
leg ကျန်သေးသည်** (runner budget — pass ဖြင့် မဟုတ်ဘဲ
ဆုံးဖြတ်ချက်ဖြင့် ချန်ထားခြင်း)။ Full 3-platform B4 မဟုတ်,
"full green" မဟုတ်။ နောက်ဆုံး full 3-platform အထောက်အထား
CI #1303 (`6a471fa`) က ဤ release ကို မလွှမ်းခြုံပါ။
Cancelled/skipped ≠ passed။

## Download — macOS ကျန်သေး

Linux x86_64 နှင့် Windows x86_64 archive များသည် ဤ release ၏
download များဖြစ်ပြီး archive တစ်ခုချင်းစီ SHA-256 ပါသည်။
**macOS arm64 archive (`zepa-2.15.0-macos-arm64.tar.gz`)
ကျန်သေးပြီး** download လုပ်၍ မရသေးပါ။ Code signature /
release manifest မရသေးပါ — download များကို `.sha256` ဖြင့်
စစ်ပါ။

## ရိုးသားသော ကန့်သတ်ချက်များ

- Shipped CLI သည် **Rust reference**; `self_hosted=false`။
  Seed က သူ့ကိုယ်သူ byte-identical ပြန်ဆောက်နိုင်ပြီး (fixpoint)
  seed CLI surface gap 0 row ဖြစ်သော်လည်း Zepa သည် shipped
  product အဖြစ် သူ့ကိုယ်သူ မဆောက်နိုင်သေးပါ။ ဤ master တွင်
  Windows/macOS fixpoint evidence, seed2 repo gate များနှင့်
  shipped-CLI ownership scope ဆုံးဖြတ်ချက် ကျန်သေးသည်။
- **Database driver များ မရသေးပါ။** TCP/crypto helper များသည်
  framing + auth primitive များသာ ဖြစ်သည်;
  Postgres/MySQL/MongoDB package များ, real-server CI နှင့် DB
  TLS ကျန်သေးသည်။ **DB TLS v1 တွင် မပါပါ** — loopback/VPC
  သာ; package များသည် TLS option တွင် error ပြရမည်,
  တိတ်တဆိတ် downgrade မလုပ်ရ။
- **Registry signing ကျန်သေး။** Live index သည်
  checksum-only; maintainer signing နှင့် verifier မရောက်မချင်း
  `--require-signature` က fail closed ဖြစ်သည်။
- `http_serve` သည် dev server ဖြစ်သည် (အထက်ပါ ကန့်သတ်ချက်
  များ), production HTTP server မဟုတ်ပါ။

## စစ်ဆေးရန်

Platform archive + `.sha256` download လုပ်, checksum စစ်,
extract လုပ်ပြီး `zepa --version` run ပါ (`2.15.0`
မျှော်လင့်ပါ)။ ပြီးလျှင် `zepa search json`, `zepa info json`
နှင့် project ထဲတွင် `zepa add json 0.1.0`။ Unsigned index
အတွက် checksum-only warning ပေါ်သည်မှာ ပုံမှန်ဖြစ်သည်။
Docs: https://zepalang-dev.github.io/Zepa-Docs/ (capital Z/D)။
