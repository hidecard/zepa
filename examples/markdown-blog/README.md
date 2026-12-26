# Markdown blog / static page generator

Converts `posts/*.md` (with `title:`/`date:` front matter) to `out/*.html` plus an index, newest first. Documented subset: headings, paragraphs, lists, blockquotes, rules, code fences, inline `code` and **bold**. Source is HTML-escaped first, so posts cannot inject markup.

## Run / test (from this directory)

```sh
zepa check .
zepa test .
zepa run main.zp
ZEPA_BLOG_TITLE="My Blog" zepa run main.zp
```

## Honest limitations

- No directory-listing builtin yet, so the post list is explicit in `main.zp`. Links/images/tables are outside the subset and stay literal. The registry `markdown` package (`zepa add markdown`) covers fuller Markdown; this example is stdlib-only so it runs offline.
- Requires Zepa 2.13.0+; stdlib only, no dependencies to install.

---

# Markdown blog / static page generator (မြန်မာ)

`posts/*.md` ကို `out/*.html` နှင့် index အဖြစ် ပြောင်းပေးပြီး အသစ်ဆုံးကို အရင် ပြသည်။ Heading၊ paragraph၊ list၊ blockquote၊ rule၊ code fence၊ inline `code` နှင့် **bold** တို့ ပါဝင်သည်။ HTML escape အရင် လုပ်သဖြင့် markup ထိုးထည့်၍ မရပါ။

## Run / test (ဤ directory မှ)

```sh
zepa check .
zepa test .
zepa run main.zp
ZEPA_BLOG_TITLE="My Blog" zepa run main.zp
```

## ကန့်သတ်ချက်များ (အမှန်အတိုင်း)

- Directory listing builtin မရှိသေးသဖြင့် post စာရင်းကို `main.zp` တွင် တိုက်ရိုက် ရေးထားသည်။ Registry `markdown` package က ပိုပြည့်စုံသည်။
- Zepa 2.13.0+ လိုအပ်သည်။ Stdlib သာ သုံးပြီး install လုပ်စရာ မလိုပါ။
