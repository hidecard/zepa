#!/usr/bin/env bash
# M5 exec slice: process_run(command, [args][, timeout_ms]) in
# seed VM + BOTH C backends.
#
# Rust (native/src/evaluator.rs) already owns process_run: direct
# exec, NO shell, capability-gated (ZEPA_UNTRUSTED=1 disables),
# stdin null, stdout/stderr captured separately, deadline with
# process-group/tree kill, 1 MiB cap per stream, non-UTF-8 output
# rejected, result map {status, success, stdout, stderr}. The
# deadline is configurable (M5 deadline slice): an explicit
# timeout_ms argument wins, else ZEPA_PROCESS_TIMEOUT_MS (legacy
# ZAP_PROCESS_TIMEOUT_MS), else the historical 10000 ms default;
# valid range 1..3600000 ms. A seed build requests 120000 ms for
# its cc link (cc needs ~22s user on the seed subject, so the old
# fixed 10s cap made cc_timeout certain). This gate pins: default
# still times out at 10s, env can lower the deadline (fast proof),
# the argument overrides a lowered env, an 11s process completes
# with a raised 20000 ms deadline, and invalid arg/env values
# fail with the pinned messages. Until
# this slice the seed VM and both C emitters (Python reference
# host/zepa-bootstrap/c_backend.py and Zepa-owned
# bootstrap/b4/c_backend.zp) rejected it, so a seed-built binary
# could not invoke `cc` -- M5 blocker (2) in
# scripts/bootstrap/seed_self_build_gate.sh. This gate pins all
# three surfaces to the Rust contract. self_hosted stays false;
# seed-chain C emission (build command) and list_dir remain.
#
# Declared divergences: owned `success` prints as 1/0 (bare-long
# bool); start-failure OS text after the pinned
# "process_run failed to start: " prefix is platform text.
set -euo pipefail
ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$ROOT_DIR"
PYTHON_BIN="${PYTHON_BIN:-python3}"
command -v "$PYTHON_BIN" >/dev/null 2>&1 || PYTHON_BIN=python
"$PYTHON_BIN" - <<'PYEOF'
import json, os, re, subprocess, sys, tempfile, time
from pathlib import Path
ROOT = Path.cwd()
sys.path.insert(0, str(ROOT / "host" / "zepa-bootstrap"))
import c_backend

def const(v): return {"op": "const", "value": v}
def call(name, argc): return {"op": "call", "name": name, "argc": argc}

HELPER = '''
import os, sys, time
mode = sys.argv[1]
if mode == "ok":
    print("out-line"); print("err-line", file=sys.stderr)
elif mode == "exit3":
    print("three"); sys.exit(3)
elif mode == "echo_arg":
    print(sys.argv[2])
elif mode == "stdin_len":
    print(len(sys.stdin.buffer.read()))
elif mode == "big":
    sys.stdout.write("x" * 1048577)
elif mode == "text300":
    sys.stdout.write("y" * 300)
elif mode == "badutf8":
    os.write(1, b"\\xff\\xfe")
elif mode == "sleep":
    time.sleep(30)
elif mode == "sleep_for":
    time.sleep(float(sys.argv[2])); print("slept")
'''

def run_prog(cmd, args, fields, timeout_ms=None):
    prog = [const(cmd)] + [const(a) for a in args]
    prog += [{"op": "make_list", "count": len(args)}]
    if timeout_ms is None:
        prog += [call("process_run", 2)]
    else:
        prog += [const(timeout_ms), call("process_run", 3)]
    prog += [{"op": "store", "name": "r"}]
    for field in fields:
        prog += [{"op": "load", "name": "r"}, const(field),
                 {"op": "index"}, {"op": "print"}]
    return prog + [{"op": "halt"}]

