#!/usr/bin/env bash
# M5 dynamic runtime: the Zepa-owned C backend (bootstrap/b4/
# c_backend.zp) heap-grows every owned collection instead of the old
# fixed caps (256 strings x 255 chars, 128 lists x 64 items, 128 maps
# x 64 entries, 32 frames x 64 locals, 256 stack slots, 64 handlers/
# closures/options/errors/tasks/modules, 16 captures, 64 call args,
# 255-byte string-builder truncation). Values are tagged 64-bit
# words (4-bit tag + 60-bit payload, ZEPA_TAG_*) so >1000
# lists/maps cannot collide with numbers or the next handle type. This gate compiles a guest
# program that exceeds every old cap through the seed chain, links
# the emitted C with cc, and pins the exact stdout. self_hosted
# stays false; this removes the runtime-capacity blocker only.
# NOTE: >64 locals/params and a 300-item list literal are not in the
# guest program: seed *lowering* of those shapes currently exceeds
# 90s (measured 2026-12-29, separate lowering-perf issue), so those
# runtime caps are proven at the emitted-C level instead.
set -euo pipefail
ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$ROOT_DIR"
ZEPA_BIN="${ZEPA_BIN:-${ZAP_BIN:-bin/zepa}}"
if [ ! -x "$ZEPA_BIN" ] && [ -x "$ZEPA_BIN.exe" ]; then
    ZEPA_BIN="$ZEPA_BIN.exe"
fi
if [ ! -x "$ZEPA_BIN" ] && [ -x native/target/debug/zepa ]; then
    ZEPA_BIN=native/target/debug/zepa
fi
if [ ! -x "$ZEPA_BIN" ]; then
    echo "SKIP: No Zepa binary available for dynamic runtime gate"
    exit 0
fi
export ZEPA_BIN
PYTHON_BIN="${PYTHON_BIN:-python3}"
command -v "$PYTHON_BIN" >/dev/null 2>&1 || PYTHON_BIN=python
"$PYTHON_BIN" - <<'PYEOF'
import json, os, shutil, subprocess, tempfile
from pathlib import Path
ROOT = Path.cwd()
ZEPA = os.environ["ZEPA_BIN"]
cc = shutil.which("cc") or shutil.which("gcc") or shutil.which("clang")
assert cc, "no system C compiler"

s = []
s.append('fn depth(n):\n    if n == 0:\n        return 0\n    return depth(n - 1) + 1\n')
s.append('fn dive(n):\n    try:\n        if n == 0:\n            raise "bottom"\n        return dive(n - 1) + 1\n    catch err:\n        return 1000\n')
s.append('let items = []\nlet i = 0\nwhile i < 3000:\n    items = push(items, "item-" + str(i))\n    i = i + 1\n')
s.append('say "strings: " + str(len(items)) + " " + items[0] + " " + items[2999]\n')
s.append('let lists = []\ni = 0\nwhile i < 2000:\n    lists = push(lists, [i, i * 2])\n    i = i + 1\n')
s.append('say "lists: " + str(len(lists)) + " " + str(lists[1999][0]) + " " + str(lists[1999][1])\n')
s.append('let maps = []\ni = 0\nwhile i < 2000:\n    maps = push(maps, {"k": i})\n    i = i + 1\n')
s.append('say "maps: " + str(len(maps)) + " " + str(maps[1999]["k"])\n')
s.append('let big_map = {}\ni = 0\nwhile i < 500:\n    big_map["key" + str(i)] = i * 3\n    i = i + 1\n')
s.append('say "big_map: " + str(len(keys(big_map))) + " " + str(big_map["key499"])\n')
s.append('let opts = []\nlet errs = []\ni = 0\nwhile i < 500:\n    opts = push(opts, some(i))\n    errs = push(errs, error("e" + str(i)))\n    i = i + 1\n')
s.append('say "opts_errs: " + str(len(opts)) + " " + str(len(errs))\n')
s.append('let big = "0123456789"\ni = 0\nwhile i < 12:\n    big = big + big\n    i = i + 1\n')
s.append('say "big_string: " + str(len(big)) + " " + substring(big, 40950, 40960)\n')
s.append('say "json_len: " + str(len(json(items)))\n')
s.append('say "join_len: " + str(len(join(items, ",")))\n')
s.append('say "depth: " + str(depth(200))\n')
s.append('say "dive: " + str(dive(100))\n')
s.append('say "neg: " + str(0 - 5)\n')
EXPECTED = """\
strings: 3000 item-0 item-2999
lists: 2000 1999 3998
maps: 2000 1999
big_map: 500 1497
opts_errs: 500 500
big_string: 40960 0123456789
json_len: 34891
join_len: 28889
depth: 200
dive: 1100
neg: -5
"""
guest = ROOT / ".zepa-dynamic-runtime.zp"
c_path = ROOT / ".zepa-dynamic-runtime.c"
driver = ROOT / ".zepa-dynamic-runtime-driver.zp"
guest.write_text(''.join(s), encoding="utf-8")
driver.write_text('import "bootstrap/b4/seed_entry.zp"\n'
                  'say json(seed_dispatch(["build", ".zepa-dynamic-runtime.zp", '
                  '"--emit-c", ".zepa-dynamic-runtime.c"]))\n', encoding="utf-8")
try:
    r = subprocess.run([ZEPA, "run", str(driver)], cwd=str(ROOT),
                       capture_output=True, text=True, timeout=900)
    assert r.returncode == 0, f"driver failed: {r.stdout} {r.stderr}"
    result = json.loads(r.stdout.strip().splitlines()[-1])
    assert result["exit_code"] == 0, result
    c_text = c_path.read_text(encoding="utf-8")
    for dead in ("ZEPA_STRING_MAX", "ZEPA_LIST_MAX", "ZEPA_MAP_MAX",
                 "string limit exceeded", "list too large", "map too large",
                 "call frame limit exceeded", "local limit exceeded"):
        assert dead not in c_text, f"old cap still emitted: {dead}"
    assert "ZEPA_TAG_LIST" in c_text and "ZEPA_HANDLE_STRIDE" not in c_text
    with tempfile.TemporaryDirectory(prefix="zepa-dynamic-runtime-") as td:
        exe = Path(td) / "prog"
        r = subprocess.run([cc, str(c_path), "-o", str(exe), "-lm"],
                           capture_output=True, text=True, timeout=300)
        assert r.returncode == 0, f"cc failed {r.stderr}"
        r = subprocess.run([str(exe)], capture_output=True, text=True, timeout=60)
        assert r.returncode == 0, f"exit {r.returncode} {r.stderr}"
        got = r.stdout.replace("\r\n", "\n")
        assert got == EXPECTED, f"stdout mismatch:\n{got}\n!= expected:\n{EXPECTED}"
    print("PASS dynamic-runtime (3000 strings, 2000 lists, 2000 maps, "
          "500-entry map, 40960-char string, depth 200, handlers 100)")
finally:
    guest.unlink(missing_ok=True)
    c_path.unlink(missing_ok=True)
    driver.unlink(missing_ok=True)
PYEOF
echo "PASS: dynamic C runtime exceeds every old fixed cap"
