#!/usr/bin/env bash
set -euo pipefail
ROOT_DIR=$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)
cd "$ROOT_DIR"
runner=$(mktemp "$ROOT_DIR/.zepa-b4-try-runtime.XXXXXX.zp"); runner_rel=$(basename "$runner"); out=$(mktemp)
trap 'rm -f "$runner" "$out"' EXIT
cat >"$runner" <<'ZP'
import "bootstrap/b4/compiler_driver.zp"
import "bootstrap/b3/vm.zp"
fn run_case(source):
    let compiled = driver_seed_compile_ast_source(source, "try-runtime.zp")
    let state = vm_run(compiled["instructions"])
    say state["error"]
    for item in state["output"]:
        say item
run_case("try:\n    say 1 / 0\ncatch err:\n    say err")
run_case("try:\n    let v = from_json(\"{nope\")\n    say v\ncatch err:\n    say \"caught-json\"")
run_case("fn boom():\n    return 1 / 0\ntry:\n    say boom()\ncatch err:\n    say err")
run_case("say 1 / 0")
ZP
ZEPA_BIN="${ZEPA_BIN:-native/target/release/zepa}"
"$ZEPA_BIN" "$runner_rel" >"$out"
python3 - "$out" <<'PY'
import pathlib,sys
lines=[l.strip() for l in pathlib.Path(sys.argv[1]).read_text().splitlines() if l.strip()]
expected=["none","division by zero","none","caught-json","none","division by zero","division by zero"]
if lines!=expected: raise SystemExit(f"unexpected try-runtime output: {lines!r}")
PY
printf 'B4 seed VM try/runtime gate passed: div-zero, from_json, cross-frame catch; uncaught halts\n'
