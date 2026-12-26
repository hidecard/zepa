#!/usr/bin/env bash
# Three-way delimiter diagnostic parity: Rust reference (check --json),
# owned parser (bootstrap/b1/parser.zp parse_general), and the Python
# parser host must agree on wording and span for extra closers,
# mismatched pairs, and unclosed delimiters, including multiline,
# CRLF, comment-line, and leading-blank-line sources. Lines are
# physical; columns are expression-relative on the boundary line and
# physical on continuation lines.
set -euo pipefail
ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$ROOT_DIR"
ZEPA_BIN="${ZEPA_BIN_OVERRIDE:-${ZAP_BIN_OVERRIDE:-${ZEPA_BIN:-${ZAP_BIN:-native/target/release/zepa}}}}"
if [[ ! -x "$ZEPA_BIN" ]]; then
  if [[ -x "$ROOT_DIR/bin/zepa" ]]; then
    ZEPA_BIN="$ROOT_DIR/bin/zepa"
  else
    printf 'delimiter parity gate: no zepa binary (build native first)\n' >&2
    exit 1
  fi
fi
ZEPA_BIN="$ZEPA_BIN" python3 - <<'PYEOF'
import importlib.util
import json
import os
import subprocess
import sys
import tempfile

ROOT = os.getcwd()
spec = importlib.util.spec_from_file_location(
    "parser_host", os.path.join(ROOT, "host/zepa-parser-host/parser.py")
)
host = importlib.util.module_from_spec(spec)
spec.loader.exec_module(host)

CASES = [
    ("say ]", "expected expression, got RBracket at 1:1"),
    ("say }", "expected expression, got RBrace at 1:1"),
    ("say )", "expected expression, got RParen at 1:1"),
    ("let x = ]", "expected expression, got RBracket at 1:1"),
    ("let x = 1 + ]", "expected expression, got RBracket at 1:5"),
    ("raise ]", "expected expression, got RBracket at 1:1"),
    ("let x = 1)", "unexpected token after expression at 1:2"),
    ("let x = [1, 2]]", "unexpected token after expression at 1:7"),
    ("let x = (1 + 2))", "unexpected token after expression at 1:8"),
    ("say 1 }", "unexpected token after expression at 1:3"),
    ("raise 1]", "unexpected token after expression at 1:2"),
    ("let x = [1, 2", "expected ']' at 1:6"),
    ("let x = ([1)]", "expected ']' at 1:4"),
    # Multiline: physical line in all three parsers.
    ("let x = [\n1,\n2]]", "unexpected token after expression at 3:3"),
    ("say [\n1\n]]", "unexpected token after expression at 3:2"),
    ("let a = 1\nlet b = 2\nlet x = [\n1)", "expected ']' at 4:2"),
    ("let x = [\n1,\n2", "expected ']' at 3:2"),
    ("let x = [\n    1,\n        2]]", "unexpected token after expression at 3:11"),
    ("let x = [1,\n# comment\n2]]", "unexpected token after expression at 3:3"),
    ("\n\nsay ]", "expected expression, got RBracket at 3:1"),
    ("let x = [\r\n1,\r\n2]]", "unexpected token after expression at 3:3"),
]

runner = 'import "bootstrap/b1/parser.zp"\n' + "".join(
    "say parse_general(%s, \"delimiter.zp\")\n" % json.dumps(src) for src, _ in CASES
)
with tempfile.NamedTemporaryFile(
    "w", suffix=".zp", dir=ROOT, delete=False
) as handle:
    handle.write(runner)
    runner_path = handle.name
try:
    owned = subprocess.run(
        [os.environ["ZEPA_BIN"], os.path.basename(runner_path)],
        cwd=ROOT, capture_output=True, text=True,
    )
finally:
    os.unlink(runner_path)
owned_lines = owned.stdout.strip().split("\n") if owned.stdout.strip() else []

failures = 0
for index, (source, expected) in enumerate(CASES):
    messages = {}
    try:
        messages["owned"] = json.loads(owned_lines[index])["diagnostics"][0]["message"]
    except Exception:
        messages["owned"] = "<no diagnostic: %s>" % (
            owned_lines[index][:120] if index < len(owned_lines) else owned.stderr[:120]
        )
    py = json.loads(host.parse_diagnostics(source, "delimiter.zp"))
    messages["python"] = (
        py["diagnostics"][0]["message"] if py.get("diagnostics") else "<ok>"
    )
    with tempfile.NamedTemporaryFile(
        "w", suffix=".zp", dir=ROOT, delete=False, newline=""
    ) as handle:
        handle.write(source + "\n")
        case_path = handle.name
    try:
        rust = subprocess.run(
            [os.environ["ZEPA_BIN"], "check", "--json", case_path],
            cwd=ROOT, capture_output=True, text=True,
        )
        data = json.loads(rust.stdout)
        messages["rust"] = (
            data["diagnostics"][0]["message"] if data.get("diagnostics") else "<ok>"
        )
    finally:
        os.unlink(case_path)
    for surface, message in messages.items():
        if message != expected:
            failures += 1
            print(
                "FAIL %r %s: got %r want %r" % (source, surface, message, expected)
            )
if failures:
    print("B1 delimiter parity gate FAILED: %d mismatch(es)" % failures)
    sys.exit(1)
print(
    "B1 delimiter parity gate passed: %d cases x Rust/owned/Python"
    % len(CASES)
)
PYEOF
