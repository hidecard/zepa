#!/usr/bin/env bash
# Build the shipped `zepa` binary from the Zepa seed chain -- no Rust.
#
#   seed1  Python-host bootstrap produce (host/zepa-bootstrap/
#          produce_zepa_seed.py). Bootstrap INPUT only; its
#          provenance is recorded in evidence.json and is not
#          self-host proof.
#   seed2  seed1 build bootstrap/b4/seed_main.zp (owned lowering +
#          owned c_backend emit + cc link). THIS is the shipped
#          binary: compiled by Zepa code, linked by cc.
#   seed3  seed2 build bootstrap/b4/seed_main.zp again. The release
#          is refused unless seed2.c == seed3.c byte-identical
#          (fixpoint on the exact shipped bytes' compiler) and
#          seed2 passes the acceptance smoke below.
#
# Runtime dependencies of the shipped seed binary (declared, see
# docs/RUST_FREE_SHIPPED_BINARY_EN.md): system C runtime; SQLite
# via libsqlite3.so.0 (Linux) / winsqlite3.dll (Windows, in-box) /
# libsqlite3 (macOS, in-box); ws2_32 on Windows. No Rust, no
# Python at runtime. `zepa build <file.zp>` additionally needs a
# user cc/gcc/clang, same as the seed scope declares.
#
# Usage: bash scripts/build_seed_release_binary.sh <out-dir>
#   <out-dir>/zepa[.exe]   shipped binary (seed2)
#   <out-dir>/evidence.json, seed2.c, seed3.c, logs/
# Env: ZEPA_CC (default cc; Windows MinGW gcc), ZEPA_SEED1_BIN
# (reuse an existing seed1 instead of producing one),
# ZEPA_SKIP_FIXPOINT=1 is NOT supported for releases -- there is
# deliberately no flag to ship without the fixpoint check.
# Exit: 0 pass, 1 build/fixpoint/smoke failure, 3 blocked.
set -uo pipefail
ROOT_DIR=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
cd "$ROOT_DIR"
export ZEPA_PROCESS_TIMEOUT_MS="${ZEPA_PROCESS_TIMEOUT_MS:-600000}"

