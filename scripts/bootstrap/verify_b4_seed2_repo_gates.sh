#!/usr/bin/env bash
# F8: repo gates against the self-built seed2 binary itself.
#
# Previous M2-M4/B4 evidence ran against the Python-produced seed1 or
# the Rust host interpreting .zp sources. This gate runs acceptance
# directly on seed2 (seed1 -> seed2 via owned lowering + c_backend +
# process_run cc link), which is the binary that would ship in a
# full self-host release. Pair with verify_b4_seed_fixpoint.sh
# (seed2.c == seed3.c); neither alone flips self_hosted.
#
# Also enforces the CLI gap ratchet: every command in
# bootstrap/contracts/CLI_SURFACE_GAPS.tsv must still be
# unknown_command/exit 2 on seed2. A command that starts working
# fails this gate until its row is removed in the same batch that
# adds parity tests. While gaps remain, doctor must not claim
# self_hosted true.
#
# Env: ZEPA_SEED2_BIN (required, no silent skip), ZEPA_CC,
# ZEPA_F8_OUT (evidence dir, default mktemp), ZEPA_F8_FULL=1 also
# emits C for the seed subject itself (slow, minutes).
# Exit: 0 pass, 1 regression, 3 blocked (missing seed2/cc).
set -uo pipefail
ROOT_DIR=$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)
cd "$ROOT_DIR"

