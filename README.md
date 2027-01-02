# Zepa — AI-Native Programming Language

![Zepa AI-Native Programming Language banner](assets/branding/zap-banner.png)

[![CI](https://github.com/hidecard/zepa/actions/workflows/ci.yml/badge.svg)](https://github.com/hidecard/zepa/actions/workflows/ci.yml) [![Release](https://img.shields.io/github/v/release/hidecard/zepa)](https://github.com/hidecard/zepa/releases/latest) [![License](https://img.shields.io/github/license/hidecard/zepa)](LICENSE) [![Docs](https://img.shields.io/badge/docs-EN%20%2F%20MM-blue)](https://zepalang-dev.github.io/Zepa-Docs/) [![Studio](https://img.shields.io/badge/try-Zepa%20Studio-purple)](https://zepalang-dev.github.io/zepa-studio/) [![npm](https://img.shields.io/npm/v/%40zepalang%2Fsdk?label=%40zepalang%2Fsdk)](https://www.npmjs.com/package/@zepalang/sdk) [![PyPI](https://img.shields.io/pypi/v/zepa-sdk)](https://pypi.org/project/zepa-sdk/) [![crates.io](https://img.shields.io/crates/v/zepa-sdk)](https://crates.io/crates/zepa-sdk) [![VS Code](https://img.shields.io/badge/VS%20Code-extension-blue)](https://marketplace.visualstudio.com/items?itemName=Arkaryan.zaplang-support)

**English** · [မြန်မာ](README_MM.md) · [Documentation hub (EN)](docs/DOCUMENTATION_NAVIGATION_EN.md) · [Documentation hub (MM)](docs/DOCUMENTATION_NAVIGATION_MM.md) · [Language guide](docs/LEARN_ZEPA_EN.md) · [Roadmap](docs/ROADMAP.md) · [Roadmap board](https://github.com/users/hidecard/projects/6) · [Contributors](docs/CONTRIBUTORS.md)

> **Announcement:** [v2.16.0 release notes](https://github.com/hidecard/zepa/releases/tag/v2.16.0) · [Discussion #28](https://github.com/hidecard/zepa/discussions/28)

Zepa is a readable, AI-native programming language with a standalone native CLI and runtime. It is designed so people and AI coding tools can read, write, check, format, and test the same `.zp` source with clear diagnostics.

Zepa was formerly named **Zap**. Source files still use the `.zp` extension, and legacy `zap.toml`, `zap.lock`, and `ZAP_*` environment names remain readable as fallbacks; see [CHANGELOG.md](CHANGELOG.md).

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
| Current release line | `v2.16.0` |
| Source files | `.zp` (commonly `main.zp`) |
| Project files | `zepa.toml`, `zepa.lock` (legacy `zap.toml` / `zap.lock` still readable) |
| Runtime | Standalone native CLI/runtime; no Python, Node.js, or Rust runtime is required to run Zepa programs |
| Release platforms | Linux x86_64, Windows x86_64 (macOS ARM64 asset pending) |
| Bootstrap stage | B4 partial (Linux+Windows, CI #1466 green 22/22 on tag `f38ffa2` (2027-01-02)), macOS pending — not full 3-platform B4 / not full green; last full 3-platform evidence CI #1303 on `6a471fa`; `self_hosted=false` |
| Reference implementation | Rust native CLI/runtime remains the owner of complete semantics (`self_hosted=false`) |
| License | MIT |

**Honest boundary:** B4 evidence for this tree is partial (Linux+Windows, CI #1466 green 22/22 on tag `f38ffa2` (2027-01-02); macOS pending; last full 3-platform evidence CI #1303 on `6a471fa`) and covers the acceptance contract only. It does not mean the Zepa-written implementation owns all language semantics yet; the Rust reference implementation still does (`self_hosted=false`).

Canonical status, kept in sync in English and Burmese: [docs/CURRENT_STATUS_EN.md](docs/CURRENT_STATUS_EN.md) · [docs/CURRENT_STATUS_MM.md](docs/CURRENT_STATUS_MM.md). Release history: [CHANGELOG.md](CHANGELOG.md).

## Install

Download the Linux or Windows archive from the [v2.16.0 release](https://github.com/hidecard/zepa/releases/tag/v2.16.0), verify it against its per-archive `.sha256` file, extract it, and put `zepa` on your `PATH`. **macOS is pending:** v2.16.0 has no macOS archive, code signatures, or release manifest yet — there is nothing to verify a signature against in this release.

| Platform | Archive |
| --- | --- |
| Linux x86_64 | `zepa-2.16.0-linux-x86_64.tar.gz` |
| macOS ARM64 | `zepa-2.16.0-macos-arm64.tar.gz` (pending — not yet downloadable; macOS asset pending, see release notes) |
| Windows x86_64 | `zepa-2.16.0-windows-x86_64.zip` |

There is no macOS x86_64 (Intel) archive in this release; Intel Mac users can build from source. Keep the install in a user-owned directory — no administrator rights are needed.

```bash
# Linux
tar -xzf zepa-2.16.0-linux-x86_64.tar.gz
cd zepa
bash install.sh
zepa --version

# macOS (ARM64) — pending, no v2.16.0 archive yet; build from source for now.
```

```bat
:: Windows (x86_64), after extracting zepa-2.16.0-windows-x86_64.zip
cd C:\Zepa
install_windows.bat
zepa.exe --version
```

Platform-specific install and verification details are in the [language guide](docs/LEARN_ZEPA_EN.md).

## Quick start

Create a project, run it, then check, format, and test it:

```bash
zepa new my_app
cd my_app
zepa run main.zp
zepa check main.zp
zepa fmt main.zp
zepa test
```

A first program:

```zepa
fn greet(name) {
    return "Hello, " + name + "!"
}

print(greet("Zepa"))
```

Projects are simple and user-managed — there is no hidden registry. A typical project contains `main.zp`, `zepa.toml`, and folders such as `models/`, `functions/`, `ui/`, `routes/`, `middleware/`, `migrations/`, `admin/`, `public/`, and `tests/` as the app needs them.

## Language at a glance

- **Readable syntax** — functions, classes, modules, and control flow (`if` / `elif` / `else`, loops, `try` / `except`) that read close to plain English.
- **Static checking** — type inference and clear, actionable diagnostics from `zepa check`.
- **Web-native** — routes, middleware, and UI support for building web apps in `.zp` files. `http_serve` / `http_serve_options` (handler-form HTTP serving from the CLI, network capability, dev server — sequential, no TLS) ship in v2.16.0.
- **Data builtins** — capability-gated, workspace-confined SQLite builtins (`db_open` / `db_exec` / `db_query` / `db_close`) and `constant_time_equals` for safe comparisons.
- **AI-friendly tooling** — deterministic formatting (`zepa fmt`), tests (`zepa test`), and machine-readable output for AI coding tools.

## CLI essentials

| Task | Command |
| --- | --- |
| Create a project | `zepa new <name>` |
| Run a program | `zepa run main.zp` |
| Check types and diagnostics | `zepa check main.zp` |
| Format source | `zepa fmt main.zp` |
| Run tests | `zepa test` |
| Search packages | `zepa search <query>` |
| List / inspect packages | `zepa list` · `zepa info <package>` |
| Add / remove a package | `zepa add <package>` · `zepa remove <package>` |
| Clean package cache | `zepa clean` |
| Preview publishing | `zepa publish --dry-run` |
| Show version | `zepa --version` |

## Packages and registry
The package registry is live. The index is at https://zepalang-dev.github.io/zepa-packages/index.json and the registry repository is [ZepaLang-Dev/zepa-packages](https://github.com/ZepaLang-Dev/zepa-packages).
- **79 official packages** are registered in the live index (validate registry CI green), including `test`, `json`, `log`, `sqlite`, `jwt`, `env`, `datetime`, `csv`, `http`, `markdown`, and `web` **0.3.0** (needs Zepa >= 2.15; the Zepa Web framework package) and `auth` **0.2.0** (Argon2id password hashing). Listing does not mean every package is feature-complete.

- Packages ship as checksum-verified `.zpkg` artifacts; `zepa add json` works today.
- Four bundled templates are available: `hello`, `cli`, `api`, and `library`.
- **Honest status:** index checksum verification works, but maintainer signing (`_index.json.asc`) is still pending, so signature verification is not claimed yet.

Package guide: [docs/PACKAGE_EN.md](docs/PACKAGE_EN.md) · [docs/PACKAGE_MM.md](docs/PACKAGE_MM.md).

## SDKs and editor

The published SDKs (v0.3.0) wrap the `zepa` CLI — install the CLI first; the SDKs do not bundle the binary.
| Ecosystem | Install |
| --- | --- |
 JavaScript / TypeScript | `npm install @zepalang/sdk` |
| Python | `pip install zepa-sdk` |
| Rust | `cargo add zepa-sdk` |
| Go | `go get github.com/ZepaLang-Dev/zepa-sdk-go` |
| VS Code | [Zepalang extension](https://marketplace.visualstudio.com/items?itemName=Arkaryan.zaplang-support) — Marketplace v0.3.1 live (extension ID unchanged from the Zap era) |
| Browser | [Zepa Studio](https://zepalang-dev.github.io/zepa-studio/) — 88 mirror entries, WASM pinned to v2.14.0 |

SDK source and releases: [ZepaLang-Dev/zepa-sdk](https://github.com/ZepaLang-Dev/zepa-sdk).

AI agent tooling: [ZepaLang-Dev/zepa-skills](https://github.com/ZepaLang-Dev/zepa-skills) — Agent Skills + MCP server for Claude Code, Codex, and Cursor (v0.3.1).

## Documentation

English and Burmese documentation are kept in sync in pairs. Start from the navigation hubs: [docs/DOCUMENTATION_NAVIGATION_EN.md](docs/DOCUMENTATION_NAVIGATION_EN.md) · [docs/DOCUMENTATION_NAVIGATION_MM.md](docs/DOCUMENTATION_NAVIGATION_MM.md).

| Topic | English | မြန်မာ |
| --- | --- | --- |
| Learn Zepa | [docs/LEARN_ZEPA_EN.md](docs/LEARN_ZEPA_EN.md) | [docs/LEARN_ZEPA_MM.md](docs/LEARN_ZEPA_MM.md) |
| Simple examples | [docs/SIMPLE_EXAMPLES_EN.md](docs/SIMPLE_EXAMPLES_EN.md) | [docs/SIMPLE_EXAMPLES_MM.md](docs/SIMPLE_EXAMPLES_MM.md) |
| Glossary | [docs/glossary.md](docs/glossary.md) | [docs/glossary_mm.md](docs/glossary_mm.md) |
| Usage | [docs/USAGE_EN.md](docs/USAGE_EN.md) | [docs/USAGE_MM.md](docs/USAGE_MM.md) |
| Syntax guide | [docs/SYNTAX_GUIDE_EN.md](docs/SYNTAX_GUIDE_EN.md) | [docs/SYNTAX_GUIDE_MM.md](docs/SYNTAX_GUIDE_MM.md) |
| Language specification | [docs/LANGUAGE_SPEC_EN.md](docs/LANGUAGE_SPEC_EN.md) | [docs/LANGUAGE_SPEC_MM.md](docs/LANGUAGE_SPEC_MM.md) |
| Standard library | [docs/STDLIB_INDEX_EN.md](docs/STDLIB_INDEX_EN.md) | [docs/STDLIB_INDEX_MM.md](docs/STDLIB_INDEX_MM.md) |
| Packages | [docs/PACKAGE_EN.md](docs/PACKAGE_EN.md) | [docs/PACKAGE_MM.md](docs/PACKAGE_MM.md) |
| Framework / web | [docs/FRAMEWORK_EN.md](docs/FRAMEWORK_EN.md) · [docs/ZEPA_WEB_NATIVE_EN.md](docs/ZEPA_WEB_NATIVE_EN.md) | [docs/FRAMEWORK_MM.md](docs/FRAMEWORK_MM.md) · [docs/ZEPA_WEB_NATIVE_MM.md](docs/ZEPA_WEB_NATIVE_MM.md) |
| Deployment | [docs/DEPLOYMENT_EN.md](docs/DEPLOYMENT_EN.md) | [docs/DEPLOYMENT_MM.md](docs/DEPLOYMENT_MM.md) |
| Current status | [docs/CURRENT_STATUS_EN.md](docs/CURRENT_STATUS_EN.md) | [docs/CURRENT_STATUS_MM.md](docs/CURRENT_STATUS_MM.md) |
| FAQ | [docs/FAQ_EN.md](docs/FAQ_EN.md) | [docs/FAQ_MM.md](docs/FAQ_MM.md) |

More: [repository structure](docs/REPO_STRUCTURE.md), [B4 certification](docs/BOOTSTRAP_B4_CERTIFICATION_EN.md), [roadmap](docs/ROADMAP.md), and the hosted docs at <https://zepalang-dev.github.io/Zepa-Docs/>.

## Contributing

Contributions are welcome. Read [CONTRIBUTING.md](CONTRIBUTING.md) first, then pick a [good first issue](https://github.com/hidecard/zepa/issues?q=is%3Aissue+is%3Aopen+label%3A%22good+first+issue%22) or join the [contributors roadmap discussion](https://github.com/hidecard/zepa/discussions/28). Please keep English and Burmese documentation in sync when you change either one.

## Contributors

Thanks to everyone who builds Zepa:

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

Full list: [CONTRIBUTORS.md](CONTRIBUTORS.md) · [docs/CONTRIBUTORS.md](docs/CONTRIBUTORS.md).

## Community and support

- Questions and ideas: [GitHub Discussions](https://github.com/hidecard/zepa/discussions)
- Bugs and feature requests: [GitHub Issues](https://github.com/hidecard/zepa/issues)
- Announcements: [Discussions](https://github.com/hidecard/zepa/discussions/categories/announcements)
- Roadmap board (Now / Next / Later / Done): [Zepa Roadmap](https://github.com/users/hidecard/projects/6)
- Try Zepa in the browser: [Zepa Studio](https://zepalang-dev.github.io/zepa-studio/)

## License

Zepa is released under the [MIT License](LICENSE).
