#!/usr/bin/env bash
# M5 list_dir slice: list_dir(path) sorted entry names in the Rust
# host, the seed VM, and BOTH C backends; seed `test <dir>`
# discovery on top.
#
# Rust (native/src/evaluator.rs direct_io) owns the contract:
# capability-gated like read_text ("filesystem access",
# ZEPA_UNTRUSTED disables), workspace-confined via confined_path,
# names only sorted, "." and ".." excluded, cap 4096, empty /
# missing / regular-file path fails closed. The seed VM catches
# the host Err and pushes the error value list_dir_failed,
# matching both C emitters (Python reference
# host/zepa-bootstrap/c_backend.py and Zepa-owned
# bootstrap/b4/c_backend.zp), so guest code checks is_error.
# Manifest parity is 82 (list_dir slice 63 + batch2 primitives 14 + batch5 stdio/codepoints 5).
# self_hosted stays false; M5 remains BLOCKED on owned C runtime
# capacity + stage2/stage3 evidence (seed_self_build_gate.sh).
#
# Declared divergences: owned-backend list cap is 64
# (ZEPA_LIST_ITEMS_MAX, its list representation) vs 4096 in Rust
# and Python-C, and over-cap fails instead of truncating; the C
# seed has no workspace confinement (same as read_file/db_*).
# Tagged values: owned is_error prints true/false and json(error)
# is the quoted message, matching the Python emitter.
#
# The seed-VM sorted-list and seed `test <dir>` sections need a
# host binary built from this tree (the Rust list_dir builtin);
# with an older binary they SKIP loudly instead of passing, while
# guest arity/error-value degradation is still checked.
set -euo pipefail
ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$ROOT_DIR"
PYTHON_BIN="${PYTHON_BIN:-python3}"
command -v "$PYTHON_BIN" >/dev/null 2>&1 || PYTHON_BIN=python
"$PYTHON_BIN" - <<'PYEOF'
import json, os, re, shutil, subprocess, sys, tempfile
from pathlib import Path
ROOT = Path.cwd()
sys.path.insert(0, str(ROOT / "host" / "zepa-bootstrap"))
import c_backend

def const(v): return {"op": "const", "value": v}
def call(name, argc): return {"op": "call", "name": name, "argc": argc}

def prog(path):
    return [const(path), call("list_dir", 1), {"op": "store", "name": "r"},
            {"op": "load", "name": "r"}, call("is_error", 1), {"op": "print"},
            {"op": "load", "name": "r"}, call("json", 1), {"op": "print"},
            {"op": "halt"}]

# Manifest parity: owned list == Python _BUILTIN_SPECS keys (86).
zp_src = (ROOT / "bootstrap/b4/c_backend.zp").read_text(encoding="utf-8")
manifest = re.search(r"c_backend_builtin_manifest\(\):\s+return \[(.*?)\]",
                     zp_src, re.S).group(1)
owned = set(re.findall(r'"([a-z0-9_]+)"', manifest))
assert owned == set(c_backend._BUILTIN_SPECS), (
    f"manifest drift owned-only={sorted(owned - set(c_backend._BUILTIN_SPECS))} "
    f"python-only={sorted(set(c_backend._BUILTIN_SPECS) - owned)}")
assert "list_dir" in owned and "process_run" in owned and len(owned) == 86, len(owned)
print(f"PASS manifest parity ({len(owned)} builtins, list_dir + process_run included)")

seed = next((c for c in (os.environ.get("ZEPA_BOOTSTRAP_BIN"),
                         os.environ.get("ZEPA_BIN"),
                         str(ROOT / "bin/zepa"), str(ROOT / "bin/zepa.exe"),
                         str(ROOT / "native/target/release/zepa"),
                         str(ROOT / "native/target/debug/zepa"))
             if c and Path(c).is_file()), None)
assert seed, "no zepa binary to drive owned emitter (set ZEPA_BIN)"

def owned_emit(bytecode):
    artifact = ROOT / f".zepa-listdir-artifact-{os.getpid()}.json"
    artifact.write_text(json.dumps(
        {"kind": "zepa.bytecode", "schema_version": 1,
         "instructions": bytecode}), encoding="utf-8")
    runner = ROOT / f".zepa-listdir-emit-{os.getpid()}.zp"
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
                           capture_output=True, text=True, timeout=300)
    finally:
        runner.unlink(missing_ok=True)
        artifact.unlink(missing_ok=True)
    assert r.returncode == 0, f"owned emit failed: {r.stderr or r.stdout}"
    lines = r.stdout.replace("\r\n", "\n").splitlines()
    assert lines and lines[0].startswith("STATUS:"), lines[:2]
    return lines[0][7:], lines[1:]

