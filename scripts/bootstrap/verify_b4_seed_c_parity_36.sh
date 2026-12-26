#!/usr/bin/env bash
# Seed VM / C-backend parity: sorted keys+values, sort validation,
# crypto builtins, try/catch over runtime errors, host-builtin and
# db delegation in the seed VM. C db_* stays unsupported (unknown
# function rejection); self_hosted=false is unchanged.
set -euo pipefail
ROOT_DIR=$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)
cd "$ROOT_DIR"
ZEPA_BIN="${ZEPA_BIN:-native/target/release/zepa}"
python3 - "$ZEPA_BIN" <<'PY'
import json, pathlib, subprocess, sys, tempfile
sys.path.insert(0, "host/zepa-bootstrap")
import c_backend
seed = sys.argv[1]
expected = ["a", "b", "1", "2", "1", "3",
    "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
    "b60090e3052297aeb5a080889ce2fc4bca957e756faeb4df7d31800ca1e771ec",
    "aGk_", "hi?", "true", "division by zero",
    "sort expects a list of numbers or text", "keys expects a map",
    "division by zero"]

# --- canonical bytecode through both C emitters ---
prog = []
def emit(op, **kw):
    prog.append({"op": op, **kw}); return len(prog) - 1
fd = emit("function_def", name="boom", params=[], entry=1, end=0)
emit("const", value=1); emit("const", value=0); emit("divide"); emit("return_value")
prog[fd]["end"] = len(prog)
emit("make_map"); emit("const", value="b"); emit("const", value=2); emit("map_set_pair")
emit("const", value="a"); emit("const", value=1); emit("map_set_pair"); emit("store", name="m")
for fn, i in [("keys", 0), ("keys", 1), ("values", 0), ("values", 1)]:
    emit("load", name="m"); emit("call", name=fn, argc=1)
    emit("const", value=i); emit("index"); emit("print")
for v in (3, 1, 2): emit("const", value=v)
emit("make_list", count=3); emit("call", name="sort", argc=1); emit("store", name="s")
for i in (0, 2):
    emit("load", name="s"); emit("const", value=i); emit("index"); emit("print")
emit("const", value="abc"); emit("call", name="sha256", argc=1); emit("print")
emit("const", value="k"); emit("const", value="m")
emit("call", name="hmac_sha256", argc=2); emit("print")
emit("const", value="hi?"); emit("call", name="base64url_encode", argc=1); emit("print")
emit("const", value="aGk_"); emit("call", name="base64url_decode", argc=1); emit("print")
emit("const", value="x"); emit("const", value="x")
emit("call", name="constant_time_equals", argc=2); emit("print")
def try_case(body, binding):
    tb = emit("try_begin", binding=binding, target=0)
    body(); emit("try_end"); jmp = emit("jump", target=0)
    prog[tb]["target"] = len(prog)
    emit("load", name=binding); emit("print")
    prog[jmp]["target"] = len(prog)
try_case(lambda: (emit("const", value=1), emit("const", value=0),
                  emit("divide"), emit("print")), "err")
try_case(lambda: (emit("const", value=1), emit("const", value="a"),
                  emit("make_list", count=2), emit("call", name="sort", argc=1),
                  emit("print")), "err2")
try_case(lambda: (emit("const", value=1), emit("make_list", count=1),
                  emit("call", name="keys", argc=1), emit("print")), "err3")
try_case(lambda: (emit("call", name="boom", argc=0), emit("print")), "err4")
emit("halt")

def normalize(lines):
    return ["true" if l == "1" and i == 10 else l for i, l in enumerate(lines)]

