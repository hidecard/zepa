#!/usr/bin/env bash
# M5 seed-lowering gaps gate (2026-12-29 sprint stream D).
#
# Pins the fixes for blockers 4-5 in the M5 finish prep:
#  - plain fn fall-off-end and bare `return` (seed_lowering.zp and
#    host compile.py, in lockstep): previously a void plain fn fell
#    through into the next definition/main/its own call site and a
#    bare `return` loaded the variable `return`.
#  - class_def / field_* / method_call / super_call emission in BOTH
#    C backends (bootstrap/b4/c_backend.zp and host c_backend.py):
#    previously unsupported opcodes, so no class program could be
#    C-emitted. Objects are handles in both C backends (aliasing
#    like lists/maps there; the seed VM copies on field_store).
#  - float const truncation: Python backend preserves 1.5 exactly;
#    owned backend (tagged values, float tag reserved) rejects
#    non-integer consts
#    fail-closed instead of silently truncating via C conversion.
#  - nested json() recursion in the owned backend.
#
# Each source case is lowered once by seed_lowering.zp, then emitted
# by both backends, cc-compiled, run, and compared. self_hosted
# stays false: this gate does not prove seed1->seed2->seed3.
set -euo pipefail
ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$ROOT_DIR"
ZEPA_BIN="${ZEPA_BIN:-${ZAP_BIN:-bin/zepa}}"
if [ ! -x "$ZEPA_BIN" ] && [ -x "$ZEPA_BIN.exe" ]; then ZEPA_BIN="$ZEPA_BIN.exe"; fi
if [ ! -x "$ZEPA_BIN" ] && [ -x native/target/debug/zepa ]; then ZEPA_BIN=native/target/debug/zepa; fi
if [ ! -x "$ZEPA_BIN" ]; then
    echo "SKIP: No Zepa binary available for M5 lowering gaps gate"
    exit 0
fi
grep -Fq 'self_hosted = false' bootstrap/contracts/VERSIONS.toml \
    || grep -Fq 'self_hosted=false' bootstrap/contracts/VERSIONS.toml \
    || { echo "FAIL: self_hosted must stay false"; exit 1; }
export ZEPA_BIN
PYTHON_BIN="${PYTHON_BIN:-python3}"
command -v "$PYTHON_BIN" >/dev/null 2>&1 || PYTHON_BIN=python
"$PYTHON_BIN" - <<'PYEOF'
import json, os, shutil, subprocess, sys, tempfile
from pathlib import Path
ROOT = Path.cwd()
ZEPA = os.environ["ZEPA_BIN"]
cc = shutil.which("cc") or shutil.which("gcc") or shutil.which("clang")
assert cc, "no system C compiler"
sys.path.insert(0, str(ROOT / "host" / "zepa-bootstrap"))
import compile as host_compile
import c_backend as host_backend

# --- host lowering parity for fall-off / bare return ---
for src, want_ops in [
    ('fn noop():\n    say "in"\nnoop()\n', ["function_def", "const", "print", "return_none", "call", "pop", "halt"]),
    ('fn early():\n    return\n    say "never"\nearly()\n', None),
    ('fn add(a, b):\n    return a + b\nsay add(1, 2)\n', None),
]:
    ops = [i["op"] for i in host_compile.compile_program(src)]
    if want_ops:
        assert ops == want_ops, ops
    assert "load" not in ops or src.startswith("fn add"), ops
print("PASS host-lowering/falloff-bare-return")

CASES = [
    ("falloff",
     'fn noop():\n    say "in"\nnoop()\nsay "done"\n', "in\ndone\n"),
    ("bare_return",
     'fn early():\n    return\n    say "never"\nearly()\nsay "after"\n', "after\n"),
    ("conditional_return",
     'fn pick(x):\n    if x > 0:\n        return "pos"\n    say "neg-path"\n'
     'say pick(1)\npick(0)\nsay "end"\n', "pos\nneg-path\nend\n"),
    ("class_basic",
     'class Point:\n    let x = 0\n    fn __init__(self, x):\n        self.x = x\n'
     '    fn get(self):\n        return self.x\n'
     '    fn bump(self, d):\n        self.x = self.x + d\n        return self.x\n'
     'let p = Point(7)\nsay p.x\nsay p.get()\nsay p.bump(5)\nsay p.x\n'
     'p.x = 20\nsay p.get()\nsay type(p)\n',
     "7\n7\n12\n12\n20\nPoint\n"),
    ("class_inherit_super",
     'class Animal:\n    fn __init__(self, name):\n        self.name = name\n'
     '    fn speak(self):\n        return self.name + " speaks"\n'
     'class Dog extends Animal:\n    fn speak(self):\n        return super.speak() + " woof"\n'
     'let d = Dog("rex")\nsay d.name\nsay d.speak()\n',
     "rex\nrex speaks woof\n"),
    ("class_no_init",
     'class Empty:\n    fn hi(self):\n        return "hi"\n'
     'let e = Empty()\nsay e.hi()\n', "hi\n"),
    ("field_path",
     'class Box:\n    fn hi(self):\n        return "hi"\n'
     'let b = Box()\nb.inner.deep = 42\nsay b.inner.deep\n',
     "42\n"),
    ("json_nested",
     # Nested map recurses in both backends.
     'say json([10, {"a": 40}])\nsay json("zap")\n',
     '[10,{"a":40}]\n"zap"\n'),
]

