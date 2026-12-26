# Log analyzer

Parses `timestamp LEVEL source message` lines with a pure, tested core
(`parse_line` / `analyze` / `rank` / `render` in `src/app.zp`) and a thin
entry point (`main.zp`) that owns environment input and file reading.
Malformed lines are counted and reported with a reason, never guessed at.

## Run / test (from this directory)

```sh
zepa check .
zepa test .
zepa run main.zp
ZEPA_LOG_LEVEL=ERROR zepa run main.zp
ZEPA_LOG_FILE=sample.log zepa run main.zp
```

Output: one JSON report line (total/parsed/malformed, ranked levels and
sources, grouped top errors), then a readable text summary.

## Honest limitations

- Input arrives via environment variables, not argv: the native runner
  does not pass guest argv yet (verified on 2.13.0).
- Whole file is read into memory; no streaming, no timestamp parsing or
  time-range filtering, messages split on single spaces only.

---

# Log analyzer (မြန်မာ)

`timestamp LEVEL source message` ပုံစံ log line များကို pure ဖြစ်ပြီး
test ရေးထားသော core (`src/app.zp`) ဖြင့် ခွဲခြမ်းကာ level/source အလိုက်
ရေတွက်၊ အမှား အများဆုံးကို စီစဉ်ပြပေးသည်။ ပုံစံမမှန်သော line များကို
အကြောင်းပြချက်နှင့်တကွ သီးသန့်ဖော်ပြသည်။

```sh
zepa check .
zepa test .
zepa run main.zp
ZEPA_LOG_LEVEL=ERROR zepa run main.zp
```

ကန့်သတ်ချက် — argv အစား environment variable သုံးရသည်၊ file တစ်ခုလုံး
memory ထဲဖတ်သည်၊ timestamp အချိန်အပိုင်း စစ်ထုတ်ခြင်း မပါသေးပါ။
