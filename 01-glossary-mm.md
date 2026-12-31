# Zepa ဝေါဟာရ အဘိဓာန် (Myanmar Glossary) — READY TO ADD, verify term list first

> **Status (2026-12-31, local prep only — NOT pushed):** Myanmar counterpart
> for the English glossary added by devkappiushon in PR #73
> (`docs/glossary.md`, 15 terms, squash-merged `741f525`, issue #31 closed).
> The author does not speak Myanmar and honestly left the MM version out
> rather than machine-translating it; this file fills that gap.
>
> **⚠️ One verification step before pushing (do not skip):** the exact
> 15 EN term names/order could not be read from this VM (no local copy of
> `docs/glossary.md`; public search did not index it). Confirmed anchors
> from the PR review record: a **Package** term exists and must read
> `zepa add <name> <version> [dir]` (fix commit `4628305`, example
> `zepa add json-tools 1.2`); **no `http_serve` term** (correctly absent —
> it is master-for-v2.15, not in v2.14.0); all terms verified accurate for
> v2.14. The 15 terms below are the core v2.14 vocabulary matching those
> anchors. **Before adding, open `docs/glossary.md` on master in the
> browser, diff the term list/order against this file, rename/reorder any
> term that differs, and only then add as e.g. `docs/glossary_mm.md` +
> fill the blank Myanmar README cell.** Definitions below are written to
> v2.14 facts and need no change if only names/order differ.
>
> Suggested placement: `docs/glossary_mm.md`, linked from `README_MM.md`
> where the EN glossary is linked from `README.md`, and cross-linked at
> the top of both glossary files.

---

# Zepa ဝေါဟာရ အဘိဓာန်

Zepa စာရွက်စာတမ်းများတွင် တွေ့ရသော အဓိက ဝေါဟာရ ၁၅ ခုကို မြန်မာလို
ရှင်းပြထားပါသည်။ အင်္ဂလိပ် မူရင်း: [Glossary](glossary.md)။
ကုဒ်၊ command နှင့် keyword များကို အင်္ဂလိပ်အတိုင်း ထားပါသည်။

## 1. Variable (ကိန်းရှင်)

တန်ဖိုးတစ်ခုကို အမည်ပေးပြီး သိမ်းထားသော နေရာ။ နောက်မှ ထိုအမည်ဖြင့်
တန်ဖိုးကို ပြန်သုံးနိုင်သည်။

## 2. Function (ဖန်ရှင် / လုပ်ဆောင်ချက်)

အလုပ်တစ်ခုကို စုစည်းရေးထားပြီး အမည်ဖြင့် ပြန်ခေါ်သုံးနိုင်သော ကုဒ်အစု။
Input (parameter) လက်ခံနိုင်ပြီး ရလဒ် (return value) ပြန်ပေးနိုင်သည်။

## 3. Type (အမျိုးအစား)

တန်ဖိုးတစ်ခု မည်သည့်အမျိုးအစားဖြစ်သည်ကို သတ်မှတ်ချက် (ဥပမာ ဂဏန်း၊
စာသား၊ အမှန်/အမှား)။ `zepa check` က type မကိုက်ညီမှုများကို
program မ run ခင် ကြိုတင်ဖမ်းပေးသည် (ဥပမာ `1 + "a"` သည် type error)။

## 4. Class (အတန်းအစား / class)

Data (field) နှင့် အပြုအမူ (method) များကို တစ်စုတည်း စုစည်းထားသော
ပုံစံ (blueprint)။ ထိုပုံစံမှ object များ ဖန်တီးသုံးနိုင်သည်။

## 5. Trait / Interface

Class တစ်ခုက လိုက်နာရမည့် method စာရင်းကို သတ်မှတ်ထားသော စာချုပ်
(contract)။ မည်သို့လုပ်ရမည်ကို မပြောဘဲ မည်သည့်လုပ်ဆောင်ချက်များ
ရှိရမည်ကိုသာ သတ်မှတ်သည်။

## 6. Module (မော်ဂျူး)

ဆက်စပ်သော ကုဒ်များကို ဖိုင်တစ်ခု/အစုတစ်ခုအဖြစ် စုစည်းထားခြင်း။
အခြားဖိုင်မှ import လုပ်ပြီး ပြန်သုံးနိုင်သည်။

## 7. Package (ပက်ကေ့ချ်)

ပြန်သုံးနိုင်သော ကုဒ်အစုတစ်ခုကို version နံပါတ်နှင့်တကွ ထုပ်ပိုးထားခြင်း။
Registry မှ ထည့်သွင်းရန်:

```bash
zepa add <name> <version> [dir]
# ဥပမာ
zepa add json-tools 1.2
```

## 8. Registry (ပက်ကေ့ချ် မှတ်ပုံတင်ဌာန)

Package များကို ရှာဖွေ၊ ကြည့်ရှု၊ ထည့်သွင်းနိုင်သော စာရင်း (index)။
v2.14.0 အချိန်တွင် package ၇၉ ခု live ရှိသည်။ လက်မှတ် (signing)
မရသေးပါ — checksum (SHA-256) ဖြင့်သာ စစ်ဆေးနိုင်သေးသည်။

## 9. Diagnostic (အမှား အသိပေးချက်)

Compiler/checker က ပြဿနာတွေ့သောအခါ ထုတ်ပေးသော သတင်းစကား။
မည်သည့်ဖိုင်၊ မည်သည့်နေရာ (span)၊ မည်သည့်အမှားဖြစ်သည်ကို ညွှန်ပြသည်။
`zepa check` ဖြင့် program မ run ခင် diagnostic များကို ကြည့်နိုင်သည်။

## 10. Formatter (ကုဒ် ပုံစံညှိသူ)

ကုဒ်၏ နေရာလွတ်၊ စာကြောင်းခွဲပုံစံများကို စံပုံစံတစ်ခုတည်းအဖြစ်
အလိုအလျောက် ညှိပေးသော tool (`zepa fmt`)။ ကုဒ်၏ အဓိပ္ပါယ် မပြောင်းပါ။

## 11. LSP (Language Server Protocol)

Editor (ဥပမာ VS Code) နှင့် Zepa tool တို့ စကားပြောနိုင်သော စံနည်းလမ်း။
`zepa lsp` က hover အချက်အလက်၊ go-to-definition၊ rename၊
diagnostic စသည်တို့ကို editor အတွင်း ပေးသည်။

## 12. VM (Virtual Machine)

Zepa program များကို run ပေးသော runtime စက်။ Compiler က ထုတ်သော
ကုဒ်ကို VM က ဖတ်ပြီး လုပ်ဆောင်သည်။

## 13. Bootstrap / B4

Zepa compiler က မိမိကိုယ်ကို ပြန်တည်ဆောက်နိုင်မှု အဆင့်ဆင့် သက်သေပြခြင်း
(bootstrap)။ B4 သည် ထိုသက်သေ၏ အဆင့်တစ်ခုဖြစ်သည်။
**v2.14.0 တွင် B4 သည် partial ဖြစ်သည်** — Linux + Windows သက်သေသာ
ရှိပြီး macOS အပိုင်း ကျန်သေးသည်။ Full 3-platform B4 ဟု မပြောရပါ။

## 14. Self-hosted (`self_hosted=false`)

Language တစ်ခုက မိမိ compiler ကို မိမိဘာသာစကားဖြင့်ပင် ရေးပြီး
တည်ဆောက်နိုင်သောအခါ self-hosted ဟု ခေါ်သည်။
**Zepa သည် ယခုအချိန်ထိ self-hosted မဖြစ်သေးပါ** (`self_hosted=false`) —
လက်ရှိ CLI သည် Rust ဖြင့် ရေးထားသော reference implementation ဖြစ်သည်။

## 15. Async / Await

အချိန်ကြာနိုင်သော အလုပ် (ဥပမာ network/file စောင့်ခြင်း) ကို program
တစ်ခုလုံး ရပ်မထားဘဲ စောင့်နိုင်သော ရေးနည်း။ `async` က ထိုလုပ်ဆောင်ချက်ကို
မှတ်သားပြီး `await` က ရလဒ်ကို စောင့်ယူသည်။

---

*မှတ်ချက်: `http_serve` သည် v2.14.0 တွင် မပါသေးပါ (master ပေါ်တွင်
v2.15 အတွက် ဖြစ်သည်) — ထို့ကြောင့် ဤအဘိဓာန်တွင် မထည့်ထားပါ။*
