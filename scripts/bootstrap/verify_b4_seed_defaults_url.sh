#!/usr/bin/env bash
# Seed default parameter values + url_parse/config_dir/config_path
# guest builtins (parity rows run-greet/run-builtins, deleted with
# this batch; 32 declared divergences remain).
#
# Contract: parameter specs parse name/annotation/default in seed
# lowering and the Python bootstrap mirror; omitted trailing
# arguments bind a missing-argument sentinel that the function
# prologue replaces with the default expression, evaluated in the
# callee (defaults may reference earlier parameters). Arity is a
# range (min_argc..params) in the seed VM and both C backends for
# functions, methods, constructors, and closures; exact-arity
# overloads still win. url_parse mirrors the reference evaluator:
# bounded absolute URL -> map {scheme (lowercase), host, path
# ("/" when empty), query, fragment, port some(n)/none} with the
# same error texts. config_dir is the platform configuration
# directory; config_path joins a single relative file name onto
# it and rejects traversal. Builtin manifest parity 89.
#
# Sections: manifest parity always; Python-C fixture compile+run
# always; seed-VM + owned-C fixture when ZEPA_BIN points at a seed
# binary built from this tree (seed2), else SKIP loudly.
set -euo pipefail
ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$ROOT_DIR"
PYTHON_BIN="${PYTHON_BIN:-python3}"
command -v "$PYTHON_BIN" >/dev/null 2>&1 || PYTHON_BIN=python
"$PYTHON_BIN" - <<'PYEOF'
import os, re, subprocess, sys, tempfile
from pathlib import Path
ROOT = Path.cwd()
sys.path.insert(0, str(ROOT / "host" / "zepa-bootstrap"))
import c_backend
from compile import compile_program

zp_src = (ROOT / "bootstrap/b4/c_backend.zp").read_text(encoding="utf-8")
manifest = re.search(r"c_backend_builtin_manifest\(\):\s+return \[(.*?)\]",
                     zp_src, re.S).group(1)
owned = set(re.findall(r'"([a-z0-9_]+)"', manifest))
assert owned == set(c_backend._BUILTIN_SPECS), (
    f"manifest drift owned-only={sorted(owned - set(c_backend._BUILTIN_SPECS))} "
    f"python-only={sorted(set(c_backend._BUILTIN_SPECS) - owned)}")
assert {"url_parse", "config_dir", "config_path"} <= owned
assert len(owned) == 89, len(owned)
print(f"PASS manifest parity ({len(owned)} builtins, url_parse/config_* included)")

FIXTURE = '''
fn greet(name: text = "World", punctuation: text = "!") -> text:
    return "Hello, " + name + punctuation
fn area(width: number, height: number = width + 1) -> number:
    return width * height
fn total(items = [1, 2], extra = 3):
    return len(items) + extra
say greet()
say greet("Zepa", ".")
say area(8)
say area(8, 3)
say total()
say total([9])
let parsed = url_parse("https://Example.com:8443/api?q=zap#top")
say parsed["scheme"]
say parsed["host"]
say parsed["path"]
say parsed["query"]
say parsed["fragment"]
say parsed["port"]
let plain = url_parse("http://example.com")
say plain["path"]
say plain["port"]
let v6 = url_parse("https://[::1]:443/x")
say v6["host"]
say v6["port"]
say type(config_dir())
say config_path("zap-ci-smoke.conf") == config_dir() + "/zap-ci-smoke.conf" or config_path("zap-ci-smoke.conf") == config_dir() + "\\\\zap-ci-smoke.conf"
say "done"
'''
EXPECTED = """Hello, World!
Hello, Zepa.
72
24
5
4
https
Example.com
/api
q=zap
top
some(8443)
/
none
[::1]
some(443)
text
true
done
"""

def run(cmd, cwd, env=None):
    return subprocess.run(cmd, cwd=cwd, env=env, capture_output=True,
                          text=True, timeout=300)

