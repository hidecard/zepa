#!/usr/bin/env bash
# Self-host roadmap M2-M4: seed frontend error channel + seed CLI
# check/fmt/lint/test/doctor (seed-frontend scope, labelled; not
# Rust project/type/registry parity, self_hosted=false unchanged).
# M2: malformed source fails closed in run (was: `let = =` / `say (`
# compiled, printed 0, exit 0; a trailing block header crashed the
# host). M3: check (no execution) + exact Rust fmt/lint rules.
# M4: test over explicit *_test.zp files or a directory discovered
# with the list_dir primitive (M5 slice) + guest assert() in the
# seed VM + doctor. Not CI-wired (ci.yml is Browser-direct); wire
# next to verify_b4_vm_opcode_coverage when landed, and re-run B4
# full evidence (seed_lowering/runner/seed_entry/vm are B4 surface).
set -euo pipefail
ROOT_DIR=$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)
cd "$ROOT_DIR"
ZEPA_BIN="${ZEPA_BIN:-${ZAP_BIN:-bin/zepa}}"
if [ ! -x "$ZEPA_BIN" ] && [ -x "$ZEPA_BIN.exe" ]; then
    ZEPA_BIN="$ZEPA_BIN.exe"
fi
if [ ! -x "$ZEPA_BIN" ]; then
    echo "SKIP: No Zepa binary available for seed CLI M2-M4 gate"
    exit 0
fi

# Structural pins: error channel + commands exist, usage prefix kept
# (verify_b4_vm_opcode_coverage greps 'usage: zepa run <file>').
for needle in \
    'export fn seed_diagnose_source(' \
    'export fn seed_compile_program_checked(' \
    'export fn runner_check_file(' \
    'export fn runner_format_source(' \
    'export fn runner_lint_source(' \
    'export fn seed_check_command(' \
    'export fn seed_fmt_command(' \
    'export fn seed_lint_command(' \
    'export fn seed_test_command(' \
    'export fn seed_doctor_command(' \
    'usage: zepa run <file>' \
    'scope\":\"seed_frontend\"'; do
    grep -Fq "$needle" bootstrap/b4/seed_lowering.zp bootstrap/b4/runner_entry.zp bootstrap/b4/seed_entry.zp \
        || { echo "FAIL: missing $needle"; exit 1; }
done
grep -Fq 'if name == "assert":' bootstrap/b3/vm.zp \
    || { echo "FAIL: seed VM assert builtin missing"; exit 1; }
grep -Fq 'self_hosted = false' bootstrap/contracts/VERSIONS.toml \
    || grep -Fq 'self_hosted=false' bootstrap/contracts/VERSIONS.toml \
    || { echo "FAIL: self_hosted must stay false"; exit 1; }

TEST_FILE=$(mktemp ".zepa-seed-m2m4.XXXXXX.zp")
OUTPUT=$(mktemp)
trap 'rm -f "$TEST_FILE" "$OUTPUT" .zepa-m2m4-good.zp .zepa-m2m4-bad.zp .zepa-m2m4-fmt.zp .zepa-m2m4-pass_test.zp .zepa-m2m4-fail_test.zp' EXIT

printf 'say 1 + 2\n' > .zepa-m2m4-good.zp
printf 'let = =\nsay (\n' > .zepa-m2m4-bad.zp
printf 'let x = 1   \n\tsay x' > .zepa-m2m4-fmt.zp
printf 'assert(2 + 3 == 5, "arith")\nsay "pass ran"\n' > .zepa-m2m4-pass_test.zp
printf 'assert(false, "boom")\n' > .zepa-m2m4-fail_test.zp

cat > "$TEST_FILE" <<'EOF'
import "bootstrap/b3/vm.zp"
import "bootstrap/b4/seed_lowering.zp"
import "bootstrap/b4/runner_entry.zp"
import "bootstrap/b4/seed_entry.zp"
fn show(name, result):
    say name + ":" + json(result)
