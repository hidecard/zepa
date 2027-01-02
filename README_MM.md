# Zepa — AI-Native Programming Language

![Zepa AI-Native Programming Language banner](assets/branding/zap-banner.png)

[![CI](https://github.com/hidecard/zepa/actions/workflows/ci.yml/badge.svg)](https://github.com/hidecard/zepa/actions/workflows/ci.yml) [![Release](https://img.shields.io/github/v/release/hidecard/zepa)](https://github.com/hidecard/zepa/releases/latest) [![License](https://img.shields.io/github/license/hidecard/zepa)](LICENSE) [![Docs](https://img.shields.io/badge/docs-EN%20%2F%20MM-blue)](https://zepalang-dev.github.io/Zepa-Docs/) [![Studio](https://img.shields.io/badge/try-Zepa%20Studio-purple)](https://zepalang-dev.github.io/zepa-studio/) [![npm](https://img.shields.io/npm/v/%40zepalang%2Fsdk?label=%40zepalang%2Fsdk)](https://www.npmjs.com/package/@zepalang/sdk) [![PyPI](https://img.shields.io/pypi/v/zepa-sdk)](https://pypi.org/project/zepa-sdk/) [![crates.io](https://img.shields.io/crates/v/zepa-sdk)](https://crates.io/crates/zepa-sdk) [![VS Code](https://img.shields.io/badge/VS%20Code-extension-blue)](https://marketplace.visualstudio.com/items?itemName=Arkaryan.zaplang-support)

[English](README.md) · **မြန်မာ** · [Documentation hub (EN)](docs/DOCUMENTATION_NAVIGATION_EN.md) · [Documentation hub (MM)](docs/DOCUMENTATION_NAVIGATION_MM.md) · [Language guide](docs/LEARN_ZEPA_MM.md) · [Roadmap](docs/ROADMAP.md) · [Roadmap board](https://github.com/users/hidecard/projects/6) · [Contributors](docs/CONTRIBUTORS.md)

> **ကြေညာချက်:** [v2.16.0 release notes](https://github.com/hidecard/zepa/releases/tag/v2.16.0) · [Discussion #28](https://github.com/hidecard/zepa/discussions/28)

Zepa သည် standalone native CLI နှင့် runtime ပါဝင်သော၊ ဖတ်ရလွယ်သည့် AI-native programming language ဖြစ်သည်။ လူများနှင့် AI coding tools များက `.zp` source ကို ရှင်းလင်းသော diagnostics များဖြင့် ဖတ်၊ ရေး၊ စစ်ဆေး၊ format လုပ်၊ test လုပ်နိုင်ရန် ဒီဇိုင်းဆွဲထားသည်။

Zepa ကို ယခင်က **Zap** ဟု ခေါ်ခဲ့သည်။ Source files များသည် `.zp` extension ကိုပင် ဆက်သုံးပြီး၊ legacy `zap.toml`, `zap.lock` နှင့် `ZAP_*` environment names များကိုလည်း fallback အဖြစ် ဆက်ဖတ်နိုင်သည်။ [CHANGELOG.md](CHANGELOG.md) ကို ကြည့်ပါ။

## Contents

- [Current status](#current-status)
- [Install](#install)
- [Quick start](#quick-start)
- [Language at a glance](#language-at-a-glance)
- [CLI essentials](#cli-essentials)
- [Packages and registry](#packages-and-registry)
- [SDKs and editor](#sdks-and-editor)
- [Documentation](#documentation)
- [Contributing](#contributing)
- [Contributors](#contributors)
- [Community and support](#community-and-support)
- [License](#license)

## Current status

| Item | Current value |
| --- | --- |
| လက်ရှိ release line | `v2.16.0` |
| Source files | `.zp` (အများအားဖြင့် `main.zp`) |
| Project files | `zepa.toml`, `zepa.lock` (legacy `zap.toml` / `zap.lock` ဆက်ဖတ်နိုင်သည်) |
| Runtime | Standalone native CLI/runtime; Zepa programs များ run ရန် Python, Node.js, Rust runtime မလိုပါ |
| Release platforms | Linux x86_64, Windows x86_64 (macOS ARM64 asset pending — ကျန်သေး) |
| Bootstrap အတင့် | B4 partial (Linux+Windows, CI #1466 green 22/22 on tag `f38ffa2` (2027-01-02)), macOS ကျန်သေး — full 3-platform B4 မဟုတ် / full green မဟုတ်; နောက်ဆုံး full 3-platform အထောက်အထား CI #1303 (`6a471fa`); `self_hosted=false` |
| Reference implementation | Rust native CLI/runtime သည် complete semantics ၏ owner အဖြစ် ဆက်ရှိနေသည် (`self_hosted=false`) |
| License | MIT |

**ရိုးသားသော ကန့်သတ်ချက်:** ဒီ tree အတွက် B4 အထောက်အထားက partial ပါ (Linux+Windows, CI #1466 green 22/22 on tag `f38ffa2` (2027-01-02); macOS ကျန်သေး; နောက်ဆုံး full 3-platform အထောက်အထား CI #1303, `6a471fa`) နှင့် acceptance contract ကိုသာ လွှမ်းခြုံသည်။ Zepa ဖြင့် ရေးထားသော implementation က language semantics အားလုံးကို ပိုင်ဆိုင်ပြီဟု မဆိုလိုသေးပါ။ Rust reference implementation ကပင် ဆက်ပိုင်ဆိုင်နေသည် (`self_hosted=false`)။

English နှင့် မြန်မာ နှစ်ဘာသာလုံး sync လုပ်ထားသော canonical status: [docs/CURRENT_STATUS_EN.md](docs/CURRENT_STATUS_EN.md) · [docs/CURRENT_STATUS_MM.md](docs/CURRENT_STATUS_MM.md)။ Release history: [CHANGELOG.md](CHANGELOG.md)။

## Install

Linux သို့မဟုတ် Windows archive ကို [v2.16.0 release](https://github.com/hidecard/zepa/releases/tag/v2.16.0) မှ download လုပ်ပြီး per-archive `.sha256` file နှင့် တိုက်စစ်၊ extract လုပ်၊ `zepa` ကို `PATH` ပေါ်တင်ပါ။ **macOS ကျန်သေးသည်:** v2.16.0 တွင် macOS archive, code signatures, release manifest မပါသေးပါ — signature တိုက်စစ်စရာ မရှိသေးပါ။

| Platform | Archive |
| --- | --- |
| Linux x86_64 | `zepa-2.16.0-linux-x86_64.tar.gz` |
| macOS ARM64 | `zepa-2.16.0-macos-arm64.tar.gz` (pending — download လုပ်၍ မရသေးပါ; macOS asset ကျန်သေး) |
| Windows x86_64 | `zepa-2.16.0-windows-x86_64.zip` |

ဤ release တွင် macOS x86_64 (Intel) archive မပါပါ။ Intel Mac အသုံးပြုသူများ source မှ build လုပ်နိုင်သည်။ Install ကို user-owned directory တွင်ထားပါ — administrator rights မလိုပါ။

```bash
# Linux
tar -xzf zepa-2.16.0-linux-x86_64.tar.gz
cd zepa
bash install.sh
zepa --version

# macOS (ARM64) — pending, v2.16.0 archive မရသေးပါ; source မှ build လုပ်ပါ။
```

```bat
:: Windows (x86_64), zepa-2.16.0-windows-x86_64.zip ကို extract လုပ်ပြီးနောက်
cd C:\Zepa
install_windows.bat
zepa.exe --version
```

Platform အလိုက် install နှင့် verification အသေးစိတ်ကို [language guide](docs/LEARN_ZEPA_MM.md) တွင် ကြည့်ပါ။

## Quick start

Project တစ်ခု ဖန်တီးပြီး run၊ check၊ format၊ test လုပ်ပါ:

```bash
zepa new my_app
cd my_app
zepa run main.zp
zepa check main.zp
zepa fmt main.zp
zepa test
```

ပထမဆုံး program:

```zepa
fn greet(name) {
    return "Hello, " + name + "!"
}

print(greet("Zepa"))
```

Projects များသည် ရိုးရှင်းပြီး user-managed ဖြစ်သည် — hidden registry မရှိပါ။ ပုံမှန် project တွင် `main.zp`, `zepa.toml` နှင့် app လိုအပ်သလို `models/`, `functions/`, `ui/`, `routes/`, `middleware/`, `migrations/`, `admin/`, `public/`, `tests/` folders များ ပါဝင်သည်။

## Language at a glance

- **ဖတ်ရလွယ်သော syntax** — functions, classes, modules နှင့် control flow (`if` / `elif` / `else`, loops, `try` / `except`)။
- **Static checking** — `zepa check` မှ type inference နှင့် ရှင်းလင်းသော diagnostics များ။
- **Web-native** — `.zp` files များဖြင့် web apps ဆောက်ရန် routes, middleware, UI support။ `http_serve` / `http_serve_options` (handler-form HTTP serving, network capability, dev server — sequential, TLS မပါ) v2.16.0 တွင် ပါဝင်သည်။
- **Data builtins** — capability-gated, workspace-confined SQLite builtins (`db_open` / `db_exec` / `db_query` / `db_close`) နှင့် `constant_time_equals`။
- **AI-friendly tooling** — deterministic formatting (`zepa fmt`), tests (`zepa test`) နှင့် AI coding tools အတွက် machine-readable output။

## CLI essentials

| Task | Command |
| --- | --- |
| Project ဖန်တီးရန် | `zepa new <name>` |
| Program run ရန် | `zepa run main.zp` |
| Types နှင့် diagnostics စစ်ရန် | `zepa check main.zp` |
| Source format လုပ်ရန် | `zepa fmt main.zp` |
| Tests run ရန် | `zepa test` |
| Packages ရှာရန် | `zepa search <query>` |
| Packages list / inspect | `zepa list` · `zepa info <package>` |
| Package add / remove | `zepa add <package>` · `zepa remove <package>` |
| Package cache ရှင်းရန် | `zepa clean` |
| Publishing preview | `zepa publish --dry-run` |
| Version ပြရန် | `zepa --version` |

## Packages and registry

Package registry သည် 2026-12-26 တွင် live ဖြစ်ခဲ့သည်။ Index သည် <https://zepalang-dev.github.io/zepa-packages/index.json> တွင်ရှိပြီး registry repository မှာ [ZepaLang-Dev/zepa-packages](https://github.com/ZepaLang-Dev/zepa-packages) ဖြစ်သည်။

- **Official packages 79 ခု** register လုပ်ထားသည်။ `test`, `json`, `log`, `sqlite`, `jwt` တို့ကို ယခု သုံးနိုင်ပြီး `env`, `datetime`, `csv`, `http`, `markdown` အပါအဝင် live index တွင် ပါဝင်သည် (validate registry CI green)။ Index တွင် ပါဝင်ခြင်းသည် package တိုင်း feature-complete ဖြစ်သည်ဟု မဆိုလိုပါ။ Resolver/semver မှာ partial ဖြစ်နေဆဲဖြစ်ပြီး `self_hosted=false` ဖြစ်သည်။
- Packages များကို checksum-verified `.zpkg` artifacts အဖြစ် ပို့သည်။ `zepa add json` ယခု အလုပ်လုပ်သည်။
- Bundled templates လေးခု ရှိသည်: `hello`, `cli`, `api`, `library`။
- **ရိုးသားသော အခြေအနေ:** index checksum verification အလုပ်လုပ်သော်လည်း maintainer signing (`_index.json.asc`) pending ဖြစ်နေသေးသဖြင့် signature verification ကို မကြေညာသေးပါ။

Package guide: [docs/PACKAGE_EN.md](docs/PACKAGE_EN.md) · [docs/PACKAGE_MM.md](docs/PACKAGE_MM.md)။

## SDKs and editor

SDKs (v0.3.0) များသည် `zepa` CLI ကို wrap လုပ်ထားသည် — CLI ကို အရင် install လုပ်ပါ။ SDKs များတွင် binary မပါပါ။

| Ecosystem | Install |
| --- | --- |
| JavaScript / TypeScript | `npm install @zepalang/sdk` |
| Python | `pip install zepa-sdk` |
| Rust | `cargo add zepa-sdk` |
| VS Code | [Zepalang extension](https://marketplace.visualstudio.com/items?itemName=Arkaryan.zaplang-support) — Marketplace v0.3.1 live (extension ID သည် Zap ခေတ်ကအတိုင်း မပြောင်းပါ) |
| Browser | [Zepa Studio](https://zepalang-dev.github.io/zepa-studio/) |

SDK source နှင့် releases: [ZepaLang-Dev/zepa-sdk](https://github.com/ZepaLang-Dev/zepa-sdk)။

AI agent tooling: [ZepaLang-Dev/zepa-skills](https://github.com/ZepaLang-Dev/zepa-skills) — Claude Code, Codex, Cursor အတွက် Agent Skills + MCP server (v0.3.1)။

## Documentation

English နှင့် မြန်မာ documentation များကို အတွဲလိုက် sync လုပ်ထားသည်။ Navigation hubs များမှ စပါ: [docs/DOCUMENTATION_NAVIGATION_EN.md](docs/DOCUMENTATION_NAVIGATION_EN.md) · [docs/DOCUMENTATION_NAVIGATION_MM.md](docs/DOCUMENTATION_NAVIGATION_MM.md)။

| Topic | English | မြန်မာ |
| --- | --- | --- |
| Learn Zepa | [docs/LEARN_ZEPA_EN.md](docs/LEARN_ZEPA_EN.md) | [docs/LEARN_ZEPA_MM.md](docs/LEARN_ZEPA_MM.md) |
| Simple examples | [docs/SIMPLE_EXAMPLES_EN.md](docs/SIMPLE_EXAMPLES_EN.md) | [docs/SIMPLE_EXAMPLES_MM.md](docs/SIMPLE_EXAMPLES_MM.md) |
| Usage | [docs/USAGE_EN.md](docs/USAGE_EN.md) | [docs/USAGE_MM.md](docs/USAGE_MM.md) |
| Syntax guide | [docs/SYNTAX_GUIDE_EN.md](docs/SYNTAX_GUIDE_EN.md) | [docs/SYNTAX_GUIDE_MM.md](docs/SYNTAX_GUIDE_MM.md) |
| Language specification | [docs/LANGUAGE_SPEC_EN.md](docs/LANGUAGE_SPEC_EN.md) | [docs/LANGUAGE_SPEC_MM.md](docs/LANGUAGE_SPEC_MM.md) |
| Standard library | [docs/STDLIB_INDEX_EN.md](docs/STDLIB_INDEX_EN.md) | [docs/STDLIB_INDEX_MM.md](docs/STDLIB_INDEX_MM.md) |
| Packages | [docs/PACKAGE_EN.md](docs/PACKAGE_EN.md) | [docs/PACKAGE_MM.md](docs/PACKAGE_MM.md) |
| Framework / web | [docs/FRAMEWORK_EN.md](docs/FRAMEWORK_EN.md) · [docs/ZEPA_WEB_NATIVE_EN.md](docs/ZEPA_WEB_NATIVE_EN.md) | [docs/FRAMEWORK_MM.md](docs/FRAMEWORK_MM.md) · [docs/ZEPA_WEB_NATIVE_MM.md](docs/ZEPA_WEB_NATIVE_MM.md) |
| Deployment | [docs/DEPLOYMENT_EN.md](docs/DEPLOYMENT_EN.md) | [docs/DEPLOYMENT_MM.md](docs/DEPLOYMENT_MM.md) |
| Current status | [docs/CURRENT_STATUS_EN.md](docs/CURRENT_STATUS_EN.md) | [docs/CURRENT_STATUS_MM.md](docs/CURRENT_STATUS_MM.md) |
| FAQ | [docs/FAQ_EN.md](docs/FAQ_EN.md) | [docs/FAQ_MM.md](docs/FAQ_MM.md) |

နောက်ထပ်: [repository structure](docs/REPO_STRUCTURE.md), [B4 certification](docs/BOOTSTRAP_B4_CERTIFICATION_EN.md), [roadmap](docs/ROADMAP.md) နှင့် hosted docs <https://zepalang-dev.github.io/Zepa-Docs/>။

## Contributing

Contributions များကို ကြိုဆိုပါသည်။ [CONTRIBUTING.md](CONTRIBUTING.md) ကို အရင်ဖတ်ပြီး [good first issue](https://github.com/hidecard/zepa/issues?q=is%3Aissue+is%3Aopen+label%3A%22good+first+issue%22) တစ်ခု ရွေးပါ သို့မဟုတ် [contributors roadmap discussion](https://github.com/hidecard/zepa/discussions/28) တွင် ပါဝင်ပါ။ တစ်ခုခုကို ပြောင်းလျှင် English နှင့် မြန်မာ documentation နှစ်ခုလုံးကို sync လုပ်ထားပါ။

## Contributors

Zepa ကို တည်ဆောက်သူ အားလုံးကို ကျေးဇူးတင်ပါသည်:

| Avatar | Contributor | Role |
| --- | --- | --- |
| <img src="https://github.com/hidecard.png?size=128" width="64" alt="hidecard"> | [hidecard](https://github.com/hidecard) | Creator and maintainer |
| <img src="https://github.com/yhacomputer-yit.png?size=128" width="64" alt="yhacomputer-yit"> | [yhacomputer-yit](https://github.com/yhacomputer-yit) | Contributor |
| <img src="https://github.com/AndrewDisco.png?size=128" width="64" alt="AndrewDisco"> | [AndrewDisco](https://github.com/AndrewDisco) | Contributor |
| <img src="https://github.com/ARTA-MA.png?size=128" width="64" alt="ARTA-MA"> | [ARTA-MA](https://github.com/ARTA-MA) | Contributor |
| <img src="https://github.com/manus-agent.png?size=128" width="64" alt="manus-agent"> | [manus-agent](https://github.com/manus-agent) | AI-assisted contributions |
| <img src="https://avatars.githubusercontent.com/u/41898282?v=4&s=128" width="64" alt="github-actions[bot]"> | [github-actions[bot]](https://github.com/apps/github-actions) | Automation |
| <img src="https://avatars.githubusercontent.com/in/1143301?v=4&s=128" width="64" alt="Copilot"> | [Copilot](https://github.com/apps/copilot-swe-agent) | AI-assisted contributions |
| <img src="https://avatars.githubusercontent.com/in/8115157?v=4&s=128" width="64" alt="devin-ai-integration[bot]"> | [devin-ai-integration[bot]](https://github.com/apps/devin-ai-integration) | AI-assisted contributions |

အပြည့်အစုံစာရင်း: [CONTRIBUTORS.md](CONTRIBUTORS.md) · [docs/CONTRIBUTORS.md](docs/CONTRIBUTORS.md)။

## Community and support

- မေးခွန်းများနှင့် အကြံများ: [GitHub Discussions](https://github.com/hidecard/zepa/discussions)
- Bugs နှင့် feature requests: [GitHub Issues](https://github.com/hidecard/zepa/issues)
- ကြေညာချက်များ: [Discussions](https://github.com/hidecard/zepa/discussions/categories/announcements)
- Roadmap board (Now / Next / Later / Done): [Zepa Roadmap](https://github.com/users/hidecard/projects/6)
- Browser တွင် Zepa စမ်းရန်: [Zepa Studio](https://zepalang-dev.github.io/zepa-studio/)

## License

Zepa ကို [MIT License](LICENSE) ဖြင့် ထုတ်ဝေထားသည်။
