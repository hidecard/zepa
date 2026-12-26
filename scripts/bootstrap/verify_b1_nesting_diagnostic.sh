#!/usr/bin/env bash
set -euo pipefail
ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$ROOT_DIR"
# Lexing the >256-link index/operator sources through the owned
# lexer exceeds the default 64MB budget before the diagnostic
# runs; raise it for this gate process only.
export ZEPA_MEMORY_BUDGET_BYTES="${ZEPA_MEMORY_BUDGET_BYTES:-268435456}"
run_zepa() {
  if [[ -x "$ROOT_DIR/bin/zepa" ]]; then
    "$ROOT_DIR/bin/zepa" "$@"
  elif [[ -x "$ROOT_DIR/native/target/release/zepa" ]]; then
    "$ROOT_DIR/native/target/release/zepa" "$@"
  elif [[ -x "$ROOT_DIR/native/target/debug/zepa" ]]; then
    "$ROOT_DIR/native/target/debug/zepa" "$@"
  else
    cargo run --quiet --release --locked --manifest-path native/Cargo.toml -- "$@"
  fi
}
runner=$(mktemp "$ROOT_DIR/.zepa-b1-nesting-runner.XXXXXX.zp")
runner_rel=$(basename "$runner")
output=$(mktemp "${TMPDIR:-/tmp}/zepa-b1-nesting-output.XXXXXX")
trap 'rm -f "$runner" "$output"' EXIT
cat > "$runner" <<'EOF'
import "bootstrap/b1/lexer.zp"
import "bootstrap/b1/parser.zp"

export fn repeated(piece, count):
    let result = ""
    let index = 0
    while index < count:
        result = result + piece
        index = index + 1
    return result

export fn deep_blocks(count):
    let result = ""
    let level = 0
    while level < count:
        result = result + repeated("    ", level) + "if true:\n"
        level = level + 1
    result = result + repeated("    ", count) + "say 1"
    return result

export fn report_general(label, src):
    say label + " => " + parse_general(src, label)
    return none

export fn report(label, src):
    let toks = from_json(lex(src, label))
    say label + " => " + parse_or_diagnostics(src, toks["tokens"], label)
    return none

report("deep-parens.zp", "let x = " + repeated("(", 100) + "1" + repeated(")", 100))
report("deep-not.zp", "let x = " + repeated("not ", 100) + "true")
report("shallow.zp", "let x = " + repeated("(", 10) + "1" + repeated(")", 10))
report_general("deep-parens-general.zp", "let x = " + repeated("(", 100) + "1" + repeated(")", 100))
report_general("deep-blocks.zp", deep_blocks(100))
report_general("deep-annotation.zp", "let x: " + repeated("list<", 100) + "number" + repeated(">", 100) + " = []")
report_general("shallow-blocks.zp", deep_blocks(3))
report_general("shallow-annotation.zp", "let x: list<number> = []")
EOF
# Chain/elif cases run in a second process: parser.zp growth
# (next-15/16) pushed the single combined runner over the host
# memory budget before the last diagnostics could run.
runner2=$(mktemp "$ROOT_DIR/.zepa-b1-nesting-runner2.XXXXXX.zp")
runner2_rel=$(basename "$runner2")
trap 'rm -f "$runner" "$runner2" "$output"' EXIT
cat > "$runner2" <<'EOF2'
import "bootstrap/b1/lexer.zp"
import "bootstrap/b1/parser.zp"

export fn repeated(piece, count):
    let result = ""
    let index = 0
    while index < count:
        result = result + piece
        index = index + 1
    return result

export fn deep_blocks(count):
    let result = ""
    let level = 0
    while level < count:
        result = result + repeated("    ", level) + "if true:\n"
        level = level + 1
    result = result + repeated("    ", count) + "say 1"
    return result

export fn report_general(label, src):
    say label + " => " + parse_general(src, label)
    return none

export fn report(label, src):
    let toks = from_json(lex(src, label))
    say label + " => " + parse_or_diagnostics(src, toks["tokens"], label)
    return none

report_general("long-chain.zp", "let x = " + repeated("1 + ", 300) + "1")
EOF2
runner3=$(mktemp "$ROOT_DIR/.zepa-b1-nesting-runner3.XXXXXX.zp")
runner3_rel=$(basename "$runner3")
trap 'rm -f "$runner" "$runner2" "$runner3" "$output"' EXIT
cat > "$runner3" <<'EOF3'
import "bootstrap/b1/lexer.zp"
import "bootstrap/b1/parser.zp"

export fn repeated(piece, count):
    let result = ""
    let index = 0
    while index < count:
        result = result + piece
        index = index + 1
    return result

export fn deep_blocks(count):
    let result = ""
    let level = 0
    while level < count:
        result = result + repeated("    ", level) + "if true:\n"
        level = level + 1
    result = result + repeated("    ", count) + "say 1"
    return result