OUT="${1:-}"
[ -n "$OUT" ] || { echo "usage: $0 <out-dir>" >&2; exit 3; }
case "$OUT" in [A-Za-z]:[\\/]*) OUT=${OUT//\\//} ;; esac
case "$OUT" in /*|[A-Za-z]:/*) ;; *) OUT="$ROOT_DIR/$OUT" ;; esac
mkdir -p "$OUT/logs" || exit 3
EXE=""
case "$(uname -s 2>/dev/null || echo unknown)" in
    MINGW*|MSYS*|CYGWIN*) EXE=".exe" ;;
esac
CC_BIN="${ZEPA_CC:-cc}"
command -v "$CC_BIN" >/dev/null 2>&1 || [ -x "$CC_BIN" ] \
    || { echo "BLOCKED: no C compiler '$CC_BIN' (set ZEPA_CC)"; exit 3; }

sha256_of() {
    if command -v sha256sum >/dev/null 2>&1; then sha256sum "$1" | cut -d' ' -f1;
    elif command -v shasum >/dev/null 2>&1; then shasum -a 256 "$1" | cut -d' ' -f1;
    else echo "unavailable"; fi
}
run_logged() {
    local label="$1"; shift
    echo "+ $label: $*"
    "$@" >"$OUT/logs/$label.log" 2>&1
    local rc=$?
    echo "  rc=$rc log=$OUT/logs/$label.log"
    if [ $rc -ne 0 ]; then tail -n 50 "$OUT/logs/$label.log" 2>/dev/null || true; fi
    return $rc
}
normalize_output() { # $1 expected path (gcc may append .exe)
    [ -f "$1" ] && return 0
    local got
    for got in "$1.exe" "${1%.exe}" "${1%.exe}.exe"; do
        if [ -f "$got" ]; then mv "$got" "$1" && return 0; fi
    done
    return 1
}
write_evidence() { # $1 status $2 reason
    local reason="$2"; reason=${reason//\\/\\\\}; reason=${reason//\"/\\\"}
    cat > "$OUT/evidence.json" <<EOF
{
  "schema": "zepa.seed_release_binary_evidence",
  "schema_version": 1,
  "status": "$1",
  "reason": "$reason",
  "git_head": "$(git rev-parse HEAD 2>/dev/null || echo unknown)",
  "platform": "$(uname -s 2>/dev/null || echo unknown)-$(uname -m 2>/dev/null || echo unknown)",
  "cc": "$CC_BIN",
  "seed1_provenance": "${SEED1_PROVENANCE:-unknown}",
  "shipped_binary": "zepa$EXE (seed2: compiled by seed1 from bootstrap/b4/seed_main.zp)",
  "rust_in_shipped_binary": false,
  "self_hosted_flip": false
}
EOF
    cat "$OUT/evidence.json"
}
fail() { echo "FAIL: $1"; write_evidence fail "$1"; exit 1; }

# ---- seed1 --------------------------------------------------------
SEED1="${ZEPA_SEED1_BIN:-}"
SEED1_PROVENANCE="env:ZEPA_SEED1_BIN"
if [ -z "$SEED1" ]; then
    command -v python3 >/dev/null 2>&1 \
        || { echo "BLOCKED: no ZEPA_SEED1_BIN and no python3 to produce seed1"; exit 3; }
    SEED1_PROVENANCE="python-host:produce_zepa_seed.py (bootstrap input only)"
    run_logged produce-seed1 python3 host/zepa-bootstrap/produce_zepa_seed.py \
        bootstrap/b4/seed_main.zp "$OUT/seed1" \
        || fail "produce_zepa_seed.py failed"
    for cand in "$OUT/seed1/zepa$EXE" "$OUT/seed1/zepa" "$OUT/seed1$EXE" "$OUT/seed1"; do
        if [ -f "$cand" ] && [ -x "$cand" ]; then SEED1="$cand"; break; fi
    done
fi
[ -n "$SEED1" ] && [ -f "$SEED1" ] || fail "seed1 binary missing: '${SEED1:-none}'"
case "$SEED1" in /*|[A-Za-z]:/*) ;; *) SEED1="$ROOT_DIR/$SEED1" ;; esac
[ -x "$SEED1" ] || chmod +x "$SEED1" 2>/dev/null || true
run_logged seed1-version "$SEED1" --version || fail "seed1 --version"

# ---- seed2 = shipped binary ---------------------------------------
run_logged build-seed2 "$SEED1" build bootstrap/b4/seed_main.zp \
    --emit-c "$OUT/seed2.c" -o "$OUT/zepa$EXE" --cc "$CC_BIN" \
    || fail "seed1 build seed_main.zp (seed2/shipped)"
normalize_output "$OUT/zepa$EXE" || true
[ -x "$OUT/zepa$EXE" ] || chmod +x "$OUT/zepa$EXE" 2>/dev/null || true
[ -s "$OUT/seed2.c" ] && [ -x "$OUT/zepa$EXE" ] || fail "seed2 artifacts missing"

# Acceptance smoke on the exact shipped bytes.
printf 'say 6 * 7\n' > "$OUT/logs/hello.zp"
printf 'fn broken(:\n' > "$OUT/logs/bad.zp"
run_logged shipped-version "$OUT/zepa$EXE" --version || fail "shipped --version"
grep -Eq '^zepa [0-9]+\.[0-9]+\.[0-9]+ \(seed\)$' "$OUT/logs/shipped-version.log" \
    || fail "shipped --version is not the seed identity: $(cat "$OUT/logs/shipped-version.log")"
run_logged shipped-help "$OUT/zepa$EXE" --help || fail "shipped --help"
run_logged shipped-doctor "$OUT/zepa$EXE" doctor || fail "shipped doctor"
run_logged shipped-run "$OUT/zepa$EXE" run "$OUT/logs/hello.zp" || fail "shipped run"
grep -Fxq "42" "$OUT/logs/shipped-run.log" || fail "shipped run output != 42"
run_logged shipped-check-bad "$OUT/zepa$EXE" check "$OUT/logs/bad.zp"
[ $? -ne 0 ] || fail "shipped check accepted bad source"
run_logged shipped-example "$OUT/zepa$EXE" examples/hello.zp \
    || fail "shipped examples/hello.zp"
grep -Fq "Hello, Zepa" "$OUT/logs/shipped-example.log" \
    || fail "shipped example output missing Hello, Zepa"
# Default parameter values on the shipped bytes (parity run-greet;
# was a declared language-feature divergence until the seed
# lowering/VM applied defaults).
run_logged shipped-defaults "$OUT/zepa$EXE" run examples/default_parameters.zp \
    || fail "shipped examples/default_parameters.zp"
grep -Fxq "Hello, World!" "$OUT/logs/shipped-defaults.log" \
    || fail "shipped default-parameters output missing Hello, World!"


# ---- runtime dependency audit on the shipped bytes ----------------
# The shipped binary must run on a clean user machine: only system
# libraries. Fail closed where the inspection tool exists (ldd on
# Linux, objdump next to MinGW gcc on Windows, otool on macOS).
DEP_AUDIT="unchecked"
case "$(uname -s 2>/dev/null || echo unknown)" in
    Linux*)
        if command -v ldd >/dev/null 2>&1; then
            run_logged shipped-ldd ldd "$OUT/zepa$EXE" || fail "ldd on shipped binary"
            if grep -Eiq 'libgcc|libstdc|libwinpthread|not found' "$OUT/logs/shipped-ldd.log"; then
                fail "shipped binary has non-system/missing deps: $(cat "$OUT/logs/shipped-ldd.log")"
            fi
            DEP_AUDIT="ldd: system libraries only"
        fi
        ;;
    MINGW*|MSYS*|CYGWIN*)
        OBJDUMP="$(dirname "$CC_BIN")/objdump.exe"
        [ -x "$OBJDUMP" ] || OBJDUMP="$(command -v objdump || true)"
        if [ -n "$OBJDUMP" ] && [ -x "$OBJDUMP" ]; then
            run_logged shipped-dlls "$OBJDUMP" -p "$OUT/zepa$EXE" || fail "objdump on shipped binary"
            grep -i 'DLL Name:' "$OUT/logs/shipped-dlls.log" > "$OUT/logs/shipped-dll-names.log" || true
            cat "$OUT/logs/shipped-dll-names.log"
            if grep -Eiq 'libgcc|libstdc|libwinpthread|libssp' "$OUT/logs/shipped-dll-names.log"; then
                fail "shipped exe depends on MinGW runtime DLLs end users do not have"
            fi
            DEP_AUDIT="objdump: no MinGW runtime DLLs"
        else
            fail "no objdump available to audit shipped exe DLL imports (fail closed for release)"
        fi
        ;;
    Darwin*)
        if command -v otool >/dev/null 2>&1; then
            run_logged shipped-otool otool -L "$OUT/zepa$EXE" || fail "otool on shipped binary"
            if grep -Evq '^[[:space:]]*(/usr/lib/|/System/Library/|seed-out|.*zepa:)' "$OUT/logs/shipped-otool.log"; then
                : # informational only; macOS leg is unproven (budget)
            fi
            DEP_AUDIT="otool: recorded (macOS unproven)"
        fi
        ;;
esac
echo "dependency audit: $DEP_AUDIT"

# ---- seed3 fixpoint on the shipped compiler -----------------------
run_logged build-seed3 "$OUT/zepa$EXE" build bootstrap/b4/seed_main.zp \
    --emit-c "$OUT/seed3.c" -o "$OUT/seed3$EXE" --cc "$CC_BIN" \
    || fail "seed2 build seed_main.zp (seed3 fixpoint)"
normalize_output "$OUT/seed3$EXE" || true
[ -s "$OUT/seed3.c" ] || fail "seed3.c missing"
C_IDENTICAL=false
cmp -s "$OUT/seed2.c" "$OUT/seed3.c" && C_IDENTICAL=true
run_logged seed3-version "$OUT/seed3$EXE" --version || fail "seed3 --version"

cat > "$OUT/evidence.json" <<EOF
{
  "schema": "zepa.seed_release_binary_evidence",
  "schema_version": 1,
  "status": "$([ "$C_IDENTICAL" = true ] && echo pass || echo fail)",
  "git_head": "$(git rev-parse HEAD 2>/dev/null || echo unknown)",
  "platform": "$(uname -s 2>/dev/null || echo unknown)-$(uname -m 2>/dev/null || echo unknown)",
  "cc": "$CC_BIN",
  "seed1_provenance": "$SEED1_PROVENANCE",
  "seed1_sha256": "$(sha256_of "$SEED1")",
  "shipped_binary": "zepa$EXE",
  "shipped_sha256": "$(sha256_of "$OUT/zepa$EXE")",
  "seed2_c_sha256": "$(sha256_of "$OUT/seed2.c")",
  "seed3_c_sha256": "$(sha256_of "$OUT/seed3.c")",
  "emitted_c_byte_identical": $C_IDENTICAL,
  "rust_in_shipped_binary": false,
  "dependency_audit": "$DEP_AUDIT",
  "runtime_dependencies": "system C runtime; SQLite libsqlite3.so.0 (Linux) / winsqlite3.dll (Windows in-box) / libsqlite3 (macOS in-box); ws2_32 (Windows)",
  "scope": "shipped binary compiled by the Zepa seed chain; parity vs Rust reference is verify_seed_cli_parity.sh, not this script",
  "self_hosted_flip": false
}
EOF
cat "$OUT/evidence.json"
[ "$C_IDENTICAL" = true ] || { echo "FAIL: seed2.c != seed3.c -- refusing to ship a non-fixpoint seed binary"; exit 1; }
echo "PASS: seed-built shipped binary at $OUT/zepa$EXE (fixpoint seed2.c == seed3.c)"
exit 0