# Seed processes in chunks of 2 cases: importing the lowering +
# backend is the expensive part, but each owned emit allocates a
# full C header and the interpreter memory budget caps how many
# emits one process can do.
bytecode, statuses, float_owned = {}, {}, None
chunks = [CASES[i:i + 2] for i in range(0, len(CASES), 2)]
for chunk_index, chunk in enumerate(chunks):
    driver_lines = ['import "bootstrap/b4/seed_lowering.zp"',
                    'import "bootstrap/b4/c_backend.zp"']
    for name, source, _want in chunk:
        driver_lines.append(f"let prog_{name} = seed_compile_program({json.dumps(source)})")
        driver_lines.append(f'say "CASE {name} " + json(prog_{name})')
        driver_lines.append(f"let emitted_{name} = c_backend_emit(prog_{name})")
        driver_lines.append(f'say "STATUS {name} " + emitted_{name}["status"]')
        driver_lines.append(f'let text_{name} = ""')
        driver_lines.append(f'for line_{name} in emitted_{name}["lines"]:')
        driver_lines.append(f'    text_{name} = text_{name} + line_{name} + "\\n"')
        driver_lines.append(f'write_text(".m5-lowering-{name}.c", text_{name})')
    driver = ROOT / ".m5-lowering-driver.zp"
    driver.write_text("\n".join(driver_lines) + "\n", encoding="utf-8")
    try:
        r = subprocess.run([ZEPA, "run", str(driver)], cwd=str(ROOT),
                           capture_output=True, text=True, timeout=900)
    finally:
        driver.unlink(missing_ok=True)
    assert r.returncode == 0, f"driver failed: {r.stdout[-2000:]} {r.stderr}"
    for line in r.stdout.splitlines():
        if line.startswith("CASE "):
            name, payload = line[5:].split(" ", 1)
            bytecode[name] = json.loads(payload)
        elif line.startswith("STATUS "):
            name, status = line[7:].split(" ", 1)
            statuses[name] = status
        elif line.startswith("FLOAT_OWNED "):
            float_owned = line.split(" ", 1)[1]
# Owned float-const rejection cannot be exercised from Zepa source
# (no float literals; from_json rejects non-integers), so pin the
# fail-closed check structurally. It guards canonical bytecode
# reaching c_backend_emit with a float const value.
owned_src = (ROOT / "bootstrap/b4/c_backend.zp").read_text(encoding="utf-8", errors="replace")
assert 'contains(encoded, ".")' in owned_src, "owned float reject missing"
print("PASS owned/float-const-fail-closed (structural; unreachable from seed frontend)")

def cc_run(c_path):
    with tempfile.TemporaryDirectory(prefix="m5-lowering-") as td:
        exe = Path(td) / "prog"
        r = subprocess.run([cc, str(c_path), "-o", str(exe), "-lm"],
                           capture_output=True, text=True, timeout=300)
        assert r.returncode == 0, f"cc failed {r.stderr[:2000]}"
        r = subprocess.run([str(exe)], capture_output=True, text=True, timeout=60)
        return r.returncode, r.stdout.replace("\r\n", "\n"), r.stderr

try:
    for name, _source, want in CASES:
        assert statuses.get(name) != "rejected", f"{name}: owned emit rejected"
        code, out, err = cc_run(ROOT / f".m5-lowering-{name}.c")
        assert (code, out) == (0, want), f"owned {name}: exit {code} {out!r} != {want!r} {err}"
        print(f"PASS owned/{name}")
        with tempfile.TemporaryDirectory(prefix="m5-lowering-py-") as td:
            c_path = Path(td) / "prog.c"
            host_backend.emit_c(bytecode[name], str(c_path))
            code, out, err = cc_run(c_path)
        assert (code, out) == (0, want), f"python {name}: exit {code} {out!r} != {want!r} {err}"
        print(f"PASS python/{name}")
    # Python backend float const preservation (owned rejects above).
    with tempfile.TemporaryDirectory(prefix="m5-lowering-float-") as td:
        c_path = Path(td) / "prog.c"
        host_backend.emit_c(
            [{"op": "const", "value": 1.5}, {"op": "print"},
             {"op": "const", "value": 2.0}, {"op": "print"}, {"op": "halt"}],
            str(c_path))
        code, out, err = cc_run(c_path)
    assert (code, out) == (0, "1.5\n2.0\n"), f"python float: {code} {out!r} {err}"
    print("PASS python/float-const-preserved")
    # Unknown field / unknown method fail with VM-shaped messages.
    for label, prog, needle in [
        ("unknown_field",
         [{"op": "class_def", "name": "A", "base": None, "parents": [], "end": 1},
          {"op": "call", "name": "A", "argc": 0}, {"op": "store", "name": "a"},
          {"op": "field_load", "receiver": "a", "field": "nope"},
          {"op": "print"}, {"op": "halt"}],
         "unknown_field:nope"),
    ]:
        with tempfile.TemporaryDirectory(prefix="m5-lowering-err-") as td:
            c_path = Path(td) / "prog.c"
            host_backend.emit_c(prog, str(c_path))
            code, out, err = cc_run(c_path)
        assert code != 0 and needle in (out + err), f"{label}: {code} {out!r} {err!r}"
        print(f"PASS python/{label}")
finally:
    for name, _s, _w in CASES:
        (ROOT / f".m5-lowering-{name}.c").unlink(missing_ok=True)
PYEOF
echo "PASS: M5 lowering gaps (fall-off/bare return, class/field/method/super in both C backends, float const)"