with tempfile.TemporaryDirectory() as td:
    td = pathlib.Path(td)
    # Python reference C backend
    c_backend.emit_c_from_bytecode(
        {"kind": "zepa.bytecode", "schema_version": 1, "instructions": prog},
        str(td / "py.c"))
    c_backend.compile_c(str(td / "py.c"), str(td / "py"))
    out = subprocess.run([str(td / "py")], capture_output=True, text=True)
    assert out.returncode == 0, out.stderr
    assert normalize(out.stdout.splitlines()) == expected, out.stdout
    # Zepa-owned C backend
    artifact = pathlib.Path(".zepa-parity36-artifact.json")
    runner = pathlib.Path(".zepa-parity36-runner.zp")
    artifact.write_text(json.dumps(
        {"kind": "zepa.bytecode", "schema_version": 1, "instructions": prog}))
    runner.write_text(
        'import "bootstrap/b4/c_backend.zp"\n'
        'let artifact = from_json(read_text(".zepa-parity36-artifact.json"))\n'
        'let generated = c_backend_emit(artifact["instructions"])\n'
        'say "STATUS:" + generated["status"]\n'
        'for line in generated["lines"]:\n    say line\n')
    try:
        r = subprocess.run([seed, str(runner)], capture_output=True, text=True)
    finally:
        artifact.unlink(missing_ok=True); runner.unlink(missing_ok=True)
    assert r.returncode == 0, r.stderr
    lines = r.stdout.splitlines()
    assert lines and not lines[0].endswith("rejected"), lines[:1]
    (td / "zp.c").write_text("\n".join(lines[1:]) + "\n")
    c_backend.compile_c(str(td / "zp.c"), str(td / "zp"))
    out = subprocess.run([str(td / "zp")], capture_output=True, text=True)
    assert out.returncode == 0, out.stderr
    assert normalize(out.stdout.splitlines()) == expected, out.stdout

# --- seed VM (host-delegated crypto/db; errors routed to guest try) ---
runner = pathlib.Path(".zepa-parity36-seed.zp")
runner.write_text('''
import "bootstrap/b4/compiler_driver.zp"
import "bootstrap/b3/vm.zp"
fn run_case(source):
    let compiled = driver_seed_compile_ast_source(source, "parity36.zp")
    let state = vm_run(compiled["instructions"])
    say state["error"]
    for item in state["output"]:
        say item
run_case("let m = {\\"b\\": 2, \\"a\\": 1}\\nsay keys(m)\\nsay values(m)\\nsay sort([3, 1, 2])\\nsay sha256(\\"abc\\")\\nsay hmac_sha256(\\"k\\", \\"m\\")\\nsay base64url_decode(base64url_encode(\\"hi?\\"))\\nsay constant_time_equals(\\"x\\", \\"x\\")")
run_case("try:\\n    say keys([1])\\ncatch e:\\n    say e\\ntry:\\n    say sort([1, \\"a\\"])\\ncatch e:\\n    say e\\ntry:\\n    say char_at(\\"ab\\", 9)\\ncatch e:\\n    say e\\ntry:\\n    say range(0, \\"x\\")\\ncatch e:\\n    say e\\ntry:\\n    say sha256(1)\\ncatch e:\\n    say e")
run_case("let db = db_open(\\":memory:\\")\\ndb_exec(db, \\"CREATE TABLE t AS SELECT ? AS title\\", [\\"learn\\"])\\nlet rows = db_query(db, \\"SELECT title FROM t\\", [])\\nsay rows[0][\\"title\\"]\\nsay db_close(db)\\ntry:\\n    say db_query(db, \\"SELECT 1\\", [])\\ncatch e:\\n    say \\"db-closed-caught\\"")
''')
try:
    r = subprocess.run([seed, str(runner)], capture_output=True, text=True)
finally:
    runner.unlink(missing_ok=True)
assert r.returncode == 0, r.stderr + r.stdout
lines = [l.strip() for l in r.stdout.splitlines() if l.strip()]
expected_seed = ["none", "[a, b]", "[1, 2]", "[1, 2, 3]",
    "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
    "b60090e3052297aeb5a080889ce2fc4bca957e756faeb4df7d31800ca1e771ec",
    "hi?", "true", "none", "keys expects a map",
    "sort expects a list of numbers or text", "char_at index out of range",
    "range expects numeric arguments", "sha256 expects text",
    "none", "learn", "true", "db-closed-caught"]
assert lines == expected_seed, lines
print("seed/C parity gate passed")
PY
printf 'B4 seed/C parity gate passed: sorted keys/values, sort, crypto, try (incl. cross-frame), seed host/db delegation\n'