#!/usr/bin/env bash
# Tagged values in the owned C runtime (bootstrap/b4/c_backend.zp):
# every Zepa value is one 64-bit word, low 4 bits tag + 60-bit
# payload (number/bool/none/string/list/map/option/error/closure/
# task/module; ZEPA_TAG_FLOAT reserved, float consts still
# rejected). This gate builds guest fixtures through a seed binary
# (ZEPA_BIN, else $1; seed2/seed3) with the owned backend and pins
# exact stdout: scalar distinction (none/false/0/true/1), json/
# type/str, truthiness (seed VM vm_assert_truthy table), builtin
# return tags, deep equality, db NULL/bool binding, process_run
# success bool, and native-compiled b1 parser parity with the seed
# VM (semantic JSON equality; map key order in json() is insertion
# order native vs sorted in the VM, a pre-existing divergence).
# Declared divergences: truthiness "0"/empty-list follows the VM,
# not Python to_bool/Rust; missing map key is none (Python index
# differs, map_get agrees); numbers are 60-bit (consts outside are
# rejected, arithmetic wraps); from_json non-integer numbers fail
# closed; http ok/parse_error/handle stay numbers (vm.zp contract);
# db handle stays a number (Python host parity). self_hosted=false.
set -euo pipefail
ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$ROOT_DIR"
ZEPA_BIN="${ZEPA_BIN:-${1:-}}"
if [ -z "$ZEPA_BIN" ] || [ ! -x "$ZEPA_BIN" ]; then
    echo "SKIP: no seed binary (set ZEPA_BIN to a seed2/seed3 binary)"
    exit 0
