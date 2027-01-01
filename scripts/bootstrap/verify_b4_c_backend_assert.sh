#!/usr/bin/env bash
# Mega-12 M5 slice: guest assert(cond[, message]) in BOTH C backends.
#
# Seed VM (bootstrap/b3/vm.zp) and the Rust evaluator accept assert
# with 1-2 args; until this slice both C emitters (Python reference
# host/zepa-bootstrap/c_backend.py and Zepa-owned
# bootstrap/b4/c_backend.zp) rejected it unknown_function, so a
# seed-built binary could not run the guest *_test.zp corpus the
# seed `test` command accepts. This gate emits canonical bytecode
# through each emitter, compiles with the system C compiler, runs
# it, and pins pass/fail/arity behaviour to the seed VM messages.
# self_hosted stays false; this closes one M5 prerequisite only
# (see scripts/bootstrap/seed_self_build_gate.sh for the rest).
set -euo pipefail
ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$ROOT_DIR"
PYTHON_BIN="${PYTHON_BIN:-python3}"
command -v "$PYTHON_BIN" >/dev/null 2>&1 || PYTHON_BIN=python
"$PYTHON_BIN" - <<'PYEOF'
import json, os, re, subprocess, sys, tempfile
from pathlib import Path
ROOT = Path.cwd()
sys.path.insert(0, str(ROOT / "host" / "zepa-bootstrap"))
import c_backend

def prog(*instrs):
    return list(instrs) + [{"op": "halt"}]
def const(v): return {"op": "const", "value": v}
def call(name, argc): return {"op": "call", "name": name, "argc": argc}
PRINT_OK = [const("ok"), {"op": "print"}]
# (name, bytecode, expected_exit, expected_stdout, expected_stderr_substr)
# assert(0) prints "got 0" in both backends: owned values are
# tagged words (none/false/0 distinct), like the Python backend
# and the seed VM.
CASES = [
    ("pass_true", prog(const(True), call("assert", 1), {"op": "pop"}, *PRINT_OK), 0, "ok\n", ""),
    ("pass_msg", prog(const(True), const("unused"), call("assert", 2), {"op": "pop"}, *PRINT_OK), 0, "ok\n", ""),
    ("pass_text", prog(const("hi"), call("assert", 1), {"op": "pop"}, *PRINT_OK), 0, "ok\n", ""),
    ("pass_list", prog(const(1), {"op": "make_list", "count": 1}, call("assert", 1), {"op": "pop"}, *PRINT_OK), 0, "ok\n", ""),
    ("fail_msg", prog(const(False), const("nope"), call("assert", 2), {"op": "pop"}, *PRINT_OK), 1, "", "nope: expected true, got false"),
    ("fail_default", prog(const(False), call("assert", 1), {"op": "pop"}, *PRINT_OK), 1, "", "assertion failed: expected true, got false"),
    ("fail_empty_text", prog(const(""), const("empty"), call("assert", 2), {"op": "pop"}, *PRINT_OK), 1, "", "empty: expected true, got "),
    ("fail_false_text", prog(const("false"), const("ft"), call("assert", 2), {"op": "pop"}, *PRINT_OK), 1, "", "ft: expected true, got false"),
    ("fail_empty_list", prog({"op": "make_list", "count": 0}, const("el"), call("assert", 2), {"op": "pop"}, *PRINT_OK), 1, "", "el: expected true, got []"),
    ("fail_msg_type", prog(const(False), const(42), call("assert", 2), {"op": "pop"}, *PRINT_OK), 1, "", "assert expects message as text"),
    ("pass_msg_type_unchecked", prog(const(True), const(42), call("assert", 2), {"op": "pop"}, *PRINT_OK), 0, "ok\n", ""),
]
ZERO = ("fail_zero", prog(const(0), const("zero"), call("assert", 2), {"op": "pop"}, *PRINT_OK), 1, "", None)
ARITY = [
    ("arity0", prog(call("assert", 0), {"op": "pop"}, *PRINT_OK)),
    ("arity3", prog(const(True), const("a"), const("b"), call("assert", 3), {"op": "pop"}, *PRINT_OK)),
]

def run_exe(exe):
    r = subprocess.run([str(exe)], cwd=str(ROOT), capture_output=True, text=True)
    return r.returncode, r.stdout.replace("\r\n", "\n"), r.stderr.replace("\r\n", "\n")

def check(label, exe, case, stderr_substr):
    name, _, want_code, want_out, _ = case
    code, out, err = run_exe(exe)
    assert code == want_code, f"{label}/{name}: exit {code} != {want_code} err={err!r}"
    assert out == want_out, f"{label}/{name}: stdout {out!r} != {want_out!r}"
    if stderr_substr:
        assert stderr_substr in err, f"{label}/{name}: stderr {err!r} lacks {stderr_substr!r}"
    print(f"PASS {label}/{name}")