with tempfile.TemporaryDirectory() as tmp:
    tmp = Path(tmp)
    (tmp / "fixture.zp").write_text(FIXTURE, encoding="utf-8")
    # Python-host C backend (seed1 production path).
    c_backend.emit_c(compile_program(FIXTURE), str(tmp / "fixture.c"))
    cc = os.environ.get("ZEPA_CC") or os.environ.get("CC") or "cc"
    exe = tmp / ("fixture.exe" if sys.platform == "win32" else "fixture")
    built = run([cc, "-O1", "-o", str(exe), str(tmp / "fixture.c"), "-lm"], tmp)
    assert built.returncode == 0, built.stderr[-2000:]
    got = run([str(exe)], tmp)
    assert got.returncode == 0 and got.stdout == EXPECTED, (
        f"python-C fixture rc={got.returncode}\n{got.stdout}\n{got.stderr}")
    print("PASS python-C defaults + url_parse/config fixture")

    # Error texts mirror the reference evaluator.
    for source, needle in [
        ('say url_parse("not-a-url")\n',
         "url_parse expects an absolute URL with a scheme"),
        ('say url_parse("https://example.com:99999/")\n',
         "url_parse found an invalid port"),
        ('say url_parse("https:///path")\n', "url_parse requires a host"),
        ('say config_path("../escape")\n',
         "config_path expects a single relative file name"),
        ('fn f(a, b = 1):\n    return a + b\nsay f()\n', "arity"),
    ]:
        (tmp / "bad.zp").write_text(source, encoding="utf-8")
        c_backend.emit_c(compile_program(source), str(tmp / "bad.c"))
        built = run([cc, "-O1", "-o", str(exe), str(tmp / "bad.c"), "-lm"], tmp)
        assert built.returncode == 0, built.stderr[-2000:]
        got = run([str(exe)], tmp)
        assert got.returncode != 0 and needle in (got.stdout + got.stderr), (
            f"error fixture {needle!r}: rc={got.returncode} "
            f"out={got.stdout!r} err={got.stderr!r}")
    print("PASS python-C error texts")

    seed = os.environ.get("ZEPA_BIN", "")
    if not seed:
        print("SKIP seed-VM/owned-C fixture (ZEPA_BIN unset)")
    else:
        seed_fixture = FIXTURE + """
class Greeter:
    fn init(self, greeting: text = "Hi"):
        self.greeting = greeting
    fn greet(self, name: text = "Zepa"):
        return self.greeting + ", " + name
let greeter = Greeter()
say greeter.greet()
say greeter.greet("World")
let loud = Greeter("Hello")
say loud.greet()
"""
        seed_expected = EXPECTED + "Hi, Zepa\nHi, World\nHello, Zepa\n"
        (tmp / "seed_fixture.zp").write_text(seed_fixture, encoding="utf-8")
        got = run([seed, "run", str(tmp / "seed_fixture.zp")], ROOT)
        assert got.returncode == 0 and got.stdout == seed_expected, (
            f"seed run rc={got.returncode}\n{got.stdout}\n{got.stderr}")
        print("PASS seed-VM defaults + url_parse/config fixture")
        built_exe = tmp / ("built.exe" if sys.platform == "win32" else "built")
        got = run([seed, "build", str(tmp / "seed_fixture.zp"), "-o", str(built_exe)],
                  ROOT)
        assert got.returncode == 0, f"seed build: {got.stdout}\n{got.stderr}"
        got = run([str(built_exe)], tmp)
        assert got.returncode == 0 and got.stdout == seed_expected, (
            f"owned-C rc={got.returncode}\n{got.stdout}\n{got.stderr}")
        print("PASS owned-C defaults + url_parse/config fixture")
        for name in ("examples/default_parameters.zp", "scripts/p3_smoke.zp"):
            got = run([seed, "run", name], ROOT)
            assert got.returncode == 0, f"{name}: {got.stdout}\n{got.stderr}"
        print("PASS seed examples/default_parameters.zp + scripts/p3_smoke.zp")
print("verify_b4_seed_defaults_url: PASS")
PYEOF