with tempfile.TemporaryDirectory(prefix="zepa-process-gate-") as td:
    td = Path(td)
    helper = td / "helper.py"
    helper.write_text(HELPER, encoding="utf-8")
    py = sys.executable
    H = str(helper)
    # (name, bytecode, exit, stdout_python, stdout_owned, stderr_substr, env)
    CASES = [
        ("ok", run_prog(py, [H, "ok"], ["stdout", "status", "success", "stderr"]),
         0, "out-line\n\n0\ntrue\nerr-line\n\n", "out-line\n\n0\n1\nerr-line\n\n", "", None),
        ("exit3", run_prog(py, [H, "exit3"], ["status", "success", "stdout"]),
         0, "3\nfalse\nthree\n\n", "3\n0\nthree\n\n", "", None),
        ("shell_literal", run_prog(py, [H, "echo_arg", "; echo hacked"], ["stdout"]),
         0, "; echo hacked\n\n", "; echo hacked\n\n", "", None),
        ("stdin_null", run_prog(py, [H, "stdin_len"], ["stdout"]),
         0, "0\n\n", "0\n\n", "", None),
        ("missing", run_prog("zepa-no-such-cmd-xyz", [], ["status"]),
         1, "", "", "process_run failed to start: ", None),
        ("bad_cmd_type", [const(42), {"op": "make_list", "count": 0},
                          call("process_run", 2), {"op": "pop"}, {"op": "halt"}],
         1, "", "", "process_run expects a text command", None),
        ("bad_args_type", [const(py), const("x"), call("process_run", 2),
                           {"op": "pop"}, {"op": "halt"}],
         1, "", "", "process_run expects a list of text arguments", None),
        ("bad_arg_elem", [const(py), const(42), {"op": "make_list", "count": 1},
                          call("process_run", 2), {"op": "pop"}, {"op": "halt"}],
         1, "", "", "process_run expects a list of text arguments", None),
        ("untrusted", run_prog(py, [H, "ok"], ["status"]),
         1, "", "", "process execution is disabled in untrusted mode",
         {"ZEPA_UNTRUSTED": "1"}),
        ("big_output", run_prog(py, [H, "big"], ["status"]),
         1, "", "", "process_run output exceeds the 1048576 byte limit", None),
        ("bad_utf8", run_prog(py, [H, "badutf8"], ["status"]),
         1, "", "", "process_run stdout is not UTF-8", None),
        ("text300", run_prog(py, [H, "text300"], ["stdout"]),
         0, "y" * 300 + "\n", "y" * 300 + "\n", "", None),  # dynamic strings: no 255-byte truncation
        ("timeout", run_prog(py, [H, "sleep"], ["status"]),
         1, "", "", "process_run exceeded the 10 second limit", None),
        # Deadline slice: env lowers the deadline (fast), the
        # explicit argument overrides that lowered env, and a
        # process running past the old fixed 10s cap completes
        # when the caller raises the deadline (seed-build cc).
        ("timeout_env_down", run_prog(py, [H, "sleep_for", "2"], ["status"]),
         1, "", "", "process_run exceeded the 300 millisecond limit",
         {"ZEPA_PROCESS_TIMEOUT_MS": "300"}),
        ("timeout_arg_overrides_env",
         run_prog(py, [H, "sleep_for", "1"], ["stdout", "status"], 5000),
         0, "slept\n\n0\n", "slept\n\n0\n", "",
         {"ZEPA_PROCESS_TIMEOUT_MS": "300"}),
        ("timeout_raised_over_10s",
         run_prog(py, [H, "sleep_for", "11"], ["stdout", "status"], 20000),
         0, "slept\n\n0\n", "slept\n\n0\n", "", None),
        ("timeout_bad_arg", run_prog(py, [H, "ok"], ["status"], 0),
         1, "", "",
         "process_run expects a positive integer timeout_ms up to 3600000",
         None),
        ("timeout_bad_arg_type", run_prog(py, [H, "ok"], ["status"], "x"),
         1, "", "",
         "process_run expects a positive integer timeout_ms up to 3600000",
         None),
        ("timeout_bad_env", run_prog(py, [H, "ok"], ["status"]),
         1, "", "",
         "process_run ZEPA_PROCESS_TIMEOUT_MS must be a positive integer up to 3600000",
         {"ZEPA_PROCESS_TIMEOUT_MS": "abc"}),
    ]

    def run_exe(exe, env=None):
        full_env = dict(os.environ)
        full_env.pop("ZEPA_UNTRUSTED", None)
        full_env.pop("ZAP_UNTRUSTED", None)
        full_env.pop("ZEPA_PROCESS_TIMEOUT_MS", None)
        full_env.pop("ZAP_PROCESS_TIMEOUT_MS", None)
        if env:
            full_env.update(env)
        start = time.time()
        r = subprocess.run([str(exe)], cwd=str(ROOT), capture_output=True,
                           text=True, env=full_env, timeout=60)
        return (r.returncode, r.stdout.replace("\r\n", "\n"),
                r.stderr.replace("\r\n", "\n"), time.time() - start)

    def check(label, exe, case):
        name, _, want_code, out_py, out_owned, err_sub, env = case
        code, out, err, elapsed = run_exe(exe, env)
        want_out = out_py if label == "python" else out_owned
        assert code == want_code, f"{label}/{name}: exit {code} != {want_code} err={err!r}"
        assert out == want_out, f"{label}/{name}: stdout {out!r} != {want_out!r}"
        if err_sub:
            assert err_sub in err, f"{label}/{name}: stderr {err!r} lacks {err_sub!r}"
        if name == "timeout":
            assert 9 <= elapsed < 25, f"{label}/timeout: elapsed {elapsed:.1f}s"
        if name == "timeout_env_down":
            assert elapsed < 5, f"{label}/timeout_env_down: elapsed {elapsed:.1f}s"
        if name == "timeout_raised_over_10s":
            assert 10.5 <= elapsed < 25, \
                f"{label}/timeout_raised_over_10s: elapsed {elapsed:.1f}s"
        print(f"PASS {label}/{name}")

    # Manifest parity: owned list == Python _BUILTIN_SPECS keys (63).
    zp_src = (ROOT / "bootstrap/b4/c_backend.zp").read_text(encoding="utf-8")
    manifest = re.search(r"c_backend_builtin_manifest\(\):\s+return \[(.*?)\]",
                         zp_src, re.S).group(1)
    owned = set(re.findall(r'"([a-z0-9_]+)"', manifest))
    assert owned == set(c_backend._BUILTIN_SPECS), (
        f"manifest drift owned-only={sorted(owned - set(c_backend._BUILTIN_SPECS))} "
        f"python-only={sorted(set(c_backend._BUILTIN_SPECS) - owned)}")
    assert "process_run" in owned and len(owned) == 82, len(owned)
    print(f"PASS manifest parity ({len(owned)} builtins, process_run included)")

    cc = c_backend.find_c_compiler()
    assert cc, "no system C compiler"
    # Python reference emitter.
    for case in CASES:
        c_path, exe = td / f"py-{case[0]}.c", td / f"py-{case[0]}.exe"
        c_backend.emit_c(case[1], str(c_path))
        c_backend.compile_c(str(c_path), str(exe))
        check("python", exe, case)
    for bad_arity in (1, 4):
        arity = [const(py)] * bad_arity + [call("process_run", bad_arity),
                                           {"op": "pop"}, {"op": "halt"}]
        c_path, exe = td / f"py-arity{bad_arity}.c", td / f"py-arity{bad_arity}.exe"
        c_backend.emit_c(arity, str(c_path))
        c_backend.compile_c(str(c_path), str(exe))
        code, out, err, _ = run_exe(exe)
        assert code == 1 and "arity mismatch calling builtin process_run" in err, (code, err)
        print(f"PASS python/arity{bad_arity}")

    # Zepa-owned emitter + seed VM, driven by the reference host
    # (same seed lookup as verify_b4_c_backend_assert.sh).
    seed = next((c for c in (os.environ.get("ZEPA_BOOTSTRAP_BIN"),
                              os.environ.get("ZEPA_BIN"),
                              str(ROOT / "bin/zepa"), str(ROOT / "bin/zepa.exe"),
                              str(ROOT / "native/target/release/zepa"),
                              str(ROOT / "native/target/debug/zepa"))
                 if c and Path(c).is_file()), None)
    assert seed, "no zepa binary to drive owned emitter (set ZEPA_BIN)"
    def owned_emit(bytecode):
        artifact = ROOT / f".zepa-process-artifact-{os.getpid()}.json"
        artifact.write_text(json.dumps(
            {"kind": "zepa.bytecode", "schema_version": 1,
             "instructions": bytecode}), encoding="utf-8")
        runner = ROOT / f".zepa-process-emit-{os.getpid()}.zp"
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
    for case in CASES:
        status, lines = owned_emit(case[1])
        assert status != "rejected", f"owned/{case[0]} rejected: {lines[:2]}"
        c_path, exe = td / f"owned-{case[0]}.c", td / f"owned-{case[0]}.exe"
        c_path.write_text("\n".join(lines) + "\n", encoding="utf-8")
        c_backend.compile_c(str(c_path), str(exe))
        check("owned", exe, case)
    for bad_arity in (1, 4):
        arity = [const(py)] * bad_arity + [call("process_run", bad_arity),
                                           {"op": "pop"}, {"op": "halt"}]
        status, lines = owned_emit(arity)
        assert status == "rejected" and any(
            "arity_mismatch_builtin:process_run" in l for l in lines), (status, lines[:2])
        print(f"PASS owned/arity{bad_arity} (emit-time rejection)")

    # Seed VM dispatch (bootstrap/b3/vm.zp) through runner_entry:
    # guest process_run delegates to the host contract.
    vm_runner = ROOT / f".zepa-process-vm-{os.getpid()}.zp"
    guest_ok = (f'let r = process_run("{py}", ["{H}", "ok"])\n'
                'say r["stdout"]\nsay r["status"]\nsay r["success"]')
    guest_missing = ('try:\n    let r = process_run("zepa-no-such-cmd-xyz", [])\n'
                     '    say "no"\nexcept e:\n    say e')
    # Deadline through the seed VM -> Rust host: with the env
    # deadline lowered to 300 ms a 2s sleep times out in the
    # 2-arg form, and the explicit 5000 ms argument overrides it.
    guest_env_down = (f'try:\n    let r = process_run("{py}", ["{H}", "sleep_for", "2"])\n'
                      '    say "no"\nexcept e:\n    say e')
    guest_arg_raised = (f'let r = process_run("{py}", ["{H}", "sleep_for", "1"], 5000)\n'
                        'say r["stdout"]\nsay r["status"]')
    vm_runner.write_text(
        'import "bootstrap/b4/runner_entry.zp"\n'
        f'say json(runner_run_source({json.dumps(guest_ok)}))\n'
        f'say json(runner_run_source({json.dumps(guest_missing)}))\n'
        f'say json(runner_run_source({json.dumps(guest_env_down)}))\n'
        f'say json(runner_run_source({json.dumps(guest_arg_raised)}))\n',
        encoding="utf-8")
    vm_env = dict(os.environ)
    vm_env.pop("ZEPA_UNTRUSTED", None)
    vm_env.pop("ZAP_UNTRUSTED", None)
    vm_env["ZEPA_PROCESS_TIMEOUT_MS"] = "300"
    try:
        r = subprocess.run([seed, "run", str(vm_runner)], cwd=str(ROOT),
                           capture_output=True, text=True, timeout=300,
                           env=vm_env)
    finally:
        vm_runner.unlink(missing_ok=True)
    assert r.returncode == 0, f"vm runner failed: {r.stderr or r.stdout}"
    assert '"output":["out-line\\n",0,true]' in r.stdout, r.stdout
    print("PASS vm/ok")
    assert "process_run failed to start: " in r.stdout, r.stdout
    print("PASS vm/missing (catchable)")
    assert "process_run exceeded the 300 millisecond limit" in r.stdout, r.stdout
    print("PASS vm/timeout_env_down (300 ms env deadline)")
    assert '"output":["slept\\n",0]' in r.stdout, r.stdout
    print("PASS vm/timeout_arg_overrides_env (5000 ms arg)")
print("PASS: process_run in seed VM + both C backends (M5 exec + deadline slices); self_hosted=false")
PYEOF