# Manifest parity: owned list == Python _BUILTIN_SPECS keys.
zp_src = (ROOT / "bootstrap/b4/c_backend.zp").read_text(encoding="utf-8")
manifest = re.search(r"c_backend_builtin_manifest\(\):\s+return \[(.*?)\]", zp_src, re.S).group(1)
owned = set(re.findall(r'"([a-z0-9_]+)"', manifest))
assert owned == set(c_backend._BUILTIN_SPECS), (
    f"manifest drift owned-only={sorted(owned - set(c_backend._BUILTIN_SPECS))} "
    f"python-only={sorted(set(c_backend._BUILTIN_SPECS) - owned)}")
assert "assert" in owned
print(f"PASS manifest parity ({len(owned)} builtins, assert included)")

cc = c_backend.find_c_compiler()
assert cc, "no system C compiler"
with tempfile.TemporaryDirectory(prefix="zepa-assert-gate-") as td:
    td = Path(td)
    # Python reference emitter.
    for case in CASES + [ZERO]:
        c_path, exe = td / f"py-{case[0]}.c", td / f"py-{case[0]}.exe"
        c_backend.emit_c(case[1], str(c_path))
        c_backend.compile_c(str(c_path), str(exe))
        check("python", exe, case,
              "zero: expected true, got 0" if case[0] == "fail_zero" else case[4])
    for name, bytecode in ARITY:
        c_path, exe = td / f"py-{name}.c", td / f"py-{name}.exe"
        c_backend.emit_c(bytecode, str(c_path))
        c_backend.compile_c(str(c_path), str(exe))
        code, out, err = run_exe(exe)
        want = f"assert expects one or two arguments, got {name[-1]}"
        assert code == 1 and want in err, f"python/{name}: exit={code} err={err!r}"
        print(f"PASS python/{name}")
    # Zepa-owned emitter, driven by the reference host like
    # verify_b4_zepa_c_backend_emitted_c.py (debug fallback added so
    # a local cargo build suffices; CI provides bin/zepa).
    seed = next((c for c in (os.environ.get("ZEPA_BOOTSTRAP_BIN"),
                              os.environ.get("ZEPA_BIN"),
                              str(ROOT / "bin/zepa"), str(ROOT / "bin/zepa.exe"),
                              str(ROOT / "native/target/release/zepa"),
                              str(ROOT / "native/target/debug/zepa"))
                 if c and Path(c).is_file()), None)
    assert seed, "no zepa binary to drive owned emitter (set ZEPA_BIN)"
    def owned_emit(bytecode):
        artifact = ROOT / f".zepa-assert-artifact-{os.getpid()}.json"
        artifact.write_text(json.dumps(
            {"kind": "zepa.bytecode", "schema_version": 1,
             "instructions": bytecode}), encoding="utf-8")
        runner = ROOT / f".zepa-assert-emit-{os.getpid()}.zp"
        runner.write_text(
            'import "bootstrap/b4/c_backend.zp"\n'
            f'let artifact = from_json(read_text("{artifact.name}"))\n'
            'let generated = c_backend_emit(artifact["instructions"])\n'
            'say "STATUS:" + generated["status"]\n'
            'if generated["error"] != none:\n'
            '    say "ERROR:" + generated["error"]\n'
            'for line in generated["lines"]:\n'
            '    say line\n', encoding="utf-8")
        try:
            r = subprocess.run([seed, str(runner)], cwd=str(ROOT),
                               capture_output=True, text=True)
        finally:
            runner.unlink(missing_ok=True)
            artifact.unlink(missing_ok=True)
        assert r.returncode == 0, f"owned emit failed: {r.stderr or r.stdout}"
        lines = r.stdout.replace("\r\n", "\n").splitlines()
        assert lines and lines[0].startswith("STATUS:"), lines[:2]
        return lines[0][7:], lines[1:]
    for case in CASES + [ZERO]:
        status, lines = owned_emit(case[1])
        assert status != "rejected", f"owned/{case[0]} rejected: {lines[:2]}"
        c_path, exe = td / f"owned-{case[0]}.c", td / f"owned-{case[0]}.exe"
        c_path.write_text("\n".join(lines) + "\n", encoding="utf-8")
        c_backend.compile_c(str(c_path), str(exe))
        check("owned", exe, case,
              "zero: expected true, got 0" if case[0] == "fail_zero" else case[4])
    for name, bytecode in ARITY:
        status, lines = owned_emit(bytecode)
        assert status == "rejected" and any(
            "arity_mismatch_builtin:assert" in l for l in lines), \
            f"owned/{name}: status={status} lines={lines[:2]}"
        print(f"PASS owned/{name} (emit-time rejection)")
print("PASS: assert in both C backends (mega-12 M5 slice); self_hosted=false")
PYEOF
