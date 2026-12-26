# CSV + date report generator

Reads `data/sales.csv` (`date,region,amount`), validates real calendar dates (leap years included), groups totals by month and region, and prints + saves a deterministic report. Bad rows are skipped and reported with line numbers, never silently dropped. Pure core in `src/app.zp`; `main.zp` owns env + file I/O.

## Run / test (from this directory)

```sh
zepa check .
zepa test .
zepa run main.zp
ZEPA_REPORT_CSV=data/sales.csv ZEPA_REPORT_OUT=report.txt zepa run main.zp
```

## Honest limitations

- Simple CSV only: no quoted commas or embedded newlines. Amounts are integers (Zepa numbers). The registry `csv`/`datetime` packages (`zepa add csv`) cover larger inputs; this example is stdlib-only so it runs offline with no install step.
- Requires Zepa 2.13.0+; stdlib only, no dependencies to install.

---

# CSV + date report generator (မြန်မာ)

`data/sales.csv` (`date,region,amount`) ကို ဖတ်၍ calendar date အမှန်များကို စစ်ဆေးပြီး (leap year အပါအဝင်) month/region အလိုက် စုစုပေါင်းများ တွက်ကာ report ကို print ထုတ်၍ သိမ်းသည်။ မမှန်သော row များကို line number နှင့် တကွ ဖော်ပြ၍ ကျော်သွားသည်။

## Run / test (ဤ directory မှ)

```sh
zepa check .
zepa test .
zepa run main.zp
ZEPA_REPORT_CSV=data/sales.csv ZEPA_REPORT_OUT=report.txt zepa run main.zp
```

## ကန့်သတ်ချက်များ (အမှန်အတိုင်း)

- CSV အရိုးရှင်းသာ — quoted comma မပါ။ Amount များသည် integer ဖြစ်သည်။ Registry `csv`/`datetime` package များက ပိုကြီးသော input ကို ကိုင်တွယ်နိုင်သည်။
- Zepa 2.13.0+ လိုအပ်သည်။ Stdlib သာ သုံးပြီး install လုပ်စရာ မလိုပါ။
