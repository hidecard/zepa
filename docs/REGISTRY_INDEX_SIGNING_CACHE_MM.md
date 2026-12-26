# Registry index signing နှင့် cache

အခြေအနေ: structure ရောက်ပြီ၊ cryptographic verification ကို
**မဆိုသေးပါ**။ Maintainer က `index.json.asc` တင်ပြီး OpenPGP
verifier dependency ကို review လုပ်ထည့်ပြီးမှသာ verified ဟု
ဆိုနိုင်မည်။ လက်ရှိ live registry index သည် checksum-only သာ
ဖြစ်သည်။

## Signature policy

`zepa search`/`info`၊ `zepa add`၊ `publish --dry-run` index
check နှင့် dependency resolution အားလုံးသည် policy တစ်ခုတည်း
(`native/src/registry_index.rs`) ဖြင့် index ကို load လုပ်သည်။

- Sibling detached signature (`<index>.asc`) ရှိလျှင် fetch
  လုပ်သည်။
- **Signature မရှိ (remote):** warning ပြပြီး checksum-only ဖြင့်
  ဆက်လုပ်သည်။ လက်ရှိ unsigned live registry ဆက်အလုပ်လုပ်သည်။
- **ရှိသော်လည်း malformed** (armored OpenPGP မဟုတ်၊ အရွယ်လွန်):
  အမြဲ fail closed။
- **ရှိပြီး ပုံစံမှန်:** ဤ build တွင် OpenPGP verifier မပါသေးပါ
  (လက်ရှိ dependency များမှာ base64/serde_json/regex/sha2 နှင့်
  host rusqlite/ureq သာ; rPGP ကဲ့သို့ pure-Rust OpenPGP crate ကို
  trust path ထဲ ထည့်ရန် owner dependency review လိုသည်)။
  Index ကို `index_signature: "unverified"` ဟု warning နှင့်ပြပြီး
  `"verified"` ဟု ဘယ်တော့မှ မဆိုပါ။ Verifier ရောက်လာလျှင်
  ပယ်ချခံရသော signature (bad signature၊ signer မှား၊ expired/
  revoked key) သည် fail closed ဖြစ်မည်။
- **Required mode** (search/info တွင် `--require-signature`၊ သို့မဟုတ်
  `ZEPA_REGISTRY_REQUIRE_SIGNATURE=1`): signature မရှိ၊ fetch မရ၊
  verify မရလျှင် fail closed။
- **Pinned fingerprint:** `ZEPA_REGISTRY_SIGNING_FINGERPRINT` တွင်
  maintainer OpenPGP fingerprint (40 hex၊ space ခွင့်ပြု) ထည့်နိုင်သည်။
  Binary ထဲတွင် fingerprint မထည့်ရသေးပါ — key holder က တန်ဖိုးကို
  အတည်ပြုပြီးမှ code ထဲ pin လုပ်ရမည်။
- Local file / `file://` index သည် trusted input ဖြစ်သည်:
  sibling `.asc` မရှိလျှင် တိတ်ဆိတ်ပြီး၊ malformed ရှိလျှင် fail ဖြစ်သည်။

အစီအစဉ်မှာ maintainer က live index ကို အရင် sign လုပ်၊ ပြီးမှ
verify-with-warning release၊ နောက်ဆုံး fail-closed default ဖြစ်သည်။

## Search/info index cache

- `zepa search`/`info` fetch လုပ်သော remote index ကို source URL
  အလိုက် `ZEPA_CACHE_DIR/registry-index`၊ မရှိလျှင် platform cache
  dir (`$XDG_CACHE_HOME/zepa/registry-index`၊
  `~/Library/Caches/zepa/registry-index`၊
  `%LOCALAPPDATA%\zepa\cache\registry-index`၊ သို့မဟုတ်
  `~/.cache/zepa/registry-index`) တွင် cache လုပ်သည်။
- TTL: `ZEPA_REGISTRY_CACHE_TTL` စက္ကန့်၊ default 3600။ TTL အတွင်း
  network မသုံးဘဲ cache သုံးသည်။ `0` ဆိုလျှင် အမြဲ revalidate
  လုပ်သည်။ `--refresh` က refetch အတင်းလုပ်သည်။
- `--offline` (သို့မဟုတ် `ZEPA_OFFLINE=1`) သည် အသက်မည်မျှဖြစ်စေ
  cached index ကို warning နှင့်သုံးသည်။ Cache မရှိလျှင် ယခင်
  error အတိုင်းပင်။ Network failure တွင်လည်း cached index သို့
  warning ဖြင့် fallback လုပ်သည် (search/info သာ)။
- Cached bytes ကို ဖတ်တိုင်း metadata နှင့် SHA-256 ပြန်စစ်ပြီး
  cached `.asc` ကိုလည်း signature policy ဖြင့် ပြန်စစ်သည်။
  ပျက်နေသော entry ကို ယုံကြည်မသုံးဘဲ ပယ်ချသည်။ Write များသည်
  atomic (temp file + rename၊ metadata နောက်ဆုံး) ဖြစ်သည်။
- Resolution (`add`/install/lock) သည် ဤ cache ကို **မသုံးပါ**:
  stale index က yank သို့မဟုတ် security removal ကို တိတ်တဆိတ်
  ဖုံးကွယ်မထားစေရန်။ `zepa clean` သည် project-scoped သာဖြစ်ပြီး
  user index cache ကို မထိပါ။
- JSON output တွင် `index_signature`
  (`"verified" | "absent" | "unverified"`) နှင့် `index_cache`
  (`{from_cache, age_seconds, stale}` သို့မဟုတ် local index အတွက်
  `null`) ပါလာသည်။ Warning များသည် `--json` mode တွင်ပင်
  stderr သို့ သွားသည်။

## မပြီးသေးသည်များ

- OpenPGP verifier dependency ဆုံးဖြတ်ချက်နှင့်
  `IndexSignatureVerifier` seam နောက်တွင် implementation
  (fixture test များ: throwaway test key၊ tampered index၊
  wrong key၊ expired key)။
- Maintainer က live index အတွက် `index.json.asc` တင်ရန်နှင့်
  binary ထဲ pin လုပ်မည့် fingerprint အတည်ပြုရန်။
- Conditional revalidation (ETag/If-Modified-Since, 304) — TTL
  ကုန်လျှင် လက်ရှိတွင် အပြည့် refetch လုပ်သည်။
- `zepa registry gc` က index-cache entry များ ရှင်းရန်။
