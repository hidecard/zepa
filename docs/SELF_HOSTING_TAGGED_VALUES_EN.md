# Self-host tagged values (owned C runtime)

Local pre-do on the batch6 web/db tree. Not landed, not pushed.
`self_hosted=false` stays: this removes the declared value-model
blocker for native-compiled parser/typecheck/driver; batch 7
stdlib parity, Windows CI evidence and the batch 8 ship flip are
still owed.

## Representation

Every Zepa value in owned-C emission (`bootstrap/b4/c_backend.zp`)
is one 64-bit word, `typedef int64_t zepa_value`: low 4 bits are
the tag, upper 60 bits are the payload.

| Tag | Value | Payload |
|---|---|---|
| 0 | number | signed 60-bit integer |
| 1 | none | 0 |
| 2 | bool | 0/1 |
| 3 | text | index into the string table |
| 4 | list | index into the list table |
| 5 | map / object | index into the map table (object = string class slot) |
| 6 | option (some) | index into the option table |
| 7 | error | index into the error table |
| 8 | closure | index into the closure table |
| 9 | task | index into the task table |
| 10 | module | index into the module table |
| 11 | float | reserved; float consts still rejected |

The side tables, never-free lifetime, heap-grown arrays, frame and
handler machinery and the one-word stack are unchanged; only the
encoding changed (handle ranges `ZEPA_*_BASE` are gone). Packing is
done in `uint64_t` with explicit sign extension, so the encoding is
identical on Linux and Windows (`long` width no longer matters).
The Python host backend and the seed VM needed no representation
change; they are the semantic oracles. Bytecode is unchanged.

## Semantics pinned

- `none`, `false`, `0`, `true`, `1` are all distinct, through
  variables, list items, map values, function returns and missing
  map keys (missing key is `none`; `has_key` distinguishes a
  stored `none`). A number such as 268435456 (the old list base)
  is just a number.
- `json(none)` is `null`, `json(false)`/`json(true)` are
  `false`/`true`, nested values recurse, `json(some(x))` is
  `json(x)`, `json(error(m))` is the quoted message.
  `from_json` decodes `null`/`false`/`true` distinctly.
- `type()` answers `none`/`bool`/`number`/`text`/`list`/`map`/
  class name/`option`/`result`/`future`. `str()`/`print` render
  `none`/`true`/`false`, `some(x)`, `error("m")`, lists and maps
  like the Python host `fmt`.
- Truthiness is one helper, `zepa_truthy`, used by jumps,
  `and`/`or`/`not` and `assert`: falsy is `none`, `false`, number
  0, empty text, `"false"` text and empty list (the seed VM
  `vm_assert_truthy` table).
- Equality is tag-strict and deep for list/map/option/error
  (map key order does not matter), matching the Python host.
  Ordering requires two numbers or two texts. Arithmetic requires
  numbers (text `+` still concatenates) and fails closed
  otherwise; division/remainder by zero keep the existing error.
- Bool-returning builtins return bool, count-returning builtins
  return number, `assert`/`write_text`/`stdout_flush` return
  `none`, EOF `stdin_read_line`/`stdin_read_exact` return `none`.
  `none()` is plain `none`; `is_none`/`option_is_none` test plain
  `none`; `is_some` tests an option handle.
- DB: `none` binds SQL NULL, bool binds 0/1, number binds int64,
  text binds text; NULL columns read back as `none`. The db
  handle itself stays a number (Python host parity).
  `process_run` `success` is bool, `status` is number.
  HTTP `ok`/`parse_error`/handle/conn stay numbers (the seed VM
  `web_serve` contract compares them with 1).

## Declared divergences

- Numbers are 60-bit signed. Integer consts outside
  ±576460752303423488 are rejected at emission (fail closed);
  runtime arithmetic wraps modulo 2^60. The Python host preserves
  bigger integers and float consts exactly as text.
- Float consts are still rejected and `from_json` non-integer
  numbers fail closed (`ZEPA_TAG_FLOAT` is reserved for a later
  float side table).
- Truthiness of `"0"` (truthy) and empty list (falsy) follows the
  seed VM, not Python `to_bool` or Rust `Value::truthy`; empty
  map and error values are truthy, as in the VM.
- Missing map key returns `none` (seed VM and Python `map_get`
  agree; Python index syntax differs).
- `int(bool/none/container)` fails closed instead of returning a
  handle. `json()` map key order is insertion order (the seed VM
  sorts keys); cyclic list/map `json()` renders the payload
  number at the cycle, as before.

## Local evidence (Linux, clang)

- Gate `scripts/bootstrap/verify_b4_tagged_values.sh` on seed2 and
  seed3: scalar/json/type/str/truthiness/builtin-tag fixtures,
  db NULL/bool binding, `process_run` bool, and native-compiled
  b1 parser parity with the seed VM (semantic JSON equality; no
  `inconsistent dedent` for `say 1`).
- Native-compiled `compiler_driver` harness
  (`driver_parse_source`/`driver_typecheck_source`) matches the
  seed VM semantically.
- Fixpoint: seed2.c == seed3.c byte-identical (237,392 lines,
  sha256 a92f9dda…a52; batch6 was 237,188 lines). Seed2 binary
  4,282,432 bytes. Seed2 self-build about 66 s on this VM.
- Regressions on seed2: web/db gate 58/58, project gate PASS,
  registry gate 153/153, tooling gate 76/76, primitives gate PASS
  (owned bools now print `true`/`false`), list_dir gate PASS,
  dynamic-runtime guest output exact via direct seed2 build (the
  gate script's VM driver OOMs on this VM). Web/db gate also
  58/58 on seed3.
- Emitted fixture C is clean of new `-Wall -Wextra -Wconversion`
  warning classes (pre-existing unused-label/function and sha256
  sign-conversion warnings remain).

Owed before landing: apply-check on current master, CI
Linux+Windows (int64 packing, `PRId64`, winsock/sqlite branches),
gate wiring next to the fixpoint gate.
