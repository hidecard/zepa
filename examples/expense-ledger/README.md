# Expense ledger

A small kyat expense tracker with a pure, tested core
(`parse_action` / `apply_action` / `budget_status` in `src/app.zp`) and a
thin entry point (`main.zp`) that owns environment input and JSON file
persistence. Money is integer kyat only — no fractions, no float rounding.
Monthly reports show category totals against budgets; spending in a
category with no budget is shown as over with limit 0, never hidden.

## Run / test (from this directory)

```sh
zepa check .
zepa test .
ZEPA_EXPENSE_CMD=add ZEPA_EXPENSE_CATEGORY=food ZEPA_EXPENSE_AMOUNT=5000 ZEPA_EXPENSE_DATE=2026-12-26 ZEPA_EXPENSE_NOTE=lunch zepa run main.zp
ZEPA_EXPENSE_CMD=list zepa run main.zp
ZEPA_EXPENSE_CMD=report ZEPA_EXPENSE_MONTH=2026-12 zepa run main.zp
```

Data file: `ZEPA_EXPENSE_FILE` (default `expenses.json`, seeded with
three sample entries). Budgets live in `default_budgets()` in
`src/app.zp` — edit them there.

## Honest limitations

- Input arrives via environment variables, not argv: the native runner
  does not pass guest argv yet (verified on 2.13.0).
- Integer kyat only (no pyas, no other currencies, no exchange rates);
  dates are shape-checked text, not a calendar (2026-02-31 passes);
  no edit/delete command, no file locking or atomic save.

---

# Expense ledger (မြန်မာ)

ကျပ်ငွေ အသုံးစရိတ် မှတ်တမ်းဖြစ်ပြီး pure ဖြစ်ပြီး test ရေးထားသော core
(`src/app.zp`) နှင့် JSON file သိုလှောင်မှုပါဝင်သည်။ လအလိုက် report တွင်
category အလိုက် စုစုပေါင်းနှင့် budget ကျော်/မကျော် ပြပေးသည်။ budget
မရှိသော category ၏ အသုံးကို limit 0 ဖြင့် OVER ဟု ဖော်ပြသည်။

```sh
zepa check .
zepa test .
ZEPA_EXPENSE_CMD=report ZEPA_EXPENSE_MONTH=2026-12 zepa run main.zp
```

ကန့်သတ်ချက် — argv အစား environment variable သုံးရသည်၊ ကျပ်အပြည့်သာ
ဖြစ်သည်၊ ရက်စွဲကို ပုံစံသာ စစ်သည်၊ ပြင်/ဖျက် command မပါသေးပါ။
