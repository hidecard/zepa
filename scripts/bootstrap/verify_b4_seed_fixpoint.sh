#!/usr/bin/env bash
# M5 seed fixpoint gate: compiler-builds-itself equivalence evidence.
#
#   seed1  = Zepa-produced seed binary (ZEPA_SEED1_BIN, else produced
#            here by host/zepa-bootstrap/produce_zepa_seed.py, which
#            is Python-host bootstrap -- seed1 provenance is recorded
#            in the evidence file and is NOT itself self-host proof)
#   seed2  = seed1 build bootstrap/b4/seed_main.zp  (owned lowering
#            + owned c_backend.zp emit + process_run cc link; no
#            Python, no Rust in this step)
#   seed3  = seed2 build bootstrap/b4/seed_main.zp  (same, seed2 only)
#   PASS   = seed2.c and seed3.c byte-identical AND seed2/seed3 both
#            pass the direct acceptance smoke below.
#
# Binary byte-identity is reported but NOT required: seed build has
# no reproducibility normalization (build-id / LC_UUID / PE checksum,
# declared in seed_entry.zp), so emitted-C identity is the fixpoint
# criterion and binary identity is platform-dependent evidence.
#
# Scope honesty: this proves the seed compiler chain rebuilds
# itself. It does not prove the shipped Rust CLI (project/registry/
# LSP/new/add/publish/http_serve) is Zepa-owned, so a PASS here is
# necessary but not sufficient for self_hosted=true; see
# docs/SELF_HOSTING_FIXPOINT_EN.md for the full flip criteria.
#
# Exit: 0 pass, 1 regression/mismatch, 3 blocked (missing seed/cc).
# Env: ZEPA_SEED1_BIN, ZEPA_CC, ZEPA_FIXPOINT_OUT (evidence dir,
# default mktemp), ZEPA_FIXPOINT_KEEP=1 to keep a mktemp dir.
set -uo pipefail
ROOT_DIR=$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)
cd "$ROOT_DIR"
export ZEPA_PROCESS_TIMEOUT_MS="${ZEPA_PROCESS_TIMEOUT_MS:-120000}"

OUT="${ZEPA_FIXPOINT_OUT:-}"
if [ -z "$OUT" ]; then
    OUT=$(mktemp -d "${TMPDIR:-/tmp}/zepa-seed-fixpoint.XXXXXX") || exit 3
fi
mkdir -p "$OUT/fixtures" "$OUT/logs" || exit 3
EVIDENCE="$OUT/evidence.json"
EXE=""
case "$(uname -s 2>/dev/null || echo unknown)" in
    MINGW*|MSYS*|CYGWIN*) EXE=".exe" ;;
esac