export fn report_general(label, src):
    say label + " => " + parse_general(src, label)
    return none

export fn report(label, src):
    let toks = from_json(lex(src, label))
    say label + " => " + parse_or_diagnostics(src, toks["tokens"], label)
    return none

report_general("long-postfix.zp", "let x = a" + repeated(".b", 300))
report_general("shallow-chain.zp", "let x = " + repeated("1 + ", 10) + "1")
export fn elif_tokens(count):
    let tokens = [{"kind": "name", "value": "if", "span": {"line": 1, "column": 1}}]
    let index = 0
    while index < count:
        tokens = append(tokens, {"kind": "name", "value": "elif", "span": {"line": index + 2, "column": 1}})
        index = index + 1
    return tokens

# Synthetic tokens: lexing a 300-branch source through the owned
# lexer exceeds the host memory budget before the diagnostic runs.
say "elif-chain.zp => " + json(nesting_diagnostic(elif_tokens(300), "elif-chain.zp"))
report_general("shallow-elif.zp", "if false:\n    say 0\nelif true:\n    say 1\nelse:\n    say 2")
EOF3

# Residual caps: spaced annotations, chain segments separated by
# an inner comma and direct
# sequence/token entry points must not bypass the diagnostics.
runner4=$(mktemp "$ROOT_DIR/.zepa-b1-nesting-runner4.XXXXXX.zp")
runner4_rel=$(basename "$runner4")
trap 'rm -f "$runner" "$runner2" "$runner3" "$runner4" "$output"' EXIT
cat > "$runner4" <<'EOF4'
import "bootstrap/b1/lexer.zp"
import "bootstrap/b1/parser.zp"

export fn repeated(piece, count):
    let result = ""
    let index = 0
    while index < count:
        result = result + piece
        index = index + 1
    return result

export fn report_general(label, src):
    say label + " => " + parse_general(src, label)
    return none

report_general("deep-spaced-annotation.zp", "let x: " + repeated("list < ", 100) + "number" + repeated(" >", 100) + " = []")
report_general("shallow-spaced-annotation.zp", "let x: list < list < number > > = []")
report_general("spaced-comparison.zp", "let result = 1\nif result < 10:\n    say result")
report_general("index-chain-segments.zp", "let x = a" + repeated("[0]", 140) + "[f(1, 2)]" + repeated("[0]", 140))
report_general("operator-chain-segments.zp", "let x = 1" + repeated(" + 1", 140) + " + f(1, 2)" + repeated(" + 1", 140))
EOF4
runner5=$(mktemp "$ROOT_DIR/.zepa-b1-nesting-runner5.XXXXXX.zp")
runner5_rel=$(basename "$runner5")
trap 'rm -f "$runner" "$runner2" "$runner3" "$runner4" "$runner5" "$output"' EXIT
cat > "$runner5" <<'EOF5'
import "bootstrap/b1/lexer.zp"
import "bootstrap/b1/parser.zp"

export fn repeated(piece, count):
    let result = ""
    let index = 0
    while index < count:
        result = result + piece
        index = index + 1
    return result

export fn deep_blocks(count):
    let result = ""
    let level = 0
    while level < count:
        result = result + repeated("    ", level) + "if true:\n"
        level = level + 1
    result = result + repeated("    ", count) + "say 1"
    return result

let deep_line = "let x = " + repeated("(", 100) + "1" + repeated(")", 100)
say "direct-sequence.zp => " + json(parse_general_sequence([deep_line]))
say "direct-program.zp => " + json(parse_general_program([deep_line]))
say "direct-block.zp => " + json(parse_block_program(split(deep_blocks(100), "\n")))
let deep_toks = from_json(lex(deep_line, "direct-token.zp"))
say "direct-token-expression.zp => " + parse_token_expression(deep_toks["tokens"])
let table = token_indentation_table(deep_toks["tokens"], 0, [])
say "direct-program-tokens.zp => " + json(parse_general_program_tokens([deep_line], table))
say "direct-sequence-tokens.zp => " + json(parse_general_sequence_tokens([deep_line], table))
say "direct-with-tokens.zp => " + parse_general_with_tokens("say 1", deep_toks["tokens"], "direct-with-tokens.zp")
say "shallow-sequence.zp => " + json(parse_general_sequence(["let x = 1", "say x"]))

export fn elif_tokens_at(count, column, start_line):
    let tokens = []
    let index = 0
    while index < count:
        tokens = append(tokens, {"kind": "name", "value": "elif", "span": {"line": start_line + index, "column": column}})
        index = index + 1
    return tokens

export fn join_tokens(left, right):
    let result = left
    for token in right:
        result = append(result, token)
    return result

