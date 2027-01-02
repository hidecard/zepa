# Support

- **Questions, ideas, show-and-tell:** [Discussions](https://github.com/hidecard/zepa/discussions)
  (welcome, roadmap, and show-and-tell threads are pinned there).
- **Bugs:** open an issue with the bug report template — include
  `zepa --version`, platform/architecture, install method, a minimal
  `.zp` reproduction, and expected vs actual behavior.
- **Feature / language proposals:** feature request template; language
  syntax/semantics changes start from `RFC_TEMPLATE.md` (see
  [CONTRIBUTING.md](CONTRIBUTING.md)).
- **Security:** follow [SECURITY.md](SECURITY.md) — never a public issue.
- **Docs:** [Zepa Docs](https://zepalang-dev.github.io/Zepa-Docs/) and
  the [documentation hub](docs/DOCUMENTATION_NAVIGATION_EN.md).
- **VS Code:** [ZepaLang for VS Code](https://marketplace.visualstudio.com/items?itemName=ArkarYan.zaplang-support)
  (v0.3.1; extension ID unchanged from the Zap era).

Please note the current boundary: the shipped CLI is the Rust
reference (`self_hosted=false`). B4 certification covers the
acceptance contract only — earned under the former Zap name and
re-earned under the Zepa name in full-evidence CI #1231 (20/20,
2026-12-25) and #1303 (20/20, pre-mega-9 master); it is not a claim
that Zepa already builds itself. Latest release: v2.16.0 released (2027-01-02, tag `f38ffa2`; Linux+Windows archives only, macOS archive/signatures/manifest pending); B4 partial (Linux+Windows, CI #1466 green 22/22), macOS pending — not full 3-platform B4 / not full green; last full 3-platform evidence CI #1303 on `6a471fa`. Package
registry: 79 official packages live, index signing still pending (checksum-only)
(checksum-verified only, signature not yet claimed).