fi
case "$ZEPA_BIN" in /*) ;; *) ZEPA_BIN="$ROOT_DIR/$ZEPA_BIN" ;; esac
export ZEPA_BIN
export ZEPA_PROCESS_TIMEOUT_MS="${ZEPA_PROCESS_TIMEOUT_MS:-300000}"
python3 - <<'PYEOF'
import json, os, subprocess, tempfile
from pathlib import Path
ROOT = Path.cwd()
BIN = os.environ["ZEPA_BIN"]
CC = os.environ.get("ZEPA_CC", "clang")

FIXTURES = {'scalars': 'fn check(name, cond):\n    if cond:\n        say name + ": ok"\n    else:\n        say name + ": FAIL"\n\ncheck("none_ne_false", none != false)\ncheck("none_ne_zero", none != 0)\ncheck("false_ne_zero", false != 0)\ncheck("true_ne_one", true != 1)\ncheck("none_eq_none", none == none)\ncheck("false_eq_false", false == false)\ncheck("zero_eq_zero", 0 == 0)\ncheck("true_eq_true", true == true)\nlet xs = [none, false, 0, true, 1]\ncheck("list_none", xs[0] == none and xs[0] != false and xs[0] != 0)\ncheck("list_false", xs[1] == false and xs[1] != 0)\ncheck("list_zero", xs[2] == 0 and xs[2] != false)\ncheck("list_true", xs[3] == true and xs[3] != 1)\ncheck("list_one", xs[4] == 1 and xs[4] != true)\nlet m = {"a": none, "b": false, "c": 0}\ncheck("map_none", m["a"] == none)\ncheck("map_missing_none", m["missing"] == none)\ncheck("map_missing_ne_false", m["missing"] != false)\ncheck("has_key_a", has_key(m, "a") == true)\ncheck("has_key_missing", has_key(m, "missing") == false)\ncheck("big_number", 268435456 + 1 == 268435457)\ncheck("big_type", type(268435456) == "number")\ncheck("big_ne_list", 268435456 != [1])\nsay "json_none: " + json(none)\nsay "json_false: " + json(false)\nsay "json_true: " + json(true)\nsay "json_zero: " + json(0)\nsay "json_list: " + json([none, false, 0, true, 1])\nsay "json_map: " + json({"a": none})\ncheck("from_json_null", from_json("null") == none)\ncheck("from_json_false", from_json("false") == false)\ncheck("from_json_true", from_json("true") == true)\ncheck("from_json_num", from_json("42") == 42)\nsay "json_roundtrip: " + json(from_json("{\\"a\\":[1,true,null,\\"x\\"]}"))\nsay "type_none: " + type(none)\nsay "type_true: " + type(true)\nsay "type_zero: " + type(0)\nsay "type_text: " + type("x")\nsay "type_list: " + type([])\nsay "type_map: " + type({})\nsay "str_none: " + str(none)\nsay "str_false: " + str(false)\nsay "str_true: " + str(true)\nsay "str_zero: " + str(0)\nsay none\nsay true\nsay 0\n', 'truthy_builtins': 'fn t(name, value):\n    if value:\n        say name + ": truthy"\n    else:\n        say name + ": falsy"\n    say name + "_not: " + str(not value)\n\nt("none", none)\nt("false", false)\nt("true", true)\nt("zero", 0)\nt("one", 1)\nt("empty_text", "")\nt("false_text", "false")\nt("zero_text", "0")\nt("empty_list", [])\nt("list_zero", [0])\nt("empty_map", {})\nsay "and1: " + str(true and false)\nsay "or1: " + str(false or true)\nsay "and_none: " + str(none and true)\nsay "contains_bool: " + str(contains([1, 2], 2) == true)\nsay "contains_ne_one: " + str(contains([1, 2], 2) != 1)\nsay "starts_bool: " + str(starts_with("abc", "a") == true)\nsay "ends_bool: " + str(ends_with("abc", "c") == false)\nsay "equal_bool: " + str(equal("a", "a") == true)\nsay "is_error_bool: " + str(is_error(error("x")) == true)\nsay "is_none_none: " + str(is_none(none) == true)\nsay "is_none_false: " + str(is_none(false) == false)\nsay "is_none_zero: " + str(is_none(0) == false)\nsay "none_builtin: " + str(none() == none)\nsay "is_some_some: " + str(is_some(some(0)) == true)\nsay "is_some_none: " + str(is_some(none) == false)\nsay "option_is_none_none: " + str(option_is_none(none) == true)\nsay "option_is_none_some: " + str(option_is_none(some(1)) == false)\nsay "unwrap_some_zero: " + str(unwrap(some(0)) == 0)\nsay "unwrap_or_none: " + str(option_unwrap_or(none, 7) == 7)\nsay "unwrap_or_some: " + str(option_unwrap_or(some(3), 7) == 3)\nsay "len_num: " + str(len([1, 2]) == 2)\nsay "int_text: " + str(int("42") == 42)\nsay "assert_ret_none: " + str(assert(true) == none)\nsay "json_some: " + json(some(1))\nsay "json_error: " + json(error("boom"))\nsay "str_some: " + str(some(1))\nsay "str_list: " + str([1, "a", none, true])\nsay "type_some: " + type(some(1))\nsay "type_error: " + type(error("x"))\nsay "deep_list_eq: " + str([1, [2, none]] == [1, [2, none]])\nsay "deep_map_eq: " + str({"a": 1, "b": none} == {"b": none, "a": 1})\nsay "deep_map_ne: " + str({"a": false} == {"a": 0})\nsay "arith: " + str(7 - 10) + "," + str(6 * 7) + "," + str(17 / 5) + "," + str(17 % 5) + "," + str(0 - 5)\nsay "cmp_bool: " + str((1 < 2) == true) + "," + str(("a" < "b") == true)\n', 'db_tagged': 'let db = db_open(":memory:")\nsay "handle_type: " + type(db)\nlet created = db_exec(db, "CREATE TABLE t (a, b, c, d)", [])\nsay "changes_type: " + type(created["changes"])\nlet inserted = db_exec(db, "INSERT INTO t VALUES (?, ?, ?, ?)", [none, true, 42, "x"])\nsay "insert_changes: " + str(inserted["changes"])\nlet rows = db_query(db, "SELECT a, b, c, d FROM t", [])\nlet row = rows[0]\nsay "a_none: " + str(row["a"] == none)\nsay "a_ne_false: " + str(row["a"] != false)\nsay "b_num: " + str(row["b"] == 1)\nsay "c_num: " + str(row["c"] == 42)\nsay "d_text: " + str(row["d"] == "x")\nsay "json_row: " + json(row)\nlet closed = db_close(db)\nsay "closed_bool: " + str(closed == true)\nsay "closed_ne_one: " + str(closed != 1)\n', 'process_tagged': 'let result = process_run("true", [])\nsay "success_bool: " + str(result["success"] == true)\nsay "success_ne_one: " + str(result["success"] != 1)\nsay "status_num: " + str(result["status"] == 0)\nsay "status_type: " + type(result["status"])\n'}
EXPECTED = {'scalars': 'none_ne_false: ok\nnone_ne_zero: ok\nfalse_ne_zero: ok\ntrue_ne_one: ok\nnone_eq_none: ok\nfalse_eq_false: ok\nzero_eq_zero: ok\ntrue_eq_true: ok\nlist_none: ok\nlist_false: ok\nlist_zero: ok\nlist_true: ok\nlist_one: ok\nmap_none: ok\nmap_missing_none: ok\nmap_missing_ne_false: ok\nhas_key_a: ok\nhas_key_missing: ok\nbig_number: ok\nbig_type: ok\nbig_ne_list: ok\njson_none: null\njson_false: false\njson_true: true\njson_zero: 0\njson_list: [null,false,0,true,1]\njson_map: {"a":null}\nfrom_json_null: ok\nfrom_json_false: ok\nfrom_json_true: ok\nfrom_json_num: ok\njson_roundtrip: {"a":[1,true,null,"x"]}\ntype_none: none\ntype_true: bool\ntype_zero: number\ntype_text: text\ntype_list: list\ntype_map: map\nstr_none: none\nstr_false: false\nstr_true: true\nstr_zero: 0\nnone\ntrue\n0\n', 'truthy_builtins': 'none: falsy\nnone_not: true\nfalse: falsy\nfalse_not: true\ntrue: truthy\ntrue_not: false\nzero: falsy\nzero_not: true\none: truthy\none_not: false\nempty_text: falsy\nempty_text_not: true\nfalse_text: falsy\nfalse_text_not: true\nzero_text: truthy\nzero_text_not: false\nempty_list: falsy\nempty_list_not: true\nlist_zero: truthy\nlist_zero_not: false\nempty_map: truthy\nempty_map_not: false\nand1: false\nor1: true\nand_none: false\ncontains_bool: true\ncontains_ne_one: true\nstarts_bool: true\nends_bool: false\nequal_bool: true\nis_error_bool: true\nis_none_none: true\nis_none_false: true\nis_none_zero: true\nnone_builtin: true\nis_some_some: true\nis_some_none: true\noption_is_none_none: true\noption_is_none_some: true\nunwrap_some_zero: true\nunwrap_or_none: true\nunwrap_or_some: true\nlen_num: true\nint_text: true\nassert_ret_none: true\njson_some: 1\njson_error: "boom"\nstr_some: some(1)\nstr_list: [1, a, none, true]\ntype_some: option\ntype_error: result\ndeep_list_eq: true\ndeep_map_eq: true\ndeep_map_ne: false\narith: -3,42,3,2,-5\ncmp_bool: true,true\n', 'db_tagged': 'handle_type: number\nchanges_type: number\ninsert_changes: 1\na_none: true\na_ne_false: true\nb_num: true\nc_num: true\nd_text: true\njson_row: {"a":null,"b":1,"c":42,"d":"x"}\nclosed_bool: true\nclosed_ne_one: true\n', 'process_tagged': 'success_bool: true\nsuccess_ne_one: true\nstatus_num: true\nstatus_type: number\n'}
PARSER = r"""import "bootstrap/b1/lexer.zp"
import "bootstrap/b1/parser.zp"
say parse_general("say 1\n", "tiny.zp")
let mixed = "let first = 1\nsay first\nif first:\n    let second = 2\n    while second:\n        break\nelse:\n    say none"
say parse_general(mixed, "general-mixed.zp")
say parse_general("if true:\n  say 1", "general-invalid.zp")
say parse_general("fn choose(value):\n    if value:\n        return value\n    else:\n        return 0", "general-function.zp")
say parse_general("class Counter:\n    let value = 0", "general-class.zp")
"""
fails = 0
with tempfile.TemporaryDirectory(prefix="zepa-tagged-gate-") as td:
    td = Path(td)
    for name, source in FIXTURES.items():
        src = td / f"{name}.zp"; src.write_text(source, encoding="utf-8")
        exe = td / name
        r = subprocess.run([BIN, "build", str(src), "--emit-c", str(td / f"{name}.c"),
                            "-o", str(exe), "--cc", CC],
                           cwd=ROOT, capture_output=True, text=True, timeout=600)
        if r.returncode != 0:
            print(f"FAIL {name} build: {r.stdout} {r.stderr}"); fails += 1; continue
        r = subprocess.run([str(exe)], cwd=td, capture_output=True, text=True, timeout=120)
        got = r.stdout.replace("\r\n", "\n")
        if r.returncode != 0 or got != EXPECTED[name]:
            print(f"FAIL {name}: rc={r.returncode}\n{got}\n--- want:\n{EXPECTED[name]}")
            fails += 1
        else:
            print(f"ok {name}")
    # Native parser parity vs seed VM.
    src = td / "parser_harness.zp"; src.write_text(PARSER, encoding="utf-8")
    vm = subprocess.run([BIN, "run", str(src)], cwd=ROOT,
                        capture_output=True, text=True, timeout=600)
    exe = td / "parser_harness"
    build = subprocess.run([BIN, "build", str(src), "--emit-c", str(td / "parser_harness.c"),
                            "-o", str(exe), "--cc", CC],
                           cwd=ROOT, capture_output=True, text=True, timeout=900)
    if vm.returncode != 0 or build.returncode != 0:
        print(f"FAIL parser harness: vm={vm.returncode} build={build.returncode} {build.stdout} {build.stderr}")
        fails += 1
    else:
        native = subprocess.run([str(exe)], cwd=td, capture_output=True, text=True, timeout=300)
        try:
            same = [json.loads(l) for l in vm.stdout.splitlines()] == \
                   [json.loads(l) for l in native.stdout.splitlines()]
        except Exception as exc:
            same = False; print(f"FAIL parser json: {exc}")
        if native.returncode != 0 or not same or "inconsistent dedent" in native.stdout:
            print("FAIL parser parity"); fails += 1
        else:
            print("ok parser_native_parity")
print(f"tagged-values gate: {'PASS' if fails == 0 else str(fails) + ' FAIL'}")
raise SystemExit(1 if fails else 0)
PYEOF