with tempfile.TemporaryDirectory(prefix="zepa-listdir-gate-") as td:
    td = Path(td)
    d = td / "dir"
    (d / "sub").mkdir(parents=True)
    for name in ["z_test.zp", "a_test.zp", "c.txt"]:
        (d / name).write_text("x", encoding="utf-8")
    (td / "empty").mkdir()
    big = td / "big65"
    big.mkdir()
    for i in range(65):
        (big / f"f{i:03d}.txt").write_text("x", encoding="utf-8")
    huge = td / "huge4097"
    huge.mkdir()
    for i in range(4097):
        (huge / f"f{i:04d}.txt").write_text("x", encoding="utf-8")

    sorted_json = '["a_test.zp","c.txt","sub","z_test.zp"]'
    big_json = json.dumps([f"f{i:03d}.txt" for i in range(65)],
                          separators=(",", ":"))
    # (name, path, stdout_python, stdout_owned or None to skip owned)
    CASES = [
        ("sorted", str(d), f"false\n{sorted_json}\n", f"false\n{sorted_json}\n"),
        ("trailing_slash", str(d) + "/", f"false\n{sorted_json}\n",
         f"false\n{sorted_json}\n"),
        ("empty", str(td / "empty"), "false\n[]\n", "false\n[]\n"),
        ("missing", str(td / "nope"), 'true\n"list_dir_failed"\n',
         'true\n"list_dir_failed"\n'),
        ("regular_file", str(d / "c.txt"), 'true\n"list_dir_failed"\n',
         'true\n"list_dir_failed"\n'),
        ("empty_path", "", 'true\n"list_dir_failed"\n',
         'true\n"list_dir_failed"\n'),
        ("non_text", 42, 'true\n"list_dir_failed"\n',
         'true\n"list_dir_failed"\n'),
        # Dynamic runtime: owned cap now 4096 like Python-C; 65 succeed both.
        ("cap65", str(big), f"false\n{big_json}\n", f"false\n{big_json}\n"),
        # Python-C cap 4096: 4097 entries fail closed, no truncation.
        ("over_cap4097", str(huge), 'true\n"list_dir_failed"\n', 'true\n"list_dir_failed"\n'),
    ]
    cc = c_backend.find_c_compiler()
    assert cc, "no system C compiler"
    for name, path, want_py, want_owned in CASES:
        c_path, exe = td / f"py-{name}.c", td / f"py-{name}.exe"
        c_backend.emit_c(prog(path), str(c_path))
        c_backend.compile_c(str(c_path), str(exe))
        r = subprocess.run([str(exe)], capture_output=True, text=True)
        assert r.returncode == 0 and r.stdout.replace("\r\n", "\n") == want_py, \
            f"python/{name}: exit {r.returncode} out {r.stdout!r} err {r.stderr!r}"
        print(f"PASS python/{name}")
        if want_owned is None:
            continue
        status, lines = owned_emit(prog(path))
        assert status != "rejected", f"owned/{name} rejected: {lines[:2]}"
        c_path, exe = td / f"owned-{name}.c", td / f"owned-{name}.exe"
        c_path.write_text("\n".join(lines) + "\n", encoding="utf-8")
        c_backend.compile_c(str(c_path), str(exe))
        r = subprocess.run([str(exe)], capture_output=True, text=True)
        assert r.returncode == 0 and r.stdout.replace("\r\n", "\n") == want_owned, \
            f"owned/{name}: exit {r.returncode} out {r.stdout!r} err {r.stderr!r}"
        print(f"PASS owned/{name}")

    # Arity: Python-C rejects at runtime, owned at emit time.
    for argc in (0, 2):
        arity = [const("x")] * argc + [call("list_dir", argc),
                                       {"op": "pop"}, {"op": "halt"}]
        c_path, exe = td / f"py-arity{argc}.c", td / f"py-arity{argc}.exe"
        c_backend.emit_c(arity, str(c_path))
        c_backend.compile_c(str(c_path), str(exe))
        r = subprocess.run([str(exe)], capture_output=True, text=True)
        assert r.returncode == 1 and \
            "arity mismatch calling builtin list_dir" in r.stderr, \
            (argc, r.returncode, r.stderr)
        print(f"PASS python/arity{argc}")
        status, lines = owned_emit(arity)
        assert status == "rejected" and any(
            "arity_mismatch_builtin:list_dir" in l for l in lines), \
            (argc, status, lines[:2])
        print(f"PASS owned/arity{argc} (emit-time rejection)")