SEED2="${ZEPA_SEED2_BIN:-}"
[ -n "$SEED2" ] && [ -x "$SEED2" ] || { echo "BLOCKED: set ZEPA_SEED2_BIN to the self-built seed2 binary"; exit 3; }
case "$SEED2" in /*) ;; *) SEED2="$ROOT_DIR/$SEED2" ;; esac
CC_BIN="${ZEPA_CC:-cc}"
command -v "$CC_BIN" >/dev/null 2>&1 || [ -x "$CC_BIN" ] \
    || { echo "BLOCKED: no C compiler '$CC_BIN' (set ZEPA_CC)"; exit 3; }
GAPS="bootstrap/contracts/CLI_SURFACE_GAPS.tsv"
[ -f "$GAPS" ] || { echo "FAIL: missing $GAPS"; exit 1; }

OUT="${ZEPA_F8_OUT:-}"
[ -n "$OUT" ] || OUT=$(mktemp -d "${TMPDIR:-/tmp}/zepa-seed2-f8.XXXXXX") || exit 3
mkdir -p "$OUT/fixtures" "$OUT/logs" || exit 3
PASS=0; FAIL=0
note() { echo "$1"; }
ok()   { PASS=$((PASS+1)); note "ok   $1"; }
bad()  { FAIL=$((FAIL+1)); note "FAIL $1"; }
# expect_rc <label> <want_rc> <cmd...>; stdout+stderr to log
expect_rc() {
    local label="$1" want="$2"; shift 2
    "$@" >"$OUT/logs/$label.log" 2>&1; local rc=$?
    if [ "$rc" -eq "$want" ]; then ok "$label (rc=$rc)"; else bad "$label rc=$rc want=$want log=$OUT/logs/$label.log"; fi
}
grep_log() { # <label> <fixed-string>
    if grep -Fq "$2" "$OUT/logs/$1.log"; then ok "$1 contains: $2"; else bad "$1 missing: $2"; fi
}

printf 'say 6 * 7\n' > "$OUT/fixtures/hello.zp"
printf 'fn broken(:\n' > "$OUT/fixtures/bad.zp"
printf 'say argv()\n' > "$OUT/fixtures/argv.zp"
printf 'assert(1 == 1)\nsay "t1"\n' > "$OUT/fixtures/a_test.zp"
printf 'assert(1 == 2, "boom")\n' > "$OUT/fixtures/b_test.zp"
printf 'let x = 1   \n\tsay x' > "$OUT/fixtures/unformatted.zp"

# Identity + honesty pins
expect_rc version 0 "$SEED2" --version
expect_rc help 0 "$SEED2" --help
grep_log help "usage: zepa run <file>"
expect_rc doctor 0 "$SEED2" doctor
expect_rc doctor-json 0 "$SEED2" doctor --json
GAP_COUNT=$(grep -vc '^#' "$GAPS" || true)
if [ "$GAP_COUNT" -gt 0 ]; then
    if grep -Fq "self_hosted: true" "$OUT/logs/doctor.log" \
       || grep -Fq '"self_hosted":true' "$OUT/logs/doctor-json.log"; then
        bad "doctor claims self_hosted with $GAP_COUNT CLI gaps open"
    else
        ok "doctor honest: self_hosted not claimed ($GAP_COUNT gaps open)"
    fi
fi

# Core commands on seed2 directly
expect_rc check-good 0 "$SEED2" check "$OUT/fixtures/hello.zp"
expect_rc check-bad 1 "$SEED2" check "$OUT/fixtures/bad.zp"
expect_rc check-json 0 "$SEED2" check --json "$OUT/fixtures/hello.zp"
grep_log check-json '"scope":"seed_frontend"'
expect_rc check-seed-main 0 "$SEED2" check bootstrap/b4/seed_main.zp
expect_rc run-hello 0 "$SEED2" run "$OUT/fixtures/hello.zp"
grep_log run-hello "42"
expect_rc run-bare 0 "$SEED2" "$OUT/fixtures/hello.zp"
expect_rc run-argv 0 "$SEED2" run "$OUT/fixtures/argv.zp" one two
expect_rc fmt-check-bad 1 "$SEED2" fmt --check "$OUT/fixtures/unformatted.zp"
expect_rc fmt-check-good 0 "$SEED2" fmt --check "$OUT/fixtures/hello.zp"
expect_rc lint-good 0 "$SEED2" lint "$OUT/fixtures/hello.zp"
expect_rc test-file 0 "$SEED2" test "$OUT/fixtures/a_test.zp"
expect_rc test-fail 1 "$SEED2" test "$OUT/fixtures/b_test.zp"
expect_rc test-json 0 "$SEED2" test --json "$OUT/fixtures/a_test.zp"
grep_log test-json '"passed":1'
expect_rc unknown 2 "$SEED2" definitely-not-a-command
grep_log unknown "unknown_command:definitely-not-a-command"

# Build: seed2 emits C + links a program, linked program runs
expect_rc build-hello 0 "$SEED2" build "$OUT/fixtures/hello.zp" \
    --emit-c "$OUT/fixtures/hello.c" -o "$OUT/fixtures/hello-exe" --cc "$CC_BIN"
if [ -x "$OUT/fixtures/hello-exe" ]; then
    expect_rc build-hello-run 0 "$OUT/fixtures/hello-exe"
    grep_log build-hello-run "42"
else
    bad "build-hello produced no executable"
fi
if [ "${ZEPA_F8_FULL:-0}" = "1" ]; then
    expect_rc build-seed-emit 0 "$SEED2" build bootstrap/b4/seed_main.zp \
        --emit-c "$OUT/seed3.c" --emit-only
fi

# Repo .zp sources check under seed2. Imports resolve cwd-relative
# (declared divergence), so a root failure that is import_not_found
# is retried from the file's directory and counted separately.
ROOT_OK=0; DIR_OK=0; CHECK_FAIL=0
for f in bootstrap/b1/*.zp bootstrap/b2/*.zp bootstrap/b3/*.zp bootstrap/b4/*.zp; do
    if "$SEED2" check "$f" >"$OUT/logs/check-repo.log" 2>&1; then
        ROOT_OK=$((ROOT_OK+1))
    elif grep -Fq "import_not_found:" "$OUT/logs/check-repo.log" \
         && (cd "$(dirname "$f")" && "$SEED2" check "$(basename "$f")" >/dev/null 2>&1); then
        DIR_OK=$((DIR_OK+1)); note "note $f checks only from its directory (cwd-relative imports)"
    else
        CHECK_FAIL=$((CHECK_FAIL+1)); bad "seed2 check $f"
    fi
done
[ "$CHECK_FAIL" -eq 0 ] && ok "repo bootstrap .zp check: $ROOT_OK root + $DIR_OK dir-relative, 0 fail"

# CLI gap ratchet
while IFS="$(printf '\t')" read -r cmd area batch; do
    case "$cmd" in ''|'#'*) continue ;; esac
    "$SEED2" "$cmd" >"$OUT/logs/gap-$cmd.log" 2>&1; rc=$?
    if [ "$rc" -eq 2 ] && grep -Fq "unknown_command:$cmd" "$OUT/logs/gap-$cmd.log"; then
        ok "gap still open: $cmd ($area, batch $batch)"
    else
        bad "gap $cmd no longer unknown (rc=$rc): remove its $GAPS row only with parity tests in the same batch"
    fi
done < "$GAPS"

cat > "$OUT/evidence.json" <<EOF
{
  "schema": "zepa.seed2_repo_gates_evidence",
  "schema_version": 1,
  "git_head": "$(git rev-parse HEAD 2>/dev/null || echo unknown)",
  "platform": "$(uname -s)-$(uname -m)",
  "seed2_bin": "$SEED2",
  "checks_passed": $PASS,
  "checks_failed": $FAIL,
  "repo_zp_check_root": $ROOT_OK,
  "repo_zp_check_dir_relative": $DIR_OK,
  "cli_gaps_open": $GAP_COUNT,
  "full_seed_emit": ${ZEPA_F8_FULL:-0},
  "scope": "repo acceptance on self-built seed2; shipped Rust CLI parity not proven while cli_gaps_open > 0",
  "self_hosted_flip": false
}
EOF
note "evidence: $OUT/evidence.json (pass=$PASS fail=$FAIL gaps=$GAP_COUNT)"
[ "$FAIL" -eq 0 ] || exit 1
exit 0
