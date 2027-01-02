# Zepa Roadmap (လမ်းကြောင်း)

> **ညွှန်ကြားချက်:** လုပ်ပြီးမှု ၁၅ ဆင့်، မီလိုန် ၇ ခုနဲ့ contributor tracker တို ထပ်မံဖတ်ရှုလိုပါက [TODO.md](../TODO.md) ကို ကြည့်ပါ။ ဤဖိုင်သည် အချိန်ကြာချက်အဖြစ် သုံးပါသည်။

> B4 status (literal): B4 partial (Linux+Windows, CI #1466 green 22/22), macOS ကျန်သေး — full 3-platform B4 မဟုတ် / full green မဟုတ်; နောက်ဆုံး full 3-platform အထောက်အထား CI #1303 (`6a471fa`); `self_hosted=false`; shipped CLI က Rust reference (`self_hosted=false`)။

> လက်ရှိ release: v2.15.0 ထုတ်ပြီး (2027-01-02, tag `f38ffa2`; Linux+Windows archive များသာ, macOS archive/signature/manifest ကျန်သေး)။ Registry index: official package 79 ခု live (signing ကျန်သေး, checksum-only); `web` package 0.2.0 live, `http_serve` handler v2.15.0 တွင် ပါ။ B4 partial (Linux+Windows, CI #1466 green 22/22), macOS ကျန်သေး — full 3-platform B4 မဟုတ်၊ full green မဟုတ်; နောက်ဆုံး full 3-platform အထောက်အထား CI #1303 (`6a471fa`); macOS asset ကျန်သေး; `self_hosted=false`။ Zepa Studio: WASM v2.14.0 pin, mirror entry 88 ခု။

## အလွန်အရေးကြီး Reference

| Resource | Location |
|---|---|
| Full roadmap (၁၅ ဆင့်) | [TODO.md](../TODO.md) |
| Repository ownership structure | [docs/REPO_STRUCTURE.md](REPO_STRUCTURE.md) |
| Cloud deployment guide | [docs/DEPLOYMENT_CLOUD_EN.md](DEPLOYMENT_CLOUD_EN.md) |
| B4 certification action plan | [docs/B4_CERTIFICATION_ACTION_PLAN.md](B4_CERTIFICATION_ACTION_PLAN.md) |
| Database provider strategy | [docs/DATABASE_PROVIDER_STRATEGY_EN.md](DATABASE_PROVIDER_STRATEGY_EN.md) |
| Community/adoption tracker (M7) | [docs/M7_ADOPTION_TRACKER.md](M7_ADOPTION_TRACKER.md) |
| Migration guide | [docs/MIGRATION_GUIDE_MM.md](MIGRATION_GUIDE_MM.md) |
| Bootstrap contract | [bootstrap/contracts/BOOTSTRAP_CONTRACT_MM.md](../bootstrap/contracts/BOOTSTRAP_CONTRACT_MM.md) |

## မီလိုန် ၇ ခု

| Milestone | Target | Status |
|---|---|---|
| **M1** — Stable Language | Parser, type checker, IR, diagnostics, tests stable | ✅ |
| **M2** — Native Compiler | Zepa → Native production quality | ✅ |
| **M3** — Self-hosted Zepa | Zepa → Zepa compiler → Zepa | 🔄 B4 candidate |
| **M4** — Package Ecosystem | `zepa install` working | ✅ |
| **M5** — Full-stack Web | Web + DB + API + Auth | ✅ |
| **M6** — Developer Experience | VS Code, LSP, Debugger, Formatter, Linter | ✅ |
| **M7** — Real-world Adoption | 100+ projects, 1000+ packages | 📊 Tracking |

## အကြံ့ချက်တို

- [Documentation Navigation](DOCUMENTATION_NAVIGATION_MM.md)
- [Current Status](CURRENT_STATUS_MM.md)
- [TODO.md](../TODO.md) — လုပ်ပြီးမှု ၁၅ ဆင့် အစီအစဉ်