let nested_elif = [{"kind": "name", "value": "if", "span": {"line": 1, "column": 1}}]
nested_elif = join_tokens(nested_elif, elif_tokens_at(140, 1, 2))
nested_elif = append(nested_elif, {"kind": "name", "value": "else", "span": {"line": 202, "column": 1}})
nested_elif = append(nested_elif, {"kind": "name", "value": "if", "span": {"line": 203, "column": 5}})
nested_elif = join_tokens(nested_elif, elif_tokens_at(140, 5, 204))
say "nested-elif-chain.zp => " + json(nesting_diagnostic(nested_elif, "nested-elif-chain.zp"))
let separate_elif = [{"kind": "name", "value": "if", "span": {"line": 1, "column": 1}}]
separate_elif = join_tokens(separate_elif, elif_tokens_at(140, 1, 2))
separate_elif = append(separate_elif, {"kind": "name", "value": "say", "span": {"line": 202, "column": 1}})
separate_elif = append(separate_elif, {"kind": "name", "value": "if", "span": {"line": 203, "column": 1}})
separate_elif = join_tokens(separate_elif, elif_tokens_at(140, 1, 204))
say "separate-elif-groups.zp => " + str(nesting_diagnostic(separate_elif, "separate-elif-groups.zp") == none)
EOF5
ZEPA_BIN="${ZEPA_BIN_OVERRIDE:-${ZAP_BIN_OVERRIDE:-${ZEPA_BIN:-${ZAP_BIN:-native/target/release/zepa}}}}"
if [ -x "$ZEPA_BIN" ]; then
  "$ZEPA_BIN" "$runner_rel"
  "$ZEPA_BIN" "$runner2_rel"
  "$ZEPA_BIN" "$runner3_rel"
  "$ZEPA_BIN" "$runner4_rel"
  "$ZEPA_BIN" "$runner5_rel"
else
  run_zepa "$runner_rel"
  run_zepa "$runner2_rel"
  run_zepa "$runner3_rel"
  run_zepa "$runner4_rel"
  run_zepa "$runner5_rel"
fi > "$output"
grep -q 'deep-parens.zp => .*"message":"expression nesting too deep' "$output"
grep -q 'deep-not.zp => .*"message":"expression nesting too deep' "$output"
grep -q 'shallow.zp => .*"kind":"zepa.ast"' "$output"
grep -q 'deep-parens-general.zp => .*"message":"expression nesting too deep' "$output"
grep -q 'deep-blocks.zp => .*"message":"block nesting too deep' "$output"
grep -q 'deep-annotation.zp => .*"message":"type annotation nesting too deep' "$output"
grep -q 'shallow-blocks.zp => .*"kind":"zepa.ast"' "$output"
grep -q 'shallow-annotation.zp => .*"kind":"zepa.ast"' "$output"
grep -q 'long-chain.zp => .*"message":"expression chain too long' "$output"
grep -q 'long-postfix.zp => .*"message":"expression chain too long' "$output"
grep -q 'shallow-chain.zp => .*"kind":"zepa.ast"' "$output"
grep -q 'elif-chain.zp => .*"message":"elif chain too long' "$output"
grep -q 'shallow-elif.zp => .*"kind":"zepa.ast"' "$output"

grep -q 'deep-spaced-annotation.zp => .*"message":"type annotation nesting too deep' "$output"
grep -q 'shallow-spaced-annotation.zp => .*"kind":"zepa.ast"' "$output"
grep -q 'spaced-comparison.zp => .*"kind":"zepa.ast"' "$output"
grep -q 'index-chain-segments.zp => .*"message":"expression chain too long' "$output"
grep -q 'operator-chain-segments.zp => .*"message":"expression chain too long' "$output"
grep -q 'direct-sequence.zp => .*"diagnostic":.*"message":"expression nesting too deep.*"kind":"diagnostic"' "$output"
grep -q 'direct-program.zp => .*"diagnostic":.*"message":"expression nesting too deep' "$output"
grep -q 'direct-block.zp => .*"diagnostic":.*"message":"block nesting too deep' "$output"
grep -q 'direct-token-expression.zp => .*"message":"expression nesting too deep' "$output"
grep -q 'direct-program-tokens.zp => .*"diagnostic":.*"message":"expression nesting too deep' "$output"
grep -q 'direct-sequence-tokens.zp => .*"diagnostic":.*"message":"expression nesting too deep' "$output"
grep -q 'direct-with-tokens.zp => .*"message":"expression nesting too deep' "$output"
grep -q 'shallow-sequence.zp => .*"kind":"declaration"' "$output"
grep -q 'nested-elif-chain.zp => .*"message":"elif chain too long' "$output"
grep -q 'separate-elif-groups.zp => true' "$output"
printf 'B1 nesting diagnostic gate passed: bracket/unary/block/annotation depth >64 and chain/elif length >256 (incl. spaced annotations, segmented index chains, nested elif, direct sequence/token entries) are diagnostics via every entry point, shallow nesting still parses\n'