# M2: diagnostics + fail-closed run, valid programs unchanged
show("diag_bad", seed_diagnose_source("let = =\nsay ("))
show("run_bad", runner_run_source("let = =\nsay ("))
show("run_good", runner_run_source("say 1 + 2"))
show("run_header_eof", runner_run_source("fn f():"))
show("run_unclosed", runner_run_source("say (1"))
show("run_missing_cond", runner_run_source("if :\n    say 1"))
show("run_unsupported", runner_run_source("match x:\n    say 1"))
show("diag_clean", seed_diagnose_source("fn double(x):\n    return x * 2\nsay double(21)"))
# M4 guest assert (VM builtin, Rust wording, catchable)
show("assert_pass", runner_run_source("assert(1 == 1, \"ok\")\nsay 7"))
show("assert_fail", runner_run_source("assert(false, \"nope\")"))
show("assert_caught", runner_run_source("try:\n    assert(false, \"nope\")\nexcept e:\n    say e"))
# M3 check / fmt / lint via dispatch
show("check_good", seed_dispatch(["check", ".zepa-m2m4-good.zp"]))
show("check_bad", seed_dispatch(["check", ".zepa-m2m4-bad.zp"]))
show("check_json_bad", seed_dispatch(["check", "--json", ".zepa-m2m4-bad.zp"]))
show("check_missing_arg", seed_dispatch(["check"]))
show("fmt_check_dirty", seed_dispatch(["fmt", "--check", ".zepa-m2m4-fmt.zp"]))
show("fmt_json_dirty", seed_dispatch(["fmt", "--check", "--json", ".zepa-m2m4-fmt.zp"]))
show("fmt_write", seed_dispatch(["fmt", ".zepa-m2m4-fmt.zp"]))
say "fmt_written:" + json(read_text(".zepa-m2m4-fmt.zp"))
show("fmt_check_clean", seed_dispatch(["fmt", "--check", ".zepa-m2m4-fmt.zp"]))
show("lint_clean", seed_dispatch(["lint", ".zepa-m2m4-good.zp"]))
# M4 test / doctor via dispatch
show("test_pass", seed_dispatch(["test", ".zepa-m2m4-pass_test.zp"]))
show("test_mixed", seed_dispatch(["test", ".zepa-m2m4-pass_test.zp", ".zepa-m2m4-fail_test.zp"]))
show("test_json", seed_dispatch(["test", "--json", ".zepa-m2m4-pass_test.zp", ".zepa-m2m4-fail_test.zp"]))
show("test_filter", seed_dispatch(["test", "--filter", "pass", ".zepa-m2m4-pass_test.zp", ".zepa-m2m4-fail_test.zp"]))
show("test_fail_fast", seed_dispatch(["test", "--fail-fast", ".zepa-m2m4-fail_test.zp", ".zepa-m2m4-pass_test.zp"]))
show("test_no_files", seed_dispatch(["test"]))
show("doctor", seed_dispatch(["doctor"]))
show("doctor_json", seed_dispatch(["doctor", "--json"]))
show("help_still", seed_dispatch(["--help"]))
show("version_still", seed_dispatch(["--version"]))
EOF

timeout 600 "$ZEPA_BIN" run "$TEST_FILE" > "$OUTPUT"
cat "$OUTPUT"

expect() {
    grep -Fq "$1" "$OUTPUT" || { echo "FAIL: expected: $1"; exit 1; }
}
expect 'run_bad:{"error":"syntax_error:1:invalid binding name'
expect '"exit_code":1,"output":[],"status":"error"}'
expect 'run_good:{"error":null,"exit_code":0,"output":[3],"status":"ok"}'
expect 'run_header_eof:{"error":"syntax_error:1:missing indented block after header"'
expect 'run_unclosed:{"error":"syntax_error:1:unsupported_in_seed_frontend: multi-line expression'
expect 'run_missing_cond:{"error":"syntax_error:1:missing if condition"'
expect 'unsupported_in_seed_frontend'
expect 'diag_clean:[]'
expect 'assert_pass:{"error":null,"exit_code":0,"output":[7],"status":"ok"}'
expect 'assert_fail:{"error":"nope: expected true, got false","exit_code":1'
expect 'assert_caught:{"error":null,"exit_code":0,"output":["nope: expected true, got false"],"status":"ok"}'
expect 'check_good:{"exit_code":0,"lines":["valid Zepa source: .zepa-m2m4-good.zp (seed frontend)"]}'
expect 'check_bad:{"exit_code":1'
expect 'check_json_bad:{"exit_code":1,"lines":["{\"ok\":false,\"schema\":\"zepa.check\",\"schema_version\":1,\"scope\":\"seed_frontend\"'
expect 'check_missing_arg:{"exit_code":1'
expect 'Zepa check error: manifest read failed'
expect 'fmt_check_dirty:{"exit_code":1,"lines":["would reformat: .zepa-m2m4-fmt.zp"]}'
expect 'fmt_write:{"exit_code":0,"lines":[]}'
expect 'fmt_written:"let x = 1\n    say x\n"'
expect 'fmt_check_clean:{"exit_code":0,"lines":["fmt ok: .zepa-m2m4-fmt.zp"]}'
expect 'lint_clean:{"exit_code":0,"lines":["lint ok: .zepa-m2m4-good.zp"]}'
expect 'test_pass:{"exit_code":0,"lines":["test result: 1 passed; 0 failed; 0 skipped"]}'
expect 'FAIL .zepa-m2m4-fail_test.zp: boom: expected true, got false'
expect 'test result: 1 passed; 1 failed; 0 skipped'
expect '\"schema\":\"zepa.test\",\"schema_version\":1,\"scope\":\"seed_frontend\",\"passed\":1,\"failed\":1'
expect 'test_filter:{"exit_code":0,"lines":["test result: 1 passed; 0 failed; 1 skipped"]}'
expect 'test_fail_fast:{"exit_code":1,"lines":["FAIL .zepa-m2m4-fail_test.zp: boom: expected true, got false","test result: 0 passed; 1 failed; 1 skipped"]}'
expect 'test_no_files:{"exit_code":2'
expect 'test requires *_test.zp files or a directory containing them'
expect 'doctor:{"exit_code":0,"lines":["zepa 2.14.0 (seed)"'
expect 'self_hosted: false'
expect 'version_still:{"exit_code":0,"lines":["zepa 2.14.0 (seed)"]}'
echo "PASS: seed CLI M2-M4 (diagnostics fail-closed, check/fmt/lint/test/doctor seed scope)"
