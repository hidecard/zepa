#!/usr/bin/env bash
# Seed-built CLI parity gate: Rust reference vs seed-built `zepa`.
#
# This is the gate that must pass before a release may ship the
# seed-built binary instead of the Rust reference build (see
# docs/RUST_FREE_SHIPPED_BINARY_EN.md). Every case runs BOTH
# binaries in its own fresh sandbox copy of the same fixture tree
# and compares exit code, stdout, stderr, and the resulting file
# tree (paths + contents, binary files hashed). A difference is a
# failure unless the case id is declared in
# bootstrap/contracts/CLI_PARITY_DIVERGENCES.tsv with a class and
# reason. The ratchet only shrinks: a declared case that starts
# matching FAILS this gate until its row is deleted in the same
# batch, and a row naming no case fails too.
#
# Normalization is identity only, never semantics:
#   - sandbox absolute path -> <sandbox> (both / and \ forms)
#   - binary path -> <zepa>
#   - "zepa X.Y.Z (native)" / "zepa X.Y.Z (seed)" -> "zepa X.Y.Z"
#   - JSON "scope":"seed_frontend" field and the matching
#     "(seed frontend)" text suffix are dropped:
#     scope is a provenance label, not behaviour. Doctor/help are
#     NOT normalized this way; their content genuinely differs and
#     they are declared divergences.
#   - CRLF -> LF (Windows seed vs reference line endings)
# Anything else that differs must be fixed or declared.
#
# Env: ZEPA_REF_BIN (Rust reference, required), ZEPA_SEED_BIN
# (seed-built candidate, required), ZEPA_PARITY_OUT (evidence dir,
# default mktemp), ZEPA_CC (for build-file case, default cc),
# ZEPA_PARITY_TIMEOUT (per-case seconds, default 120).
# Exit: 0 pass, 1 undeclared/stale divergence, 3 blocked.
set -uo pipefail
ROOT_DIR=$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd) || exit 3
cd "$ROOT_DIR" || { echo "BLOCKED: cannot cd to repo root $ROOT_DIR"; exit 3; }
export ZEPA_PROCESS_TIMEOUT_MS="${ZEPA_PROCESS_TIMEOUT_MS:-600000}"

REF="${ZEPA_REF_BIN:-}"
SEED="${ZEPA_SEED_BIN:-}"
# Absolute path: the contract must be found from the repo root this
# script lives in, never from the caller's cwd (CI #1469 ran the
# gate with the TSV absent from the checkout and every declared
# divergence surfaced as undeclared / 0 declared).
DIVERGENCES_REL="bootstrap/contracts/CLI_PARITY_DIVERGENCES.tsv"
DIVERGENCES="$ROOT_DIR/$DIVERGENCES_REL"
[ -n "$REF" ] && [ -x "$REF" ] || { echo "BLOCKED: set ZEPA_REF_BIN to the Rust reference binary"; exit 3; }
[ -n "$SEED" ] && [ -x "$SEED" ] || { echo "BLOCKED: set ZEPA_SEED_BIN to the seed-built binary"; exit 3; }
if [ ! -f "$DIVERGENCES" ]; then
    echo "FAIL: missing $DIVERGENCES_REL (looked in $ROOT_DIR)"
    echo "bootstrap/contracts/ contains:"
    ls -la "$ROOT_DIR/bootstrap/contracts" 2>&1 | head -n 30
    exit 1
