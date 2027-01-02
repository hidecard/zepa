# Zepa v2.16.0 Release Notes

Released: 2027-01-02

## Summary

- B4 bootstrap gate: macOS B4 partial (aarch64 self-host smoke, byte-identical 2x fixed point, 19/19 corpus PASS in CI), recorded in `docs/BOOTSTRAP_B4_GATE.md`. Full B4 remains gated on Windows seed-built native verification.
- `http_serve` seed smoke in CI.

## Assets

Seed-built release assets for Linux, Windows and macOS are produced by the tag release workflow (`zepa-linux-x86_64.tar.gz`, `zepa-windows-x86_64.zip`, `zepa-macos-arm64.tar.gz`, plus per-asset `.sha256` files and `seed-manifest.txt`). Verify downloads against the published SHA256 checksums.
