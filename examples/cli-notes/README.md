# CLI notes tool

A small command-line notes app with a pure, tested core
(`parse_action` / `apply_action` / `render` in `src/app.zp`) and a thin
entry point (`main.zp`) that owns environment input and JSON file
persistence.

## Run / test (from this directory)

```sh
zepa check .
zepa test .
ZEPA_NOTES_CMD=add ZEPA_NOTES_TEXT="learn zepa" zepa run main.zp
ZEPA_NOTES_CMD=list zepa run main.zp
ZEPA_NOTES_CMD=done ZEPA_NOTES_ID=1 zepa run main.zp
ZEPA_NOTES_CMD=search ZEPA_NOTES_TEXT=zepa zepa run main.zp
```

Data file: `ZEPA_NOTES_FILE` (default `notes.json` at the project
root; file I/O is confined to the entry file's directory tree). Commands: `add`, `list`, `done`, `search`, `help`.
Unknown commands and missing arguments return structured JSON errors.

## Honest limitations

- The command arrives via environment variables, not argv: the native
  runner does not pass guest argv yet (`zepa run file.zp extra` is a
  usage error in 2.13.0, verified). When argv lands, only `main.zp`
  changes; the pure core is already argv-shaped.
- No stdin reading, no file locking, no atomic replace on save
  (`atomic_write` exists as a builtin but is not used here yet).

---

# CLI notes tool (မြန်မာ)

Pure ဖြစ်ပြီး test ရေးထားသော core (`src/app.zp` ထဲက `parse_action` /
`apply_action` / `render`) နှင့် environment input နှင့် JSON file
သိုလှောင်မှုကို ကိုင်တွယ်သော entry point (`main.zp`) ပါဝင်သည့်
command-line notes app ဖြစ်သည်။

## Run / test (ဤ directory မှ)

```sh
zepa check .
zepa test .
ZEPA_NOTES_CMD=add ZEPA_NOTES_TEXT="learn zepa" zepa run main.zp
ZEPA_NOTES_CMD=list zepa run main.zp
ZEPA_NOTES_CMD=done ZEPA_NOTES_ID=1 zepa run main.zp
ZEPA_NOTES_CMD=search ZEPA_NOTES_TEXT=zepa zepa run main.zp
```

Data file — `ZEPA_NOTES_FILE` (default project root က `notes.json`;
file I/O သည် entry file ၏ directory tree အတွင်းသာ ကန့်သတ်ထားသည်)။
Command များ — `add`၊ `list`၊ `done`၊ `search`၊ `help`။ မသိသော command နှင့်
argument လိုအပ်ချက်များကို structured JSON error အဖြစ် ပြန်ပေးသည်။

## ကန့်သတ်ချက်များ (အမှန်အတိုင်း)

- Command ကို argv ဖြင့်မဟုတ် environment variable ဖြင့် ပေးရသည် — native
  runner သည် guest argv ကို မပို့သေးပါ (`zepa run file.zp extra` သည်
  2.13.0 တွင် usage error ဖြစ်ကြောင်း စစ်ဆေးပြီး)။ argv ရလာလျှင်
  `main.zp` သာ ပြောင်းရန် လိုသည်။
- stdin ဖတ်ခြင်း၊ file locking၊ atomic save မပါဝင်သေးပါ။