fi
case "$REF" in /*|[A-Za-z]:/*) ;; *) REF="$ROOT_DIR/$REF" ;; esac
case "$SEED" in /*|[A-Za-z]:/*) ;; *) SEED="$ROOT_DIR/$SEED" ;; esac
CC_BIN="${ZEPA_CC:-cc}"
TIMEOUT_S="${ZEPA_PARITY_TIMEOUT:-120}"

OUT="${ZEPA_PARITY_OUT:-}"
[ -n "$OUT" ] || OUT=$(mktemp -d "${TMPDIR:-/tmp}/zepa-seed-parity.XXXXXX") || exit 3
case "$OUT" in [A-Za-z]:[\\/]*) OUT=${OUT//\\//} ;; esac
mkdir -p "$OUT/cases" || exit 3
# Canonicalize OUT to an absolute path before anything derives
# from it (FIX/DECLARED/SEEN/RESULTS/case dirs). CI passes a
# RELATIVE ZEPA_PARITY_OUT (ci.yml target/seed-parity-<target>,
# release.yml parity-out); run_one cd's into the sandbox work dir
# and then redirects to "$dir/stdout", which resolved relative to
# the work dir, so the redirect failed, NEITHER binary ran, both
# sides compared empty with rc=1, every case "matched", and the
# gate reported 39 match / 0 declared / 34 failed (all declared
# rows stale) despite loading 34 declared rows (CI #1473). A
# local absolute ZEPA_PARITY_OUT masked it. pwd in Git Bash gives
# the POSIX form (/d/a/...), which bash redirects handle; the
# Windows drive-letter spellings a binary may print are folded
# back in normalize() below.
OUT=$(cd "$OUT" && pwd) || { echo "BLOCKED: cannot resolve ZEPA_PARITY_OUT to an absolute path"; exit 3; }
case "$OUT" in
    /*|[A-Za-z]:/*) ;;
    *) echo "BLOCKED: ZEPA_PARITY_OUT did not resolve to an absolute path: $OUT"; exit 3 ;;
esac

# ---- fixture tree (copied fresh per case per binary) -------------
FIX="$OUT/fixture"
mkdir -p "$FIX/proj" "$FIX/tests"
printf 'say 6 * 7\n' > "$FIX/hello.zp"
printf 'fn greet(name: text = "World") -> text:\n    return "Hello, " + name\nsay greet()\nsay greet("Zepa")\n' > "$FIX/greet.zp"
printf 'fn broken(:\n' > "$FIX/bad.zp"
printf 'let x: number = "text"\nsay x\n' > "$FIX/typebad.zp"
printf 'say argv()\n' > "$FIX/argv.zp"
printf 'let parsed = url_parse("https://example.com:8443/api?q=zap")\nsay parsed["scheme"]\nsay parsed["host"]\n' > "$FIX/builtins.zp"
printf 'let x = 1   \n\tsay x' > "$FIX/unformatted.zp"
printf 'assert(1 == 1)\nsay "t1"\n' > "$FIX/tests/a_test.zp"
printf 'assert(1 == 2, "boom")\n' > "$FIX/tests/b_test.zp"
printf '[package]\nname = "parity-proj"\nversion = "0.1.0"\nmain = "main.zp"\n\n[dependencies]\n' > "$FIX/proj/zepa.toml"
printf 'say "proj main"\n' > "$FIX/proj/main.zp"
printf 'say "proj main"\n' > "$FIX/proj/src_main.zp"

# ---- declared divergences ----------------------------------------
# Parse defensively: strip a UTF-8 BOM and CR (Windows checkout),
# require id<TAB>class<TAB>reason per row, and refuse to run with
# 0 declared rows -- an empty, comment-only, or tab-collapsed TSV
# must fail here with its own diagnostic, not as dozens of
# "undeclared divergence" case failures (CI #1469: 0 declared).
DECLARED="$OUT/declared.txt"
: > "$DECLARED"
DECLARED_ROWS=0
while IFS= read -r line || [ -n "$line" ]; do
    line=${line%$'\r'}
    line=${line#$'\xef\xbb\xbf'}
    case "$line" in ''|'#'*) continue ;; esac
    case "$line" in
        *$'\t'*$'\t'*) ;;
        *) echo "FAIL: malformed row in $DIVERGENCES_REL (want id<TAB>class<TAB>reason): $line"; exit 1 ;;
    esac
    printf '%s\n' "${line%%$'\t'*}" >> "$DECLARED"
    DECLARED_ROWS=$((DECLARED_ROWS+1))
done < "$DIVERGENCES"
if [ "$DECLARED_ROWS" -eq 0 ]; then
    echo "FAIL: 0 declared rows parsed from $DIVERGENCES_REL -- contract is empty, comment-only, or not tab-separated"
    head -n 20 "$DIVERGENCES"
    exit 1
fi
echo "declared divergences: $DECLARED_ROWS rows from $DIVERGENCES_REL"
is_declared() { grep -Fxq "$1" "$DECLARED"; }

PASS=0; DECLARED_HIT=0; FAIL=0; SEEN="$OUT/seen.txt"; : > "$SEEN"
RESULTS="$OUT/results.tsv"
printf 'case\tresult\tdetail\n' > "$RESULTS"

normalize() { # $1 file, $2 sandbox, $3 binary
    # Identity-only normalization (see header). sed with | delimiter;
    # sandbox/binary escaped for regex + replacement.
    local esc_sandbox esc_bin esc_sandbox_bs
    esc_sandbox=$(printf '%s' "$2" | sed 's/[][\.*^$/|]/\\&/g')
    esc_sandbox_bs=$(printf '%s' "$2" | tr '/' '\\' | sed 's/[][\.*^$/|]/\\&/g')
    esc_bin=$(printf '%s' "$3" | sed 's/[][\.*^$/|]/\\&/g')
    local sed_args=(
        -e "s|$esc_sandbox|<sandbox>|g"
        -e "s|$esc_sandbox_bs|<sandbox>|g"
        -e "s|$esc_bin|<zepa>|g"
        -e 's|zepa \([0-9][0-9.]*\) (native)|zepa \1|g'
        -e 's|zepa \([0-9][0-9.]*\) (seed)|zepa \1|g'
        -e 's|,"scope":"seed_frontend"||g'
        -e 's|"scope":"seed_frontend",||g'
        -e 's| (seed frontend)||g'
    )
    # Git Bash pwd spells the sandbox /d/a/... while a Windows
    # binary prints D:\a\... or D:/a/...; fold those identity
    # spellings too (OUT is absolute since CI #1473).
    case "$2" in
        /[A-Za-z]/*)
            # Drive letter may print upper or lower case.
            local drive win_sandbox esc_win esc_win_bs
            for drive in "$(printf '%s' "${2:1:1}" | tr '[:lower:]' '[:upper:]')" \
                         "$(printf '%s' "${2:1:1}" | tr '[:upper:]' '[:lower:]')"; do
                win_sandbox="$drive:/${2:3}"
                esc_win=$(printf '%s' "$win_sandbox" | sed 's/[][\.*^$/|]/\\&/g')
                esc_win_bs=$(printf '%s' "$win_sandbox" | tr '/' '\\' | sed 's/[][\.*^$/|]/\\&/g')
                sed_args+=(-e "s|$esc_win|<sandbox>|g" -e "s|$esc_win_bs|<sandbox>|g")
            done
            ;;
    esac
    tr -d '\r' < "$1" | sed "${sed_args[@]}"
}

tree_manifest() { # $1 dir -> sorted "path sha256" lines (relative)
    (cd "$1" && find . -type f | LC_ALL=C sort | while IFS= read -r f; do
        if command -v sha256sum >/dev/null 2>&1; then h=$(sha256sum "$f" | cut -d' ' -f1);
        elif command -v shasum >/dev/null 2>&1; then h=$(shasum -a 256 "$f" | cut -d' ' -f1);
        else h="unavailable"; fi
        printf '%s %s\n' "$f" "$h"
    done)
}

run_one() { # $1 label(ref|seed) $2 binary $3 case-dir; rest: args (stdin from $CASE_STDIN if set)
    local label="$1" bin="$2" dir="$3"; shift 3
    mkdir -p "$dir/work"
    cp -R "$FIX/." "$dir/work/"
    local rc=0
    if [ -n "${CASE_STDIN:-}" ]; then
        (cd "$dir/work" && timeout "$TIMEOUT_S" "$bin" "$@" < "$CASE_STDIN" > "$dir/stdout" 2> "$dir/stderr") || rc=$?
    else
        (cd "$dir/work" && timeout "$TIMEOUT_S" "$bin" "$@" > "$dir/stdout" 2> "$dir/stderr" < /dev/null) || rc=$?
    fi
    echo "$rc" > "$dir/rc"
    # Fail closed: missing capture files mean the redirect (or
    # the harness path setup) failed and the binary may never
    # have run. Comparing two missing outputs reads as a match
    # and silently zeroes the declared count (CI #1473: 34 rows
    # loaded, 0 declared, 34 stale-declared failures).
    if [ ! -f "$dir/stdout" ] || [ ! -f "$dir/stderr" ]; then
        echo "BLOCKED: parity harness captured no $label output in $dir (stdout/stderr missing; binary may not have run)"
        exit 3
    fi
    normalize "$dir/stdout" "$dir/work" "$bin" > "$dir/stdout.norm"
    normalize "$dir/stderr" "$dir/work" "$bin" > "$dir/stderr.norm"
    tree_manifest "$dir/work" > "$dir/tree"
    # Tree contents embed sandbox paths (lockfiles, generated
    # manifests); hash-only manifest cannot normalize those, so
    # also keep a normalized text dump of small text files.
    : > "$dir/tree-text"
    (cd "$dir/work" && find . -type f | LC_ALL=C sort) | while IFS= read -r f; do
        case "$f" in *.zp|*.toml|*.lock|*.json|*.md|*.txt|*.c)
            printf '== %s\n' "$f" >> "$dir/tree-text"
            normalize "$dir/work/$f" "$dir/work" "$bin" >> "$dir/tree-text" || true
            ;;
        esac
    done
}

# case <id> [--stdin-file] -- <args...>
# Args may contain @CC@ (replaced with $CC_BIN).
case_run() {
    local id="$1"; shift
    CASE_STDIN=""
    if [ "${1:-}" = "--stdin" ]; then CASE_STDIN="$2"; shift 2; fi
    [ "${1:-}" = "--" ] && shift
    echo "$id" >> "$SEEN"
    local args=() a
    for a in "$@"; do
        if [ "$a" = "@CC@" ]; then args+=("$CC_BIN"); else args+=("$a"); fi
    done
    local cdir="$OUT/cases/$id"
    mkdir -p "$cdir"
    run_one ref "$REF" "$cdir/ref" "${args[@]}"
    run_one seed "$SEED" "$cdir/seed" "${args[@]}"
    local diffs=""
    cmp -s "$cdir/ref/rc" "$cdir/seed/rc" || diffs="$diffs rc(ref=$(cat "$cdir/ref/rc") seed=$(cat "$cdir/seed/rc"))"
    cmp -s "$cdir/ref/stdout.norm" "$cdir/seed/stdout.norm" || diffs="$diffs stdout"
    cmp -s "$cdir/ref/stderr.norm" "$cdir/seed/stderr.norm" || diffs="$diffs stderr"
    # File tree: path set must match; text contents normalized;
    # binary contents (linked exe, bytecode) hashed in tree file
    # but excluded here -- link output is not byte-reproducible
    # (declared in seed_entry.zp); presence is what parity owns.
    # tree lines are "./path <hash>"; compare sorted paths only:
    awk '{print $1}' "$cdir/ref/tree" | LC_ALL=C sort > "$cdir/ref/paths"
    awk '{print $1}' "$cdir/seed/tree" | LC_ALL=C sort > "$cdir/seed/paths"
    cmp -s "$cdir/ref/paths" "$cdir/seed/paths" || diffs="$diffs tree-paths"
    cmp -s "$cdir/ref/tree-text" "$cdir/seed/tree-text" || diffs="$diffs tree-text"
    if [ -z "$diffs" ]; then
        if is_declared "$id"; then
            FAIL=$((FAIL+1))
            echo "FAIL $id: declared divergence now MATCHES -- delete its row in $DIVERGENCES in this batch"
            printf '%s\tstale-declared\tmatches\n' "$id" >> "$RESULTS"
        else
            PASS=$((PASS+1)); echo "ok   $id"
            printf '%s\tmatch\t\n' "$id" >> "$RESULTS"
        fi
    else
        if is_declared "$id"; then
            DECLARED_HIT=$((DECLARED_HIT+1))
            echo "div  $id (declared):$diffs"
            printf '%s\tdeclared-divergence\t%s\n' "$id" "$diffs" >> "$RESULTS"
        else
            FAIL=$((FAIL+1))
            echo "FAIL $id: undeclared divergence:$diffs (evidence: $cdir)"
            printf '%s\tundeclared-divergence\t%s\n' "$id" "$diffs" >> "$RESULTS"
        fi
    fi
    CASE_STDIN=""
}

# ---- corpus: every command in seed_usage + edges ------------------
case_run no-args --
case_run help -- --help
case_run help-short -- -h
case_run version -- --version
case_run version-short -- -V
case_run unknown -- definitely-not-a-command
case_run run-hello -- run hello.zp
case_run run-bare -- hello.zp
case_run run-greet -- greet.zp
case_run run-argv -- run argv.zp one two
case_run run-builtins -- run builtins.zp
case_run run-bad -- run bad.zp
case_run run-missing -- run nope.zp
case_run run-noarg -- run
case_run check-good -- check hello.zp
case_run check-bad -- check bad.zp
case_run check-typebad -- check typebad.zp
case_run check-json-good -- check --json hello.zp
case_run check-json-bad -- check --json bad.zp
case_run check-proj -- check proj
case_run check-noarg -- check
case_run fmt-check-dirty -- fmt --check unformatted.zp
case_run fmt-check-clean -- fmt --check hello.zp
case_run fmt-write -- fmt unformatted.zp
case_run fmt-json -- fmt --check --json unformatted.zp
case_run lint-good -- lint hello.zp
case_run lint-bad -- lint bad.zp
case_run test-pass -- test tests/a_test.zp
case_run test-fail -- test tests/b_test.zp
case_run test-dir -- test tests
case_run test-json -- test --json tests/a_test.zp tests/b_test.zp
case_run test-noarg -- test
case_run doctor -- doctor
case_run doctor-json -- doctor --json
case_run new-dir -- new fresh-app
case_run new-template -- new fresh-cli --template cli
case_run init-dir -- init fresh-init
case_run lock-proj -- lock proj
case_run update-proj -- update proj
case_run lock-migrate-proj -- lock-migrate proj
case_run install-proj -- install proj
case_run install-locked -- install --locked proj
case_run clean-proj -- clean proj
case_run clean-json -- clean --json proj
case_run build-proj -- build proj
case_run build-proj-locked -- build --locked proj
case_run build-file -- build hello.zp --emit-c hello.c -o hello-exe --cc @CC@
case_run build-emit-only -- build hello.zp --emit-c hello.c --emit-only
case_run add-local -- add somepkg proj --yes --no-install
case_run remove-pkg -- remove somepkg proj
case_run search-offline -- search somepkg --offline
case_run search-json -- search somepkg --json --offline
case_run info-offline -- info somepkg --offline
case_run publish-dry -- publish --dry-run proj
case_run registry-check -- registry check proj
case_run inspect-missing -- inspect --bytecode nope.json
case_run async-check -- async-check
case_run bootstrap-status -- bootstrap status
case_run bootstrap-ast -- bootstrap ast hello.zp
case_run bootstrap-typed-ir -- bootstrap typed-ir hello.zp
case_run bootstrap-diagnostics -- bootstrap diagnostics bad.zp
case_run driver-status -- driver status
case_run driver-check -- driver check hello.zp
case_run driver-check-bad -- driver check typebad.zp
case_run driver-run -- driver run hello.zp
case_run conformance -- conformance proj
case_run explain-route -- explain route / proj
case_run web-check -- web check proj
case_run web-routes -- web routes proj --json
case_run db-check -- db check proj
case_run db-plan -- db plan proj --json
case_run db-inspect -- db inspect proj --json
# LSP: one initialize frame then EOF; framing bytes compared raw
# after normalization (serverInfo version suffix is identity).
LSP_IN="$OUT/lsp-in.bin"
python3 - "$LSP_IN" <<'PYEOF' 2>/dev/null || printf '' > "$LSP_IN"
import json, sys
body = json.dumps({"jsonrpc": "2.0", "id": 1, "method": "initialize",
                   "params": {"processId": None, "rootUri": None, "capabilities": {}}}).encode()
with open(sys.argv[1], "wb") as fh:
    fh.write(b"Content-Length: %d\r\n\r\n" % len(body) + body)
PYEOF
if [ -s "$LSP_IN" ]; then
    case_run lsp-initialize --stdin "$LSP_IN" -- lsp
else
    echo "note: python3 unavailable, lsp-initialize case skipped (declared rows must not name it)"
fi

# Declared rows must name real cases (ratchet hygiene).
while IFS= read -r row; do
    [ -n "$row" ] || continue
    if ! grep -Fxq "$row" "$SEEN"; then
        FAIL=$((FAIL+1))
        echo "FAIL declared row '$row' names no parity case -- remove or fix it in $DIVERGENCES"
        printf '%s\tunknown-declared\t\n' "$row" >> "$RESULTS"
    fi
done < "$DECLARED"

TOTAL=$((PASS + DECLARED_HIT + FAIL))
cat > "$OUT/evidence.json" <<EOF
{
  "schema": "zepa.seed_cli_parity_evidence",
  "schema_version": 1,
  "status": "$([ "$FAIL" -eq 0 ] && echo pass || echo fail)",
  "git_head": "$(git rev-parse HEAD 2>/dev/null || echo unknown)",
  "platform": "$(uname -s 2>/dev/null || echo unknown)-$(uname -m 2>/dev/null || echo unknown)",
  "ref_bin": "$REF",
  "seed_bin": "$SEED",
  "cases_total": $TOTAL,
  "cases_match": $PASS,
  "cases_declared_divergence": $DECLARED_HIT,
  "cases_failed": $FAIL,
  "divergences_contract": "$DIVERGENCES_REL",
  "divergences_declared_rows": $DECLARED_ROWS,
  "scope": "exit code + stdout + stderr + file tree per case; identity-only normalization; declared divergences are shipped-surface differences, not parity",
  "self_hosted_flip": false
}
EOF
cat "$OUT/evidence.json"
echo "parity: $PASS match, $DECLARED_HIT declared, $FAIL failed (evidence: $OUT)"
[ "$FAIL" -eq 0 ] || exit 1
exit 0