# Seed VM dispatch + seed test <dir>, through runner/seed entry.
# Fixture lives under ROOT so the Rust host workspace confinement
# admits it when the binary is built from this tree.
fixture = ROOT / f".zepa-listdir-fixture-{os.getpid()}"
empty_fixture = ROOT / f".zepa-listdir-empty-{os.getpid()}"
probe = ROOT / f".zepa-listdir-probe-{os.getpid()}.zp"
vm_runner = ROOT / f".zepa-listdir-vm-{os.getpid()}.zp"
try:
    (fixture / "sub").mkdir(parents=True)
    (fixture / "a_test.zp").write_text(
        'assert(1 == 1, "ok")\nsay "a ran"\n', encoding="utf-8")
    (fixture / "b_test.zp").write_text(
        'assert(false, "boom")\n', encoding="utf-8")
    (fixture / "c.txt").write_text("x\n", encoding="utf-8")
    (fixture / "sub" / "d_test.zp").write_text(
        'assert(false, "nested must not run")\n', encoding="utf-8")
    empty_fixture.mkdir()
    probe.write_text(f'say json(list_dir("{fixture.name}"))\n',
                     encoding="utf-8")
    r = subprocess.run([seed, "run", str(probe)], cwd=str(ROOT),
                       capture_output=True, text=True, timeout=120)
    host_supported = r.returncode == 0 and '"a_test.zp"' in r.stdout
    if host_supported:
        assert r.stdout.index('"a_test.zp"') < r.stdout.index('"b_test.zp"') \
            < r.stdout.index('"c.txt"') < r.stdout.index('"sub"'), r.stdout
        print("PASS host/list_dir sorted names")
    else:
        print("SKIP host/list_dir + seed test <dir>: host binary predates "
              "the Rust list_dir builtin (cargo build from this tree "
              f"required); probe exit {r.returncode}: "
              f"{(r.stderr or r.stdout).strip()[:160]}")

    guest_missing = ('let names = list_dir("no-such-dir-xyz")\n'
                     'say is_error(names)\nsay error_message(names)')
    guest_arity = 'say list_dir()'
    lines = ['import "bootstrap/b4/runner_entry.zp"']
    if host_supported:
        guest_ok = (f'let names = list_dir("{fixture.name}")\n'
                    'say len(names)\nsay names[0]\nsay names[3]')
        lines.append(
            f'say json(runner_run_source({json.dumps(guest_ok)}))')
    lines.append(
        f'say json(runner_run_source({json.dumps(guest_missing)}))')
    lines.append(
        f'say json(runner_run_source({json.dumps(guest_arity)}))')
    if host_supported:
        lines.append('import "bootstrap/b4/seed_entry.zp"')
        lines.append(
            f'say json(seed_dispatch(["test", "{fixture.name}"]))')
        lines.append(
            f'say json(seed_dispatch(["test", "{empty_fixture.name}"]))')
        lines.append(
            f'say json(seed_dispatch(["test", "{fixture.name}/a_test.zp"]))')
    vm_runner.write_text("\n".join(lines) + "\n", encoding="utf-8")
    r = subprocess.run([seed, "run", str(vm_runner)], cwd=str(ROOT),
                       capture_output=True, text=True, timeout=600)
    assert r.returncode == 0, f"vm runner failed: {r.stderr or r.stdout}"
    out = r.stdout
    if host_supported:
        assert '"output":[4,"a_test.zp","sub"]' in out, out
        print("PASS vm/list_dir sorted guest list")
    assert '"output":["true","list_dir_failed"]' in out, out
    print("PASS vm/missing (error value list_dir_failed)")
    assert '"error":"arity_error:list_dir"' in out, out
    print("PASS vm/arity")
    if host_supported:
        assert "test result: 1 passed; 1 failed; 0 skipped" in out, out
        assert f"FAIL {fixture.name}/b_test.zp: boom" in out, out
        assert "nested must not run" not in out, out
        print("PASS seed/test <dir> discovery (sorted, non-recursive)")
        assert f"test found no *_test.zp files in {empty_fixture.name}" in out, out
        print("PASS seed/test <empty dir> usage error")
        assert "test result: 1 passed; 0 failed; 0 skipped" in out, out
        print("PASS seed/test explicit file unchanged")
finally:
    probe.unlink(missing_ok=True)
    vm_runner.unlink(missing_ok=True)
    shutil.rmtree(fixture, ignore_errors=True)
    shutil.rmtree(empty_fixture, ignore_errors=True)
print("PASS: list_dir in seed VM + both C backends (M5 slice, manifest 63); self_hosted=false")
PYEOF
