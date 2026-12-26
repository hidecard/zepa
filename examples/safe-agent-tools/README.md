# Safe agent tools

A reference implementation of the agent tool contract: every tool
declares its input schema, permission, timeout, and retry policy; a
call runs only when a grant covers its permission + resource
(deny-by-default); and every attempt appends a hash-chained audit
entry that `verify_audit()` can check for tampering. Audit entries
store the SHA-256 of the input, never the raw input.

Tools: `read_note` (fs.read, granted for `./data`), `write_note`
(fs.write, **denied**), `summarize` (pure), `run_command` (process,
**denied**, and its executor fails closed even if granted). Path
traversal (`./data/../secret.txt`) is denied despite the grant prefix.
A step budget refuses calls past the limit — and audits the refusal.

## Run / test (from this directory)

```sh
zepa check .
zepa test .
zepa run main.zp    # scripted session; writes audit.json
```

## Honest limitations

- SDK-level reference implementation, **not runtime enforcement**:
  code that skips `run_tool()` can still call builtins directly.
  Builtin-level deny, timeout kill, and signed audit export are plan
  work (M5), not claimed here.
- Timeout/retry are contract fields; nothing enforces them yet.
- The audit chain detects tampering but is not anchored anywhere
  external, so a full rewrite with recomputed hashes would verify.

---

# Safe agent tools (မြန်မာ)

Agent tool contract ၏ reference implementation ဖြစ်သည် — tool တိုင်းသည်
input schema၊ permission၊ timeout၊ retry policy ကို ကြေညာထားပြီး grant က
permission + resource ကို cover ဖြစ်မှသာ call run သည် (deny-by-default)။
Attempt တိုင်းသည် hash-chained audit entry တစ်ခု ထည့်သွင်းပြီး
`verify_audit()` ဖြင့် tampering ကို စစ်ဆေးနိုင်သည်။ Audit entry များတွင်
raw input မဟုတ်ဘဲ input ၏ SHA-256 ကိုသာ သိမ်းသည်။

Tool များ — `read_note` (fs.read၊ `./data` အတွက် granted)၊ `write_note`
(fs.write၊ **denied**)၊ `summarize` (pure)၊ `run_command` (process၊
**denied**၊ grant ရလျှင်ပင် executor က fail-closed ဖြစ်သည်)။ Path traversal
(`./data/../secret.txt`) ကို grant prefix ရှိသော်လည်း ငြင်းပယ်သည်။
Step budget ကျော်သော call များကို ငြင်းပယ်ပြီး ထိုငြင်းပယ်မှုကိုပါ audit လုပ်သည်။

## Run / test (ဤ directory မှ)

```sh
zepa check .
zepa test .
zepa run main.zp    # scripted session; audit.json ရေးသည်
```

## ကန့်သတ်ချက်များ (အမှန်အတိုင်း)

- SDK အဆင့် reference implementation သာ ဖြစ်ပြီး **runtime enforcement
  မဟုတ်ပါ** — `run_tool()` ကို ကျော်သော code သည် builtin များကို တိုက်ရိုက်
  ခေါ်နိုင်သေးသည်။ Builtin-level deny၊ timeout kill၊ signed audit export
  တို့သည် M5 plan အလုပ် ဖြစ်သည်။
- Timeout/retry သည် contract field များသာ ဖြစ်ပြီး enforce မလုပ်သေးပါ။
- Audit chain သည် tampering ကို ဖော်ထုတ်နိုင်သော်လည်း ပြင်ပ anchor မရှိပါ။