CC_BIN="${ZEPA_CC:-cc}"
# Evidence is written on EVERY exit path, not only on PASS: a failed
# or blocked gate must still leave evidence.json (status + reason)
# for the CI artifact upload, instead of a missing-file warning that
# hides which stage failed. The PASS path below overwrites this
# with the full hash evidence.
write_evidence() { # $1 status, $2 reason
    local reason="$2"
    reason=${reason//\\/\\\\}
    reason=${reason//\"/\\\"}
    cat > "$EVIDENCE" <<EOF
{
  "schema": "zepa.seed_fixpoint_evidence",
  "schema_version": 1,
  "status": "$1",
  "reason": "$reason",
  "git_head": "$(git rev-parse HEAD 2>/dev/null || echo unknown)",
  "platform": "$(uname -s 2>/dev/null || echo unknown)-$(uname -m 2>/dev/null || echo unknown)",
  "cc": "$CC_BIN",
  "seed1_provenance": "${SEED1_PROVENANCE:-unknown}",
  "self_hosted_flip": false
}
EOF
    cat "$EVIDENCE"
}
fail() { echo "FAIL: $1"; write_evidence fail "$1"; echo "evidence dir: $OUT"; exit 1; }
blocked() { echo "BLOCKED: $1"; write_evidence blocked "$1"; echo "evidence dir: $OUT"; exit 3; }
sha256_of() {
    if command -v sha256sum >/dev/null 2>&1; then sha256sum "$1" | cut -d' ' -f1;
    elif command -v shasum >/dev/null 2>&1; then shasum -a 256 "$1" | cut -d' ' -f1;
    else echo "unavailable"; fi
}
run_logged() { # $1 label, rest: command; returns command rc
    local label="$1"; shift
    echo "+ $label: $*"
    "$@" >"$OUT/logs/$label.log" 2>&1
    local rc=$?
    echo "  rc=$rc log=$OUT/logs/$label.log"
    if [ $rc -ne 0 ]; then
        # Surface the failure in the CI step log itself; the log
        # files are also uploaded as artifacts, but the step log is
        # what a reader sees first.
        echo "--- tail -n 50 $OUT/logs/$label.log ---"
        tail -n 50 "$OUT/logs/$label.log" 2>/dev/null || true
        echo "--- end tail $label ---"
    fi
    return $rc
}

command -v "$CC_BIN" >/dev/null 2>&1 || [ -x "$CC_BIN" ] \
    || blocked "no C compiler '$CC_BIN' (set ZEPA_CC)"

SEED1="${ZEPA_SEED1_BIN:-}"
SEED1_PROVENANCE="env:ZEPA_SEED1_BIN"
if [ -z "$SEED1" ]; then
    command -v python3 >/dev/null 2>&1 \
        || blocked "no ZEPA_SEED1_BIN and no python3 to produce seed1"
    run_logged produce-seed1 python3 host/zepa-bootstrap/produce_zepa_seed.py \
        bootstrap/b4/seed_main.zp "$OUT/seed1" \
        || fail "produce_zepa_seed.py failed (see log)"
    # produce script lays out <out>/zepa[.exe] or <out> itself; find it.
    for cand in "$OUT/seed1/zepa$EXE" "$OUT/seed1/zepa" "$OUT/seed1$EXE" "$OUT/seed1"; do
        if [ -f "$cand" ] && [ -x "$cand" ]; then SEED1="$cand"; break; fi
    done
    SEED1_PROVENANCE="python-host:produce_zepa_seed.py"
fi
[ -n "$SEED1" ] && [ -x "$SEED1" ] || blocked "seed1 binary not executable: '${SEED1:-none}'"
case "$SEED1" in /*) ;; *) SEED1="$ROOT_DIR/$SEED1" ;; esac

run_logged seed1-version "$SEED1" --version || fail "seed1 --version"
run_logged seed1-doctor "$SEED1" doctor || fail "seed1 doctor"

# Acceptance smoke run identically on seed2 and seed3.
printf 'say 6 * 7\n' > "$OUT/fixtures/hello.zp"
printf 'fn broken(:\n' > "$OUT/fixtures/bad.zp"
printf 'say 1\nassert(1 == 1)\n' > "$OUT/fixtures/pass_test.zp"
acceptance() { # $1 label, $2 binary
    local label="$1" bin="$2" rc
    run_logged "$label-help" "$bin" --help || return 1
    grep -Fq "zepa build" "$OUT/logs/$label-help.log" || return 1
    run_logged "$label-version" "$bin" --version || return 1
    run_logged "$label-doctor" "$bin" doctor || return 1
    run_logged "$label-check-good" "$bin" check "$OUT/fixtures/hello.zp" || return 1
    run_logged "$label-check-bad" "$bin" check "$OUT/fixtures/bad.zp"; rc=$?
    [ "$rc" -ne 0 ] || return 1
    run_logged "$label-run-hello" "$bin" run "$OUT/fixtures/hello.zp" || return 1
    grep -Fxq "42" "$OUT/logs/$label-run-hello.log" || return 1
    run_logged "$label-test" "$bin" test "$OUT/fixtures/pass_test.zp" || return 1
    run_logged "$label-check-seed-main" "$bin" check bootstrap/b4/seed_main.zp || return 1
    return 0
}

build_seed() { # $1 label, $2 builder binary, $3 out.c, $4 out exe
    run_logged "$1" "$2" build bootstrap/b4/seed_main.zp \
        --emit-c "$3" -o "$4" --cc "$CC_BIN"
}

build_seed emit-seed2 "$SEED1" "$OUT/seed2.c" "$OUT/seed2$EXE" \
    || fail "seed1 build seed_main.zp (stage2)"
[ -s "$OUT/seed2.c" ] && [ -x "$OUT/seed2$EXE" ] || fail "seed2 artifacts missing"
acceptance seed2 "$OUT/seed2$EXE" || fail "seed2 acceptance smoke"

build_seed emit-seed3 "$OUT/seed2$EXE" "$OUT/seed3.c" "$OUT/seed3$EXE" \
    || fail "seed2 build seed_main.zp (stage3)"
[ -s "$OUT/seed3.c" ] && [ -x "$OUT/seed3$EXE" ] || fail "seed3 artifacts missing"
acceptance seed3 "$OUT/seed3$EXE" || fail "seed3 acceptance smoke"

C_IDENTICAL=false
if cmp -s "$OUT/seed2.c" "$OUT/seed3.c"; then C_IDENTICAL=true; fi
BIN_IDENTICAL=false
if cmp -s "$OUT/seed2$EXE" "$OUT/seed3$EXE"; then BIN_IDENTICAL=true; fi
GIT_HEAD=$(git rev-parse HEAD 2>/dev/null || echo unknown)
FIXPOINT_STATUS=pass
[ "$C_IDENTICAL" = true ] || FIXPOINT_STATUS=fail
cat > "$EVIDENCE" <<EOF
{
  "schema": "zepa.seed_fixpoint_evidence",
  "schema_version": 1,
  "status": "$FIXPOINT_STATUS",
  "git_head": "$GIT_HEAD",
  "platform": "$(uname -s 2>/dev/null || echo unknown)-$(uname -m 2>/dev/null || echo unknown)",
  "cc": "$CC_BIN",
  "seed1_provenance": "$SEED1_PROVENANCE",
  "seed1_sha256": "$(sha256_of "$SEED1")",
  "seed2_c_sha256": "$(sha256_of "$OUT/seed2.c")",
  "seed3_c_sha256": "$(sha256_of "$OUT/seed3.c")",
  "seed2_bin_sha256": "$(sha256_of "$OUT/seed2$EXE")",
  "seed3_bin_sha256": "$(sha256_of "$OUT/seed3$EXE")",
  "emitted_c_byte_identical": $C_IDENTICAL,
  "binary_byte_identical": $BIN_IDENTICAL,
  "acceptance": "seed2+seed3 direct smoke (help/version/doctor/check/run/test/check seed_main)",
  "scope": "seed compiler chain rebuilds itself; shipped Rust CLI ownership not proven",
  "self_hosted_flip": false
}
EOF
cat "$EVIDENCE"
[ "$C_IDENTICAL" = true ] || { echo "FAIL: seed2.c != seed3.c (no emitted-C fixpoint)"; echo "evidence dir: $OUT"; exit 1; }
echo "PASS: seed fixpoint (seed2.c == seed3.c byte-identical; binary identical: $BIN_IDENTICAL)"
echo "evidence: $EVIDENCE"
exit 0
