# Flashcard SRS

Flashcards scheduled with the SM-2 spaced-repetition algorithm in pure
integer arithmetic (`grade_card` / `due_cards` in `src/app.zp`), plus a
thin entry point (`main.zp`) for environment input and JSON persistence.
Ease is stored x100 (250 = 2.50) and days are integer day numbers passed
in by the caller, so scheduling is deterministic and fully testable.
Seed deck: three Myanmar vocabulary cards in `cards.json`.

## Run / test (from this directory)

```sh
zepa check .
zepa test .
ZEPA_CARDS_CMD=due ZEPA_CARDS_TODAY=100 zepa run main.zp
ZEPA_CARDS_CMD=grade ZEPA_CARDS_TODAY=100 ZEPA_CARDS_ID=1 ZEPA_CARDS_GRADE=5 zepa run main.zp
ZEPA_CARDS_CMD=add ZEPA_CARDS_TODAY=100 ZEPA_CARDS_FRONT=ထမင်း ZEPA_CARDS_BACK=rice zepa run main.zp
ZEPA_CARDS_CMD=list ZEPA_CARDS_TODAY=100 zepa run main.zp
```

Grades are 0-5; below 3 is a lapse (reps reset, due tomorrow).
Intervals: 1 day, 6 days, then previous interval x ease.

## Honest limitations

- Input arrives via environment variables, not argv: the native runner
  does not pass guest argv yet (verified on 2.13.0).
- Day numbers, not calendar dates — mapping "today" to a number is the
  caller's job; no deck import/export, no edit/delete, no file locking.

---

# Flashcard SRS (မြန်မာ)

SM-2 spaced-repetition နည်းဖြင့် flashcard များကို အချိန်ဇယားဆွဲပေးသည်။
Ease ကို x100 ဖြင့်သိမ်းပြီး ရက်ကို ကိန်းပြည့် day number အဖြစ် ပေးရသည်။
Grade 0-5 ဖြစ်ပြီး 3 အောက်ဆိုလျှင် lapse ဖြစ်ကာ မနက်ဖြန် ပြန်ပြသည်။
Interval များ — ၁ ရက်၊ ၆ ရက်၊ ထို့နောက် ယခင် interval x ease ဖြစ်သည်။

```sh
zepa check .
zepa test .
ZEPA_CARDS_CMD=due ZEPA_CARDS_TODAY=100 zepa run main.zp
```

ကန့်သတ်ချက် — argv အစား environment variable သုံးရသည်၊ calendar ရက်စွဲ
အစား day number သုံးရသည်၊ ပြင်/ဖျက် command မပါသေးပါ။
