#!/usr/bin/env python3
"""C backend for the Zepa bootstrap compiler.

Emits a self-contained C file from Zepa bytecode and compiles it with the
system C compiler (gcc/clang/cc, or MSVC cl.exe on Windows).  The resulting
executable is a native Zepa-produced binary that does not invoke `cargo`,
`rustc`, or `rustup`.

The emitted runtime uses proper data structures:

- a tagged value system (scalar / list / map / object / error / option / task)
- dynamic lists (make_list, list_get, list_len, list_set, list_append)
- key/value maps (make_map, map_get, map_set, map_has_key, map_keys,
  map_values)
- struct objects with named fields (struct_new, struct_get, struct_set)
- Result/Option tagged values (error_new, error_is_error, error_unwrap,
  option_some, option_none, option_is_some, option_is_none, option_unwrap,
  option_unwrap_or)
- a task registry for async values (async_new, await)
- a module registry for imports/exports (import_module, export_value)
- numeric add/subtract/multiply/divide/remainder and comparisons
- call frames with parameter binding and return-site dispatch
"""
import hashlib
import json
import os
import platform
import shutil
import subprocess
import sys
import tempfile

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from compile import compile_program  # noqa: E402


def _env(name):
    """Read a ZEPA_* variable with fallback to the legacy ZAP_* name."""
    value = os.environ.get(name)
    if value is None and name.startswith("ZEPA_"):
        value = os.environ.get("ZAP_" + name[len("ZEPA_"):])
    return value


CANONICAL_BYTECODE_KIND = "zepa.bytecode"
LEGACY_BYTECODE_KIND = "zap.bytecode"  # dual-read pre-rename artifacts
CANONICAL_BYTECODE_SCHEMA_VERSION = 1
_DRIVER_BYTECODE_ARTIFACT_KIND = "bytecode"
_BYTECODE_TARGET_OPS = frozenset(("jump", "jump_if_false", "jump_if_true", "try_begin"))
_BYTECODE_SUPPORTED_OPS = frozenset((
    "add", "and", "async_new", "await", "call", "const", "divide", "dup",
    "equal", "error_is_error", "error_message", "error_new", "error_unwrap",
    "export_value", "function_def", "greater", "greater_equal", "halt",
    "import_module", "import_symbol", "in", "index", "jump",
    "jump_if_false", "jump_if_true", "less", "less_equal", "list_append",
    "list_concat", "list_contains", "list_get", "list_len", "list_reverse",
    "list_set",
    "make_list", "make_map", "map_get", "map_has_key", "map_keys", "map_set",
    "map_set_pair", "map_values", "multiply", "not", "not_equal", "option_is_none",
    "option_is_some", "option_none", "option_some", "option_unwrap",
    "option_unwrap_or", "or", "pop", "print", "raise", "remainder", "return_none",
    "return_value", "str_concat", "struct_field_names", "struct_get",
    "struct_has_field", "struct_new", "struct_set", "store", "subtract", "load",
    "try_begin", "try_end",
    # M5 lowering-gap fix: class/field/method opcodes emitted by
    # seed_lowering.zp (frontend f3/f4) were unsupported here and in
    # c_backend.zp, so any class program failed C emission.
    "class_def", "field_load", "field_load_value", "field_load_path",
    "field_store", "field_store_path", "method_call", "super_call",
))


def _c_escape(value):
    if isinstance(value, str):
        return json.dumps(value)
    if isinstance(value, bool):
        return json.dumps(value)
    return repr(value)


# Builtins the C backend implements natively. Each entry maps a Zepa-level
# builtin name to (arity, C expression) where `bi_args[i]` is the i-th argument
# as a `value *`. These are the standard-library primitives the bootstrap
# language surface relies on; anything else must be a Zepa-defined function.
_BUILTIN_SPECS = {
    "str": (1, "vstr(fmt(bi_args[0]))"),
    "int": (1, "vnum(from_int(to_int(bi_args[0]->str)))"),
    "json": (1, "json_serialize(bi_args[0])"),
    "len_str": (1, "string_length(bi_args[0])"),
    "keys": (1, "map_keys(bi_args[0])"),
    "values": (1, "map_values(bi_args[0])"),
    "has_key": (2, "map_has_key(bi_args[0], bi_args[1]->str ? bi_args[1]->str : \"\")"),
    "contains": (2, "contains_value(bi_args[0], bi_args[1])"),
    "push": (2, "list_append_value(bi_args[0], bi_args[1])"),
    "reverse": (1, "list_reverse_value(bi_args[0])"),
    "argv": (0, "builtin_argv()"),
    "argc": (0, "vnum(from_int((int32_t)(g_argc > 0 ? g_argc - 1 : 0)))"),
    "read_file": (1, "read_file_text(bi_args[0]->str ? bi_args[0]->str : \"\")"),
    "write_file": (2, "write_file_text(bi_args[0]->str ? bi_args[0]->str : \"\", bi_args[1]->str ? bi_args[1]->str : \"\")"),
    "exists": (1, "file_exists(bi_args[0]->str ? bi_args[0]->str : \"\")"),
    "is_error": (1, "vbool(is_error(bi_args[0]))"),
    "error": (1, "verr(bi_args[0]->str ? bi_args[0]->str : \"\")"),
    "error_message": (1, "vstr(is_error(bi_args[0]) && bi_args[0]->str ? bi_args[0]->str : \"\")"),
    "unwrap": (1, "unwrap_value(bi_args[0])"),
    "some": (1, "vsome(bi_args[0])"),
    "none": (0, "vnone()"),
    "option_is_some": (1, "vbool(bi_args[0]->kind == VK_SOME)"),
    "is_some": (1, "vbool(bi_args[0]->kind == VK_SOME)"),
    "option_is_none": (1, "vbool(bi_args[0]->kind == VK_NONE)"),
    "is_none": (1, "vbool(bi_args[0]->kind == VK_NONE)"),
    "option_unwrap_or": (2, "option_unwrap_or_value(bi_args[0], bi_args[1])"),
    "async": (1, "async_new_value(bi_args[0])"),
    "await": (1, "task_run(bi_args[0]->task_id)"),
    "join": (2, "list_join_value(bi_args[0], bi_args[1]->str ? bi_args[1]->str : \"\")"),
    "diagnostic": (2, "vstr(diagnostic_format(bi_args[0]->str ? bi_args[0]->str : \"\", bi_args[1]->str ? bi_args[1]->str : \"\"))"),
    "equal": (2, "vbool(string_equals(bi_args[0], bi_args[1]))"),
    "exit": (1, "builtin_exit(bi_args[0])"),
    # String/list primitives the bootstrap chain (seed frontend, VM,
    # compiler driver) calls directly. Semantics follow the Rust
    # reference evaluator: char-based substring/char_at, split keeps
    # empty parts, trim strips surrounding whitespace, sort orders
    # numbers numerically and text lexicographically, range is
    # end-exclusive, from_json decodes JSON into Zepa values, and
    # type names match the Rust surface (map/list/number/text/bool).
    "starts_with": (2, "string_starts_with(bi_args[0], bi_args[1])"),
    "ends_with": (2, "string_ends_with(bi_args[0], bi_args[1])"),
    "substring": (3, "string_substring(bi_args[0], bi_args[1], bi_args[2])"),
    "char_at": (2, "string_char_at(bi_args[0], bi_args[1])"),
    "trim": (1, "string_trim(bi_args[0])"),
    "split": (2, "string_split(bi_args[0], bi_args[1])"),
    "replace": (3, "string_replace(bi_args[0], bi_args[1], bi_args[2])"),
    "sort": (1, "list_sort_value(bi_args[0])"),
    "range": (2, "range_value(bi_args[0], bi_args[1])"),
    "from_json": (1, "json_parse_value(bi_args[0])"),
    "type": (1, "type_value(bi_args[0])"),
    "read_text": (1, "read_file_text(bi_args[0]->str ? bi_args[0]->str : \"\")"),
    "write_text": (2, "write_text_value(bi_args[0], bi_args[1])"),
    "sha256": (1, "sha256_builtin(bi_args[0])"),
    "hmac_sha256": (2, "hmac_builtin(bi_args[0], bi_args[1], 0)"),
    "hmac_sha256_base64url": (2, "hmac_builtin(bi_args[0], bi_args[1], 1)"),
    "base64url_encode": (1, "b64url_encode_builtin(bi_args[0])"),
    "base64url_decode": (1, "b64url_decode_builtin(bi_args[0])"),
    "constant_time_equals": (2, "constant_time_equals_builtin(bi_args[0], bi_args[1])"),
    # Seed-VM parity (vm.zp call dispatch): abs/identity/len/map_get/
    # map_set existed only in the seed VM, so canonical bytecode using
    # them was rejected unknown_function here and in c_backend.zp.
    "abs": (1, "abs_value(bi_args[0])"),
    "identity": (1, "bi_args[0]"),
    "len": (1, "len_value(bi_args[0])"),
    "map_get": (2, "map_get_builtin(bi_args[0], bi_args[1])"),
    "map_set": (3, "map_set_builtin(bi_args[0], bi_args[1], bi_args[2])"),
    # SQLite db_* (mega-10 gate 38): seed VM already dispatched these to
    # the host; both C backends rejected them unknown_function. Runtime
    # is emitted only for programs that call db_* (see emit_c), and
    # compile_c then links the system libsqlite3.
    "db_open": (1, "zepa_db_open(bi_args[0])"),
    "db_exec": (3, "zepa_db_exec(bi_args[0], bi_args[1], bi_args[2])"),
    "db_query": (3, "zepa_db_query(bi_args[0], bi_args[1], bi_args[2])"),
    "db_close": (1, "zepa_db_close(bi_args[0])"),
    # Guest assert (mega-12 M5 slice): seed VM (vm.zp) and Rust both
    # accept assert(cond[, message]); both C backends rejected it
    # unknown_function, so a seed-built binary could not run the
    # guest *_test.zp corpus the seed `test` command accepts. Arity
    # here is the 2-arg form; argc==1 is special-cased at dispatch
    # (like range) and other argc fails with the seed VM message.
    "assert": (2, "assert_builtin(bi_args[0], bi_args[1])"),
    # process_run (M5 exec slice): Rust + seed VM accept
    # process_run(command, [args][, timeout_ms]) deadline arg > env > 10s.
    "process_run": (2, "process_run_builtin(bi_args[0], bi_args[1], NULL)"),
    # list_dir (M5 slice): manifest parity 63.
    "list_dir": (1, "list_dir_value(bi_args[0]->str ? bi_args[0]->str : \"\")"),
    # Batch2 primitives (full self-host plan): env/stderr/platform/
    # binary IO/sha256-bytes+file/dir ops; manifest parity 77.
    # Semantics mirror the Rust evaluator + owned C backend
    # (bootstrap/b4/c_backend.zp): env() "" when unset, bytes are a
    # list of ints 0-255 capped at 8 MiB, read_bytes/sha256_file
    # failures are error values, dir ops return bool, make_dir is
    # true when the directory exists afterwards. No workspace
    # confinement / capability gate in either C seed (declared
    # divergence, same as read_file/list_dir).
    "env": (1, "env_builtin(bi_args[0])"),
    "has_env": (1, "has_env_builtin(bi_args[0])"),
    "env_get": (2, "env_get_builtin(bi_args[0], bi_args[1])"),
    "stderr_write": (1, "stderr_write_builtin(bi_args[0])"),
    "platform": (0, "platform_builtin()"),
    "exe_suffix": (0, "exe_suffix_builtin()"),
    "read_bytes": (1, "read_bytes_builtin(bi_args[0])"),
    "write_bytes": (2, "write_bytes_builtin(bi_args[0], bi_args[1])"),
    "sha256_bytes": (1, "sha256_bytes_builtin(bi_args[0])"),
    "sha256_file": (1, "sha256_file_builtin(bi_args[0])"),
    "make_dir": (1, "make_dir_builtin(bi_args[0])"),
    "remove_file": (1, "remove_file_builtin(bi_args[0])"),
    "remove_dir": (1, "remove_dir_builtin(bi_args[0])"),
    "rename_path": (2, "rename_path_builtin(bi_args[0], bi_args[1])"),
    # Batch5 primitives (LSP/tooling): codepoints + stdio; manifest
    # parity 82. Semantics mirror the Rust evaluator + owned C
    # backend: stdin_read_line strips LF/CRLF, none at EOF;
    # stdin_read_exact(n) exact bytes, none at EOF before any byte,
    # fail on partial; 8 MiB caps; Windows streams binary mode.
    "codepoints": (1, "codepoints_builtin(bi_args[0])"),
    "stdin_read_line": (0, "stdin_read_line_builtin()"),
    "stdin_read_exact": (1, "stdin_read_exact_builtin(bi_args[0])"),
    "stdout_write": (1, "stdout_write_builtin(bi_args[0])"),
    "stdout_flush": (0, "stdout_flush_builtin()"),
    # Batch6 primitives (web/db): http_* socket primitives under the
    # Rust web_serve surface; manifest parity 86. Seed-only (no Rust
    # evaluator equivalent): bind 127.0.0.1, Rust request-parse
    # limits, result maps, never-reused handles (max 64).
    "http_listen": (1, "zepa_http_listen(bi_args[0])"),
    "http_accept_request": (1, "zepa_http_accept_request(bi_args[0])"),
    "http_respond": (2, "zepa_http_respond(bi_args[0], bi_args[1])"),
    "http_close": (1, "zepa_http_close(bi_args[0])"),
    # url_parse/config_dir/config_path guest builtins; manifest
    # parity 89. Same contract/error texts as the Rust evaluator,
    # the seed VM (vm.zp), and the owned C backend.
    "url_parse": (1, "url_parse_builtin(bi_args[0])"),
    "config_dir": (0, "config_dir_builtin()"),
    "config_path": (1, "config_path_builtin(bi_args[0])"),
}

def _is_windows_host():
    system = platform.system().lower()
    return os.name == "nt" or system == "windows" or system.startswith(("msys", "mingw"))


class BytecodeValidationError(ValueError):
    """Raised when a bytecode artifact is not in the supported canonical form."""


def _load_bytecode_artifact(bytecode):
    if isinstance(bytecode, os.PathLike):
        with open(os.fspath(bytecode), "r", encoding="utf-8-sig") as handle:
            return json.load(handle)
    if isinstance(bytecode, str):
        stripped = bytecode.lstrip()
        if stripped.startswith("{") or stripped.startswith("["):
            return json.loads(bytecode)
        with open(bytecode, "r", encoding="utf-8-sig") as handle:
            return json.load(handle)
    return bytecode


def _require_int(value, label, minimum=None, maximum=None):
    if isinstance(value, bool) or not isinstance(value, int):
        raise BytecodeValidationError("%s must be an integer" % label)
    if minimum is not None and value < minimum:
        raise BytecodeValidationError("%s must be >= %d" % (label, minimum))
    if maximum is not None and value > maximum:
        raise BytecodeValidationError("%s must be <= %d" % (label, maximum))
    return value


def _validate_instruction(instruction, index, instruction_count):
    if not isinstance(instruction, dict):
        raise BytecodeValidationError("instruction %d must be an object" % index)
    op = instruction.get("op")
    if not isinstance(op, str) or not op:
        raise BytecodeValidationError("instruction %d has no string opcode" % index)
    if op not in _BYTECODE_SUPPORTED_OPS:
        raise BytecodeValidationError(
            "instruction %d uses unsupported opcode %r" % (index, op))

    if op in _BYTECODE_TARGET_OPS:
        _require_int(
            instruction.get("target"), "instruction %d target" % index,
            minimum=0, maximum=instruction_count)

    if op == "try_begin" and instruction.get("binding") is not None \
            and not isinstance(instruction.get("binding"), str):
        raise BytecodeValidationError(
            "instruction %d binding must be a string or null" % index)

    if op == "const" and not isinstance(
            instruction.get("value"), (type(None), bool, int, float, str)):
        raise BytecodeValidationError(
            "instruction %d const value is not a scalar" % index)

    if op == "function_def":
        if not isinstance(instruction.get("name"), str):
            raise BytecodeValidationError(
                "instruction %d function name must be a string" % index)
        params = instruction.get("params")
        if not isinstance(params, list) or not all(isinstance(p, str) for p in params):
            raise BytecodeValidationError(
                "instruction %d function params must be strings" % index)
        entry = _require_int(
            instruction.get("entry"), "instruction %d entry" % index,
            minimum=0, maximum=instruction_count)
        end = _require_int(
            instruction.get("end"), "instruction %d end" % index,
            minimum=entry, maximum=instruction_count)
        if "binding" in instruction and instruction["binding"] is not None \
                and not isinstance(instruction["binding"], str):
            raise BytecodeValidationError(
                "instruction %d binding must be a string or null" % index)
        if "owner" in instruction and instruction["owner"] is not None \
                and not isinstance(instruction["owner"], str):
            raise BytecodeValidationError(
                "instruction %d function owner must be a string" % index)
        captures = instruction.get("captures", [])
        if not isinstance(captures, list) or not all(isinstance(c, str) for c in captures):
            raise BytecodeValidationError(
                "instruction %d captures must be strings" % index)

    if op == "call":
        if not isinstance(instruction.get("name"), str):
            raise BytecodeValidationError(
                "instruction %d call name must be a string" % index)
        _require_int(
            instruction.get("argc", 0), "instruction %d call argc" % index,
            minimum=0)

    if op == "make_list":
        _require_int(
            instruction.get("count", 0), "instruction %d make_list count" % index,
            minimum=0, maximum=64)

    if op == "class_def":
        if not isinstance(instruction.get("name"), str):
            raise BytecodeValidationError(
                "instruction %d class name must be a string" % index)
        _require_int(
            instruction.get("end"), "instruction %d class end" % index,
            minimum=0, maximum=instruction_count)
        parents = instruction.get("parents", [])
        if not isinstance(parents, list) or not all(
                isinstance(x, str) for x in parents):
            raise BytecodeValidationError(
                "instruction %d class parents must be strings" % index)

    if op in ("field_load", "field_store"):
        if not isinstance(instruction.get("receiver"), str) or not isinstance(
                instruction.get("field"), str):
            raise BytecodeValidationError(
                "instruction %d %s needs receiver/field strings" % (index, op))

    if op == "field_load_value":
        if not isinstance(instruction.get("field"), str):
            raise BytecodeValidationError(
                "instruction %d field_load_value needs a field string" % index)

    if op in ("field_load_path", "field_store_path"):
        path = instruction.get("path")
        if not isinstance(path, list) or len(path) < 2 or not all(
                isinstance(x, str) for x in path):
            raise BytecodeValidationError(
                "instruction %d %s needs a path of >=2 strings" % (index, op))

    if op == "method_call":
        if not isinstance(instruction.get("receiver"), str) or not isinstance(
                instruction.get("method"), str):
            raise BytecodeValidationError(
                "instruction %d method_call needs receiver/method" % index)
        _require_int(
            instruction.get("argc", 0), "instruction %d method argc" % index,
            minimum=0)

    if op == "super_call":
        if not isinstance(instruction.get("method"), str):
            raise BytecodeValidationError(
                "instruction %d super_call needs a method" % index)
        _require_int(
            instruction.get("argc", 0), "instruction %d super argc" % index,
            minimum=0)


def _canonical_instructions(bytecode):
    artifact = _load_bytecode_artifact(bytecode)
    if not isinstance(artifact, dict):
        raise BytecodeValidationError("canonical bytecode must be a JSON object")

    if artifact.get("kind") in (CANONICAL_BYTECODE_KIND, LEGACY_BYTECODE_KIND):
        if artifact.get("schema_version") != CANONICAL_BYTECODE_SCHEMA_VERSION:
            raise BytecodeValidationError(
                "canonical bytecode schema_version must be %d" %
                CANONICAL_BYTECODE_SCHEMA_VERSION)
    elif artifact.get("artifact_kind") == _DRIVER_BYTECODE_ARTIFACT_KIND:
        if "schema_version" in artifact and artifact["schema_version"] != \
                CANONICAL_BYTECODE_SCHEMA_VERSION:
            raise BytecodeValidationError(
                "driver bytecode schema_version must be %d" %
                CANONICAL_BYTECODE_SCHEMA_VERSION)
    else:
        raise BytecodeValidationError(
            "canonical bytecode must have kind %r or artifact_kind %r" %
            (CANONICAL_BYTECODE_KIND, _DRIVER_BYTECODE_ARTIFACT_KIND))

    instructions = artifact.get("instructions")
    if not isinstance(instructions, list):
        raise BytecodeValidationError("canonical bytecode instructions must be a list")
    instruction_count = len(instructions)
    for index, instruction in enumerate(instructions):
        _validate_instruction(instruction, index, instruction_count)
    return list(instructions)


def validate_canonical_bytecode(bytecode):
    """Validate and return instructions from a canonical B3/B4 bytecode artifact."""
    return _canonical_instructions(bytecode)


def parse_canonical_bytecode(bytecode):
    """Compatibility alias for validate_canonical_bytecode."""
    return validate_canonical_bytecode(bytecode)


def emit_c_from_bytecode(bytecode, out_path):
    """Emit C from a canonical B3/B4 bytecode artifact."""
    return emit_c(validate_canonical_bytecode(bytecode), out_path)


def emit_c_from_bytecode_file(bytecode_path, out_path):
    """Load a canonical bytecode JSON file and emit C."""
    with open(bytecode_path, "r", encoding="utf-8-sig") as handle:
        return emit_c_from_bytecode(json.load(handle), out_path)


def build_native_binary_from_bytecode(bytecode, out_prefix, compiler=None, work_dir=None):
    """Emit and compile a native executable from canonical bytecode."""
    instructions = validate_canonical_bytecode(bytecode)
    prefix = os.fspath(out_prefix)
    exe_path = prefix
    if _is_windows_host() and not prefix.lower().endswith(".exe"):
        exe_path += ".exe"
    work_dir = work_dir or os.path.dirname(os.path.abspath(prefix)) or "."
    os.makedirs(work_dir, exist_ok=True)
    c_path = os.path.join(
        work_dir, os.path.splitext(os.path.basename(exe_path))[0] + ".c")
    emit_c(instructions, c_path)
    compile_c(c_path, exe_path, compiler=compiler)
    return {
        "c_path": c_path,
        "exe_path": exe_path,
        "compiler": compiler or find_c_compiler(),
    }


def build_native_binary_from_bytecode_file(bytecode_path, out_prefix, compiler=None):
    """Load a canonical bytecode JSON file and compile a native executable."""
    with open(bytecode_path, "r", encoding="utf-8-sig") as handle:
        return build_native_binary_from_bytecode(
            json.load(handle), out_prefix, compiler=compiler)



_DB_BUILTINS = frozenset(("db_open", "db_exec", "db_query", "db_close"))
_HTTP_BUILTINS = frozenset(("http_listen", "http_accept_request", "http_respond", "http_close"))

def _emit_list_dir_runtime(lines):
    """Append the list_dir runtime (only for list_dir programs)."""
    lines.append("/* list_dir (M5 slice): sorted entry names, names only, . and .. excluded,")
    lines.append("   cap 4096 (over-cap fails, never truncates); missing / regular-file /")
    lines.append("   empty path returns the error value list_dir_failed, mirroring the seed")
    lines.append("   VM and the owned backend. No workspace confinement in the C seed (same")
    lines.append("   documented divergence as read_file/db_*); the Rust host builtin is")
    lines.append("   capability-gated and workspace-confined. Windows uses FindFirstFileA")
    lines.append("   so emitted C compiles under MSVC (no dirent.h); an empty directory is")
    lines.append("   a successful empty list there too. Emitted only for list_dir programs. */")
    lines.append("#ifdef _WIN32")
    lines.append("#ifndef WIN32_LEAN_AND_MEAN")
    lines.append("#define WIN32_LEAN_AND_MEAN")
    lines.append("#endif")
    lines.append("#include <windows.h>")
    lines.append("#else")
    lines.append("#include <dirent.h>")
    lines.append("#endif")
    lines.append("#define ZEPA_LIST_DIR_MAX 4096")
    lines.append("static int list_dir_name_compare(const void *a, const void *b) { return strcmp(*(char *const *)a, *(char *const *)b); }")
    lines.append("static value *list_dir_value(const char *path) {")
    lines.append("  if (path == NULL || path[0] == 0) return verr(\"list_dir_failed\");")
    lines.append("  char **names = NULL;")
    lines.append("  size_t count = 0;")
    lines.append("  size_t cap = 0;")
    lines.append("  int failed = 0;")
    lines.append("#ifdef _WIN32")
    lines.append("  size_t plen = strlen(path);")
    lines.append("  char *pattern = (char *)malloc(plen + 3);")
    lines.append("  if (pattern == NULL) return verr(\"list_dir_failed\");")
    lines.append("  memcpy(pattern, path, plen);")
    lines.append("  if (pattern[plen - 1] != '/' && pattern[plen - 1] != '\\\\') pattern[plen++] = '/';")
    lines.append("  pattern[plen++] = '*';")
    lines.append("  pattern[plen] = 0;")
    lines.append("  WIN32_FIND_DATAA data;")
    lines.append("  HANDLE handle = FindFirstFileA(pattern, &data);")
    lines.append("  free(pattern);")
    lines.append("  if (handle == INVALID_HANDLE_VALUE) { DWORD attrs = GetFileAttributesA(path); if (attrs != INVALID_FILE_ATTRIBUTES && (attrs & FILE_ATTRIBUTE_DIRECTORY) != 0) return vlist(); return verr(\"list_dir_failed\"); }")
    lines.append("  do {")
    lines.append("    const char *entry_name = data.cFileName;")
    lines.append("#else")
    lines.append("  DIR *dir = opendir(path);")
    lines.append("  if (dir == NULL) return verr(\"list_dir_failed\");")
    lines.append("  struct dirent *entry;")
    lines.append("  while (!failed && (entry = readdir(dir)) != NULL) {")
    lines.append("    const char *entry_name = entry->d_name;")
    lines.append("#endif")
    lines.append("    if (strcmp(entry_name, \".\") != 0 && strcmp(entry_name, \"..\") != 0) {")
    lines.append("      if (count >= ZEPA_LIST_DIR_MAX) { failed = 1; break; }")
    lines.append("      if (count == cap) { cap = cap ? cap * 2 : 16; char **grown = (char **)realloc(names, sizeof(char *) * cap); if (grown == NULL) { failed = 1; break; } names = grown; }")
    lines.append("      size_t name_len = strlen(entry_name);")
    lines.append("      names[count] = (char *)malloc(name_len + 1);")
    lines.append("      if (names[count] == NULL) { failed = 1; break; }")
    lines.append("      memcpy(names[count], entry_name, name_len + 1);")
    lines.append("      count++;")
    lines.append("    }")
    lines.append("#ifdef _WIN32")
    lines.append("  } while (!failed && FindNextFileA(handle, &data));")
    lines.append("  FindClose(handle);")
    lines.append("#else")
    lines.append("  }")
    lines.append("  closedir(dir);")
    lines.append("#endif")
    lines.append("  if (failed) { size_t i; for (i = 0; i < count; ++i) free(names[i]); free(names); return verr(\"list_dir_failed\"); }")
    lines.append("  if (count > 1) qsort(names, count, sizeof(char *), list_dir_name_compare);")
    lines.append("  value *out = vlist();")
    lines.append("  size_t i;")
    lines.append("  for (i = 0; i < count; ++i) { list_push(out, vstr(names[i])); free(names[i]); }")
    lines.append("  free(names);")
    lines.append("  return out;")
    lines.append("}")
    lines.append("")

def _emit_process_runtime(lines):
    """Append the process_run runtime (only for process_run programs)."""
    lines.append("/* process_run (M5 exec slice): direct exec, NO shell, mirroring the")
    lines.append("   reference evaluator process_run semantics:")
    lines.append("   capability-gated by ZEPA_UNTRUSTED=1 (legacy ZAP_UNTRUSTED=1),")
    lines.append("   stdin from the null device, stdout/stderr captured separately,")
    lines.append("   deadline with process-group/tree kill (default 10000 ms;")
    lines.append("   process_run(cmd, args, timeout_ms) arg wins, else env")
    lines.append("   ZEPA_PROCESS_TIMEOUT_MS, cap 3600000 ms), 1 MiB cap per")
    lines.append("   stream, non-UTF-8 output rejected. Result map fields are")
    lines.append("   status/success/stdout/stderr, exactly as in Rust. Emitted only")
    lines.append("   for programs that call process_run. */")
    lines.append("#define ZEPA_PROCESS_OUTPUT_MAX 1048576")
    lines.append("#define ZEPA_PROCESS_TIMEOUT_DEFAULT_MS 10000")
    lines.append("#define ZEPA_PROCESS_TIMEOUT_MAX_MS 3600000")
    lines.append("typedef struct { char *data; size_t len; size_t cap; int exceeded; } zpr_buf;")
    lines.append("typedef struct { long status; int success; zpr_buf out; zpr_buf err; } zpr_result;")
    lines.append("static int zpr_untrusted(void) {")
    lines.append("  const char *v = getenv(\"ZEPA_UNTRUSTED\");")
    lines.append("  if (v != NULL) return strcmp(v, \"1\") == 0;")
    lines.append("  v = getenv(\"ZAP_UNTRUSTED\");")
    lines.append("  return v != NULL && strcmp(v, \"1\") == 0;")
    lines.append("}")
    lines.append("static int zpr_timeout_ms(int has_requested, long requested_ms, long *out_ms, char *errbuf, size_t errcap) {")
    lines.append("  /* Deadline: explicit timeout_ms arg wins, else env")
    lines.append("     ZEPA_PROCESS_TIMEOUT_MS (legacy ZAP_...), else 10000 ms.")
    lines.append("     Valid range 1..ZEPA_PROCESS_TIMEOUT_MAX_MS. Mirrors the Rust")
    lines.append("     process_timeout_ms helper exactly, messages included. */")
    lines.append("  if (has_requested) {")
    lines.append("    if (requested_ms < 1 || requested_ms > ZEPA_PROCESS_TIMEOUT_MAX_MS) {")
    lines.append("      snprintf(errbuf, errcap, \"process_run expects a positive integer timeout_ms up to 3600000\");")
    lines.append("      return -1;")
    lines.append("    }")
    lines.append("    *out_ms = requested_ms;")
    lines.append("    return 0;")
    lines.append("  }")
    lines.append("  const char *v = getenv(\"ZEPA_PROCESS_TIMEOUT_MS\");")
    lines.append("  if (v == NULL) v = getenv(\"ZAP_PROCESS_TIMEOUT_MS\");")
    lines.append("  if (v == NULL) { *out_ms = ZEPA_PROCESS_TIMEOUT_DEFAULT_MS; return 0; }")
    lines.append("  long parsed = 0;")
    lines.append("  if (*v == 0) {")
    lines.append("    snprintf(errbuf, errcap, \"process_run ZEPA_PROCESS_TIMEOUT_MS must be a positive integer up to 3600000\");")
    lines.append("    return -1;")
    lines.append("  }")
    lines.append("  for (const char *p = v; *p; p++) {")
    lines.append("    if (*p < '0' || *p > '9') {")
    lines.append("      snprintf(errbuf, errcap, \"process_run ZEPA_PROCESS_TIMEOUT_MS must be a positive integer up to 3600000\");")
    lines.append("      return -1;")
    lines.append("    }")
    lines.append("    parsed = parsed * 10 + (*p - '0');")
    lines.append("    if (parsed > ZEPA_PROCESS_TIMEOUT_MAX_MS) {")
    lines.append("      snprintf(errbuf, errcap, \"process_run ZEPA_PROCESS_TIMEOUT_MS must be a positive integer up to 3600000\");")
    lines.append("      return -1;")
    lines.append("    }")
    lines.append("  }")
    lines.append("  if (parsed < 1) {")
    lines.append("    snprintf(errbuf, errcap, \"process_run ZEPA_PROCESS_TIMEOUT_MS must be a positive integer up to 3600000\");")
    lines.append("    return -1;")
    lines.append("  }")
    lines.append("  *out_ms = parsed;")
    lines.append("  return 0;")
    lines.append("}")
    lines.append("static void zpr_timeout_error(char *errbuf, size_t errcap, long timeout_ms) {")
    lines.append("  if (timeout_ms % 1000 == 0) snprintf(errbuf, errcap, \"process_run exceeded the %ld second limit\", timeout_ms / 1000);")
    lines.append("  else snprintf(errbuf, errcap, \"process_run exceeded the %ld millisecond limit\", timeout_ms);")
    lines.append("}")
    lines.append("static void zpr_buf_init(zpr_buf *b) { b->data = NULL; b->len = 0; b->cap = 0; b->exceeded = 0; }")
    lines.append("static void zpr_buf_free(zpr_buf *b) { free(b->data); b->data = NULL; b->len = 0; b->cap = 0; }")
    lines.append("static int zpr_buf_append(zpr_buf *b, const char *chunk, size_t n) {")
    lines.append("  if (b->len >= ZEPA_PROCESS_OUTPUT_MAX) { if (n > 0) b->exceeded = 1; return 1; }")
    lines.append("  if (n > ZEPA_PROCESS_OUTPUT_MAX - b->len) { b->exceeded = 1; n = ZEPA_PROCESS_OUTPUT_MAX - b->len; }")
    lines.append("  if (b->len + n + 1 > b->cap) {")
    lines.append("    size_t cap = b->cap ? b->cap : 8192;")
    lines.append("    while (cap < b->len + n + 1) cap *= 2;")
    lines.append("    char *next = (char *)realloc(b->data, cap);")
    lines.append("    if (next == NULL) return 0;")
    lines.append("    b->data = next; b->cap = cap;")
    lines.append("  }")
    lines.append("  memcpy(b->data + b->len, chunk, n);")
    lines.append("  b->len += n;")
    lines.append("  b->data[b->len] = 0;")
    lines.append("  return 1;")
    lines.append("}")
    lines.append("static const char *zpr_buf_text(zpr_buf *b) { return b->data ? b->data : \"\"; }")
    lines.append("static int zpr_utf8_valid(const unsigned char *s, size_t n) {")
    lines.append("  size_t i = 0;")
    lines.append("  while (i < n) {")
    lines.append("    unsigned char c = s[i];")
    lines.append("    size_t extra; unsigned long cp; unsigned long min_cp;")
    lines.append("    if (c < 0x80) { i++; continue; }")
    lines.append("    if ((c & 0xE0) == 0xC0) { extra = 1; cp = c & 0x1F; min_cp = 0x80; }")
    lines.append("    else if ((c & 0xF0) == 0xE0) { extra = 2; cp = c & 0x0F; min_cp = 0x800; }")
    lines.append("    else if ((c & 0xF8) == 0xF0) { extra = 3; cp = c & 0x07; min_cp = 0x10000; }")
    lines.append("    else return 0;")
    lines.append("    if (i + extra >= n) return 0;")
    lines.append("    for (size_t k = 1; k <= extra; k++) {")
    lines.append("      unsigned char cc = s[i + k];")
    lines.append("      if ((cc & 0xC0) != 0x80) return 0;")
    lines.append("      cp = (cp << 6) | (cc & 0x3F);")
    lines.append("    }")
    lines.append("    if (cp < min_cp || cp > 0x10FFFF || (cp >= 0xD800 && cp <= 0xDFFF)) return 0;")
    lines.append("    i += extra + 1;")
    lines.append("  }")
    lines.append("  return 1;")
    lines.append("}")
    lines.append("static int zpr_finish(zpr_result *res, char *errbuf, size_t errcap) {")
    lines.append("  if (res->out.exceeded || res->err.exceeded) {")
    lines.append("    snprintf(errbuf, errcap, \"process_run output exceeds the %d byte limit\", ZEPA_PROCESS_OUTPUT_MAX);")
    lines.append("    return -1;")
    lines.append("  }")
    lines.append("  if (!zpr_utf8_valid((const unsigned char *)zpr_buf_text(&res->out), res->out.len)) {")
    lines.append("    snprintf(errbuf, errcap, \"process_run stdout is not UTF-8\");")
    lines.append("    return -1;")
    lines.append("  }")
    lines.append("  if (!zpr_utf8_valid((const unsigned char *)zpr_buf_text(&res->err), res->err.len)) {")
    lines.append("    snprintf(errbuf, errcap, \"process_run stderr is not UTF-8\");")
    lines.append("    return -1;")
    lines.append("  }")
    lines.append("  return 0;")
    lines.append("}")
    lines.append("#ifdef _WIN32")
    lines.append("#ifndef WIN32_LEAN_AND_MEAN")
    lines.append("#define WIN32_LEAN_AND_MEAN")
    lines.append("#endif")
    lines.append("#include <windows.h>")
    lines.append("typedef struct { HANDLE pipe; zpr_buf *buf; int oom; } zpr_reader;")
    lines.append("static DWORD WINAPI zpr_reader_main(LPVOID arg) {")
    lines.append("  zpr_reader *r = (zpr_reader *)arg;")
    lines.append("  char chunk[8192]; DWORD got = 0;")
    lines.append("  while (ReadFile(r->pipe, chunk, sizeof(chunk), &got, NULL) && got > 0) {")
    lines.append("    if (!zpr_buf_append(r->buf, chunk, (size_t)got)) { r->oom = 1; break; }")
    lines.append("  }")
    lines.append("  return 0;")
    lines.append("}")
    lines.append("static int zpr_cmdline_append(char **buf, size_t *len, size_t *cap, const char *arg, int first) {")
    lines.append("  /* Windows command-line quoting (CreateProcess, no shell): quote")
    lines.append("     when empty or containing space/tab/quote; backslashes before a")
    lines.append("     quote or the closing quote are doubled. */")
    lines.append("  int quote = arg[0] == 0;")
    lines.append("  for (const char *p = arg; *p; p++) if (*p == ' ' || *p == '\\t' || *p == '\"') quote = 1;")
    lines.append("  size_t need = *len + strlen(arg) * 2 + 4;")
    lines.append("  if (need > *cap) {")
    lines.append("    size_t next_cap = *cap ? *cap : 256;")
    lines.append("    while (next_cap < need) next_cap *= 2;")
    lines.append("    char *next = (char *)realloc(*buf, next_cap);")
    lines.append("    if (next == NULL) return 0;")
    lines.append("    *buf = next; *cap = next_cap;")
    lines.append("  }")
    lines.append("  char *w = *buf + *len;")
    lines.append("  if (!first) *w++ = ' ';")
    lines.append("  if (quote) *w++ = '\"';")
    lines.append("  size_t slashes = 0;")
    lines.append("  for (const char *p = arg; *p; p++) {")
    lines.append("    if (*p == '\\\\') { slashes++; continue; }")
    lines.append("    if (*p == '\"') {")
    lines.append("      for (size_t k = 0; k < slashes * 2 + 1; k++) *w++ = '\\\\';")
    lines.append("      *w++ = '\"';")
    lines.append("    } else {")
    lines.append("      for (size_t k = 0; k < slashes; k++) *w++ = '\\\\';")
    lines.append("      *w++ = *p;")
    lines.append("    }")
    lines.append("    slashes = 0;")
    lines.append("  }")
    lines.append("  if (quote) { for (size_t k = 0; k < slashes * 2; k++) *w++ = '\\\\'; *w++ = '\"'; }")
    lines.append("  else { for (size_t k = 0; k < slashes; k++) *w++ = '\\\\'; }")
    lines.append("  *w = 0;")
    lines.append("  *len = (size_t)(w - *buf);")
    lines.append("  return 1;")
    lines.append("}")
    lines.append("static int zpr_run(const char *command, char **argv, int argc, long timeout_ms, zpr_result *res, char *errbuf, size_t errcap) {")
    lines.append("  (void)argc;")
    lines.append("  char *cmdline = NULL; size_t cmdlen = 0; size_t cmdcap = 0;")
    lines.append("  for (int i = 0; argv[i] != NULL; i++) {")
    lines.append("    if (!zpr_cmdline_append(&cmdline, &cmdlen, &cmdcap, argv[i], i == 0)) {")
    lines.append("      free(cmdline);")
    lines.append("      snprintf(errbuf, errcap, \"process_run failed to start: out of memory\");")
    lines.append("      return -1;")
    lines.append("    }")
    lines.append("  }")
    lines.append("  SECURITY_ATTRIBUTES sa; sa.nLength = sizeof(sa); sa.lpSecurityDescriptor = NULL; sa.bInheritHandle = TRUE;")
    lines.append("  HANDLE out_read = NULL, out_write = NULL, err_read = NULL, err_write = NULL;")
    lines.append("  HANDLE nul = CreateFileA(\"NUL\", GENERIC_READ, FILE_SHARE_READ | FILE_SHARE_WRITE, &sa, OPEN_EXISTING, 0, NULL);")
    lines.append("  if (nul == INVALID_HANDLE_VALUE || !CreatePipe(&out_read, &out_write, &sa, 0) || !CreatePipe(&err_read, &err_write, &sa, 0)) {")
    lines.append("    snprintf(errbuf, errcap, \"process_run failed to start: error %lu\", (unsigned long)GetLastError());")
    lines.append("    free(cmdline);")
    lines.append("    return -1;")
    lines.append("  }")
    lines.append("  SetHandleInformation(out_read, HANDLE_FLAG_INHERIT, 0);")
    lines.append("  SetHandleInformation(err_read, HANDLE_FLAG_INHERIT, 0);")
    lines.append("  STARTUPINFOA si; PROCESS_INFORMATION pi;")
    lines.append("  memset(&si, 0, sizeof(si)); memset(&pi, 0, sizeof(pi));")
    lines.append("  si.cb = sizeof(si);")
    lines.append("  si.dwFlags = STARTF_USESTDHANDLES;")
    lines.append("  si.hStdInput = nul; si.hStdOutput = out_write; si.hStdError = err_write;")
    lines.append("  BOOL started = CreateProcessA(NULL, cmdline, NULL, NULL, TRUE, CREATE_SUSPENDED, NULL, NULL, &si, &pi);")
    lines.append("  free(cmdline);")
    lines.append("  CloseHandle(out_write); CloseHandle(err_write); CloseHandle(nul);")
    lines.append("  if (!started) {")
    lines.append("    snprintf(errbuf, errcap, \"process_run failed to start: error %lu\", (unsigned long)GetLastError());")
    lines.append("    CloseHandle(out_read); CloseHandle(err_read);")
    lines.append("    return -1;")
    lines.append("  }")
    lines.append("  HANDLE job = CreateJobObjectA(NULL, NULL);")
    lines.append("  if (job != NULL) AssignProcessToJobObject(job, pi.hProcess);")
    lines.append("  ResumeThread(pi.hThread);")
    lines.append("  zpr_reader out_reader; out_reader.pipe = out_read; out_reader.buf = &res->out; out_reader.oom = 0;")
    lines.append("  zpr_reader err_reader; err_reader.pipe = err_read; err_reader.buf = &res->err; err_reader.oom = 0;")
    lines.append("  HANDLE threads[2];")
    lines.append("  threads[0] = CreateThread(NULL, 0, zpr_reader_main, &out_reader, 0, NULL);")
    lines.append("  threads[1] = CreateThread(NULL, 0, zpr_reader_main, &err_reader, 0, NULL);")
    lines.append("  DWORD wait = WaitForSingleObject(pi.hProcess, (DWORD)timeout_ms);")
    lines.append("  int timed_out = wait == WAIT_TIMEOUT;")
    lines.append("  if (timed_out) {")
    lines.append("    if (job != NULL) TerminateJobObject(job, 1);")
    lines.append("    TerminateProcess(pi.hProcess, 1);")
    lines.append("    WaitForSingleObject(pi.hProcess, INFINITE);")
    lines.append("  }")
    lines.append("  DWORD code = 0;")
    lines.append("  GetExitCodeProcess(pi.hProcess, &code);")
    lines.append("  WaitForMultipleObjects(2, threads, TRUE, INFINITE);")
    lines.append("  CloseHandle(threads[0]); CloseHandle(threads[1]);")
    lines.append("  CloseHandle(out_read); CloseHandle(err_read);")
    lines.append("  CloseHandle(pi.hThread); CloseHandle(pi.hProcess);")
    lines.append("  if (job != NULL) CloseHandle(job);")
    lines.append("  (void)command;")
    lines.append("  if (timed_out) {")
    lines.append("    zpr_timeout_error(errbuf, errcap, timeout_ms);")
    lines.append("    return -1;")
    lines.append("  }")
    lines.append("  if (out_reader.oom || err_reader.oom) {")
    lines.append("    snprintf(errbuf, errcap, \"process_run failed while waiting: out of memory\");")
    lines.append("    return -1;")
    lines.append("  }")
    lines.append("  res->status = (long)code;")
    lines.append("  res->success = code == 0;")
    lines.append("  return zpr_finish(res, errbuf, errcap);")
    lines.append("}")
    lines.append("#else")
    lines.append("#include <errno.h>")
    lines.append("#include <fcntl.h>")
    lines.append("#include <poll.h>")
    lines.append("#include <signal.h>")
    lines.append("#include <sys/types.h>")
    lines.append("#include <sys/wait.h>")
    lines.append("#include <time.h>")
    lines.append("#include <unistd.h>")
    lines.append("static double zpr_now(void) {")
    lines.append("  struct timespec ts;")
    lines.append("  clock_gettime(CLOCK_MONOTONIC, &ts);")
    lines.append("  return (double)ts.tv_sec + (double)ts.tv_nsec / 1000000000.0;")
    lines.append("}")
    lines.append("static int zpr_run(const char *command, char **argv, int argc, long timeout_ms, zpr_result *res, char *errbuf, size_t errcap) {")
    lines.append("  (void)argc;")
    lines.append("  int out_pipe[2]; int err_pipe[2]; int exec_pipe[2];")
    lines.append("  if (pipe(out_pipe) != 0 || pipe(err_pipe) != 0 || pipe(exec_pipe) != 0) {")
    lines.append("    snprintf(errbuf, errcap, \"process_run failed to start: %s\", strerror(errno));")
    lines.append("    return -1;")
    lines.append("  }")
    lines.append("  fcntl(exec_pipe[1], F_SETFD, FD_CLOEXEC);")
    lines.append("  pid_t pid = fork();")
    lines.append("  if (pid < 0) {")
    lines.append("    snprintf(errbuf, errcap, \"process_run failed to start: %s\", strerror(errno));")
    lines.append("    return -1;")
    lines.append("  }")
    lines.append("  if (pid == 0) {")
    lines.append("    setpgid(0, 0);")
    lines.append("    int nul = open(\"/dev/null\", O_RDONLY);")
    lines.append("    if (nul >= 0) { dup2(nul, 0); if (nul > 2) close(nul); }")
    lines.append("    dup2(out_pipe[1], 1);")
    lines.append("    dup2(err_pipe[1], 2);")
    lines.append("    close(out_pipe[0]); close(out_pipe[1]);")
    lines.append("    close(err_pipe[0]); close(err_pipe[1]);")
    lines.append("    close(exec_pipe[0]);")
    lines.append("    execvp(command, argv);")
    lines.append("    int saved = errno;")
    lines.append("    ssize_t ignored = write(exec_pipe[1], &saved, sizeof(saved));")
    lines.append("    (void)ignored;")
    lines.append("    _exit(127);")
    lines.append("  }")
    lines.append("  close(out_pipe[1]); close(err_pipe[1]); close(exec_pipe[1]);")
    lines.append("  int exec_errno = 0; size_t exec_got = 0;")
    lines.append("  while (exec_got < sizeof(exec_errno)) {")
    lines.append("    ssize_t n = read(exec_pipe[0], (char *)&exec_errno + exec_got, sizeof(exec_errno) - exec_got);")
    lines.append("    if (n == 0) break;")
    lines.append("    if (n < 0) { if (errno == EINTR) continue; break; }")
    lines.append("    exec_got += (size_t)n;")
    lines.append("  }")
    lines.append("  close(exec_pipe[0]);")
    lines.append("  if (exec_got == sizeof(exec_errno)) {")
    lines.append("    int status = 0;")
    lines.append("    while (waitpid(pid, &status, 0) < 0 && errno == EINTR) {}")
    lines.append("    close(out_pipe[0]); close(err_pipe[0]);")
    lines.append("    snprintf(errbuf, errcap, \"process_run failed to start: %s\", strerror(exec_errno));")
    lines.append("    return -1;")
    lines.append("  }")
    lines.append("  fcntl(out_pipe[0], F_SETFL, O_NONBLOCK);")
    lines.append("  fcntl(err_pipe[0], F_SETFL, O_NONBLOCK);")
    lines.append("  double deadline = zpr_now() + (double)timeout_ms / 1000.0;")
    lines.append("  int out_open = 1, err_open = 1, exited = 0, wait_status = 0, timed_out = 0, oom = 0;")
    lines.append("  while (out_open || err_open || !exited) {")
    lines.append("    if (!exited) {")
    lines.append("      pid_t done = waitpid(pid, &wait_status, WNOHANG);")
    lines.append("      if (done == pid) exited = 1;")
    lines.append("      else if (done < 0 && errno != EINTR) exited = 1;")
    lines.append("    }")
    lines.append("    if (exited && !out_open && !err_open) break;")
    lines.append("    double remain = deadline - zpr_now();")
    lines.append("    if (remain <= 0) { timed_out = 1; break; }")
    lines.append("    struct pollfd fds[2];")
    lines.append("    fds[0].fd = out_open ? out_pipe[0] : -1; fds[0].events = POLLIN; fds[0].revents = 0;")
    lines.append("    fds[1].fd = err_open ? err_pipe[0] : -1; fds[1].events = POLLIN; fds[1].revents = 0;")
    lines.append("    int timeout_ms = remain < 0.05 ? (int)(remain * 1000) + 1 : 50;")
    lines.append("    int ready = poll(fds, 2, timeout_ms);")
    lines.append("    if (ready < 0 && errno != EINTR) break;")
    lines.append("    for (int i = 0; i < 2; i++) {")
    lines.append("      if (fds[i].fd < 0 || !(fds[i].revents & (POLLIN | POLLHUP | POLLERR))) continue;")
    lines.append("      char chunk[8192];")
    lines.append("      ssize_t n = read(fds[i].fd, chunk, sizeof(chunk));")
    lines.append("      if (n > 0) {")
    lines.append("        if (!zpr_buf_append(i == 0 ? &res->out : &res->err, chunk, (size_t)n)) oom = 1;")
    lines.append("      } else if (n == 0 || (errno != EAGAIN && errno != EINTR)) {")
    lines.append("        if (i == 0) out_open = 0; else err_open = 0;")
    lines.append("      }")
    lines.append("    }")
    lines.append("  }")
    lines.append("  if (timed_out) {")
    lines.append("    kill(-pid, SIGKILL);")
    lines.append("    kill(pid, SIGKILL);")
    lines.append("    if (!exited) { while (waitpid(pid, &wait_status, 0) < 0 && errno == EINTR) {} }")
    lines.append("    close(out_pipe[0]); close(err_pipe[0]);")
    lines.append("    zpr_timeout_error(errbuf, errcap, timeout_ms);")
    lines.append("    return -1;")
    lines.append("  }")
    lines.append("  close(out_pipe[0]); close(err_pipe[0]);")
    lines.append("  if (oom) {")
    lines.append("    snprintf(errbuf, errcap, \"process_run failed while waiting: out of memory\");")
    lines.append("    return -1;")
    lines.append("  }")
    lines.append("  if (WIFEXITED(wait_status)) {")
    lines.append("    res->status = WEXITSTATUS(wait_status);")
    lines.append("    res->success = res->status == 0;")
    lines.append("  } else {")
    lines.append("    res->status = -1;")
    lines.append("    res->success = 0;")
    lines.append("  }")
    lines.append("  return zpr_finish(res, errbuf, errcap);")
    lines.append("}")
    lines.append("#endif")
    lines.append("static value *process_run_builtin(value *command_value, value *args_value, value *timeout_value) {")
    lines.append("  if (zpr_untrusted()) zepa_fail(\"process execution is disabled in untrusted mode; grant the capability in a trusted host policy\");")
    lines.append("  if (command_value->kind != VK_STR) zepa_fail(\"process_run expects a text command\");")
    lines.append("  if (args_value->kind != VK_LIST || args_value->count > 1024) zepa_fail(\"process_run expects a list of text arguments\");")
    lines.append("  long timeout_ms = 0;")
    lines.append("  char timeout_err[512];")
    lines.append("  if (timeout_value != NULL) {")
    lines.append("    if (timeout_value->kind != VK_NUM) zepa_fail(\"process_run expects a positive integer timeout_ms up to 3600000\");")
    lines.append("    const char *timeout_text = timeout_value->str ? timeout_value->str : \"\";")
    lines.append("    char *timeout_end = NULL;")
    lines.append("    long parsed_ms = strtol(timeout_text, &timeout_end, 10);")
    lines.append("    if (timeout_end == timeout_text || *timeout_end != 0) zepa_fail(\"process_run expects a positive integer timeout_ms up to 3600000\");")
    lines.append("    if (zpr_timeout_ms(1, parsed_ms, &timeout_ms, timeout_err, sizeof(timeout_err)) != 0) zepa_fail(timeout_err);")
    lines.append("  } else if (zpr_timeout_ms(0, 0, &timeout_ms, timeout_err, sizeof(timeout_err)) != 0) zepa_fail(timeout_err);")
    lines.append("  char **argv = (char **)malloc(sizeof(char *) * (size_t)(args_value->count + 2));")
    lines.append("  if (argv == NULL) zepa_fail(\"process_run failed to start: out of memory\");")
    lines.append("  argv[0] = command_value->str ? command_value->str : \"\";")
    lines.append("  for (int i = 0; i < args_value->count; i++) {")
    lines.append("    if (args_value->items[i]->kind != VK_STR) { free(argv); zepa_fail(\"process_run expects a list of text arguments\"); }")
    lines.append("    argv[i + 1] = args_value->items[i]->str ? args_value->items[i]->str : \"\";")
    lines.append("  }")
    lines.append("  argv[args_value->count + 1] = NULL;")
    lines.append("  zpr_result res; res.status = -1; res.success = 0; zpr_buf_init(&res.out); zpr_buf_init(&res.err);")
    lines.append("  char errbuf[512];")
    lines.append("  int rc = zpr_run(argv[0], argv, args_value->count, timeout_ms, &res, errbuf, sizeof(errbuf));")
    lines.append("  free(argv);")
    lines.append("  if (rc != 0) { zpr_buf_free(&res.out); zpr_buf_free(&res.err); zepa_fail(errbuf); }")
    lines.append("  value *out = vmap();")
    lines.append("  char status_text[32]; snprintf(status_text, sizeof(status_text), \"%ld\", res.status);")
    lines.append("  map_set(out, \"status\", vnum(status_text));")
    lines.append("  map_set(out, \"success\", vbool(res.success));")
    lines.append("  map_set(out, \"stdout\", vstr(zpr_buf_text(&res.out)));")
    lines.append("  map_set(out, \"stderr\", vstr(zpr_buf_text(&res.err)));")
    lines.append("  zpr_buf_free(&res.out); zpr_buf_free(&res.err);")
    lines.append("  return out;")
    lines.append("}")


def _emit_http_runtime(lines):
    """Append the http_* socket runtime (only for http-using programs)."""
    lines.append("typedef value *zhttp_value;")
    lines.append("static int zhttp_is_text(zhttp_value v) { return v->kind == VK_STR; }")
    lines.append("static const char *zhttp_text(zhttp_value v) { return v->str ? v->str : \"\"; }")
    lines.append("static int zhttp_is_number(zhttp_value v) { return v->kind == VK_NUM; }")
    lines.append("static long zhttp_number(zhttp_value v) { return atol(v->str ? v->str : \"0\"); }")
    lines.append("static zhttp_value zhttp_from_number(long n) { char buf[32]; snprintf(buf, sizeof(buf), \"%ld\", n); return vnum(buf); }")
    lines.append("static zhttp_value zhttp_from_text(const char *s) { return vstr(s); }")
    lines.append("static zhttp_value zhttp_make_map(void) { return vmap(); }")
    lines.append("static void zhttp_map_put(zhttp_value map, const char *key, zhttp_value val) { map_set(map, key, val); }")
    lines.append("static int zhttp_map_has(zhttp_value map, const char *key) { return map_find(map, key) >= 0; }")
    lines.append("/* http_* socket primitives (batch6 web/db): seed-only primitives")
    lines.append("   under the Rust web_serve surface. http_listen(port) binds")
    lines.append("   127.0.0.1 only (like Rust web_serve) and returns")
    lines.append("   {ok, handle, port, address, error}; port 0 picks an ephemeral")
    lines.append("   port, reported back. http_accept_request(handle) blocks for one")
    lines.append("   connection, parses one HTTP request with the Rust web_parse_request")
    lines.append("   limits (65536 byte cap, HTTP/1.0|1.1, lowercase header names,")
    lines.append("   duplicate/transfer-encoding rejection, content-length body,")
    lines.append("   safe absolute path, 2s read/write timeouts) and returns")
    lines.append("   {ok, conn, method, path, query, headers, body, error,")
    lines.append("   parse_error}; on a parse error ok=0 and parse_error=1 but conn")
    lines.append("   stays open so the caller can answer 400. http_respond(conn,")
    lines.append("   response_text) sends the raw response and closes the connection.")
    lines.append("   http_close(handle) closes a listener (or connection). Handles are")
    lines.append("   never reused (max 64 sockets per process). Errors are result-map")
    lines.append("   fields, never zepa_fail, except argument type errors. Windows")
    lines.append("   links ws2_32 (marker: ZEPA_HTTP_WS2_LINK). */")
    lines.append("#if defined(_WIN32)")
    lines.append("#include <winsock2.h>")
    lines.append("#include <ws2tcpip.h>")
    lines.append("#ifdef _MSC_VER")
    lines.append("#pragma comment(lib, \"ws2_32.lib\")")
    lines.append("#endif")
    lines.append("typedef SOCKET zhttp_socket;")
    lines.append("#define ZHTTP_INVALID INVALID_SOCKET")
    lines.append("#else")
    lines.append("#include <sys/socket.h>")
    lines.append("#include <netinet/in.h>")
    lines.append("#include <arpa/inet.h>")
    lines.append("#include <errno.h>")
    lines.append("typedef int zhttp_socket;")
    lines.append("#define ZHTTP_INVALID (-1)")
    lines.append("#endif")
    lines.append("#define ZHTTP_MAX_SOCKETS 64")
    lines.append("#define ZHTTP_MAX_REQUEST 65536")
    lines.append("static zhttp_socket zhttp_sockets[ZHTTP_MAX_SOCKETS];")
    lines.append("static int zhttp_socket_kind[ZHTTP_MAX_SOCKETS];")
    lines.append("static int zhttp_next_handle = 0;")
    lines.append("static int zhttp_started = 0;")
    lines.append("static char zhttp_errbuf[512];")
    lines.append("static int zhttp_start(void) {")
    lines.append("  if (zhttp_started) return 1;")
    lines.append("#if defined(_WIN32)")
    lines.append("  WSADATA data;")
    lines.append("  if (WSAStartup(MAKEWORD(2, 2), &data) != 0) return 0;")
    lines.append("#endif")
    lines.append("  zhttp_started = 1;")
    lines.append("  return 1;")
    lines.append("}")
    lines.append("static const char *zhttp_os_error(void) {")
    lines.append("#if defined(_WIN32)")
    lines.append("  snprintf(zhttp_errbuf, sizeof(zhttp_errbuf), \"winsock error %d\", WSAGetLastError());")
    lines.append("  return zhttp_errbuf;")
    lines.append("#else")
    lines.append("  return strerror(errno);")
    lines.append("#endif")
    lines.append("}")
    lines.append("static void zhttp_close_socket(zhttp_socket sock) {")
    lines.append("#if defined(_WIN32)")
    lines.append("  closesocket(sock);")
    lines.append("#else")
    lines.append("  close(sock);")
    lines.append("#endif")
    lines.append("}")
    lines.append("static int zhttp_register(zhttp_socket sock, int kind) {")
    lines.append("  if (zhttp_next_handle >= ZHTTP_MAX_SOCKETS) return 0;")
    lines.append("  zhttp_next_handle += 1;")
    lines.append("  zhttp_sockets[zhttp_next_handle - 1] = sock;")
    lines.append("  zhttp_socket_kind[zhttp_next_handle - 1] = kind;")
    lines.append("  return zhttp_next_handle;")
    lines.append("}")
    lines.append("static zhttp_socket zhttp_lookup(long handle, int kind) {")
    lines.append("  if (handle < 1 || handle > zhttp_next_handle) return ZHTTP_INVALID;")
    lines.append("  if (zhttp_socket_kind[handle - 1] != kind) return ZHTTP_INVALID;")
    lines.append("  return zhttp_sockets[handle - 1];")
    lines.append("}")
    lines.append("static zhttp_value zhttp_result(int ok, const char *error) {")
    lines.append("  zhttp_value out = zhttp_make_map();")
    lines.append("  zhttp_map_put(out, \"ok\", zhttp_from_number(ok ? 1 : 0));")
    lines.append("  zhttp_map_put(out, \"error\", zhttp_from_text(error ? error : \"\"));")
    lines.append("  return out;")
    lines.append("}")
    lines.append("static zhttp_value zepa_http_listen(zhttp_value port_value) {")
    lines.append("  zhttp_socket sock;")
    lines.append("  struct sockaddr_in address;")
    lines.append("  long port;")
    lines.append("  int handle;")
    lines.append("  if (!zhttp_is_number(port_value)) zepa_fail(\"http_listen expects a numeric port\");")
    lines.append("  port = zhttp_number(port_value);")
    lines.append("  if (port < 0 || port > 65535) {")
    lines.append("    zhttp_value out = zhttp_result(0, \"http_listen expects a numeric port from 0 to 65535\");")
    lines.append("    zhttp_map_put(out, \"handle\", zhttp_from_number(0));")
    lines.append("    zhttp_map_put(out, \"port\", zhttp_from_number(0));")
    lines.append("    zhttp_map_put(out, \"address\", zhttp_from_text(\"\"));")
    lines.append("    return out;")
    lines.append("  }")
    lines.append("  if (!zhttp_start()) {")
    lines.append("    zhttp_value out = zhttp_result(0, \"http_listen failed to start winsock\");")
    lines.append("    zhttp_map_put(out, \"handle\", zhttp_from_number(0));")
    lines.append("    zhttp_map_put(out, \"port\", zhttp_from_number(0));")
    lines.append("    zhttp_map_put(out, \"address\", zhttp_from_text(\"\"));")
    lines.append("    return out;")
    lines.append("  }")
    lines.append("  sock = socket(AF_INET, SOCK_STREAM, 0);")
    lines.append("  if (sock == ZHTTP_INVALID) {")
    lines.append("    zhttp_value out = zhttp_result(0, zhttp_os_error());")
    lines.append("    zhttp_map_put(out, \"handle\", zhttp_from_number(0));")
    lines.append("    zhttp_map_put(out, \"port\", zhttp_from_number(0));")
    lines.append("    zhttp_map_put(out, \"address\", zhttp_from_text(\"\"));")
    lines.append("    return out;")
    lines.append("  }")
    lines.append("#if !defined(_WIN32)")
    lines.append("  { int reuse = 1; setsockopt(sock, SOL_SOCKET, SO_REUSEADDR, &reuse, sizeof(reuse)); }")
    lines.append("#endif")
    lines.append("  memset(&address, 0, sizeof(address));")
    lines.append("  address.sin_family = AF_INET;")
    lines.append("  address.sin_addr.s_addr = htonl(0x7f000001UL);")
    lines.append("  address.sin_port = htons((unsigned short)port);")
    lines.append("  if (bind(sock, (struct sockaddr *)&address, sizeof(address)) != 0 || listen(sock, 128) != 0) {")
    lines.append("    const char *message = zhttp_os_error();")
    lines.append("    zhttp_value out = zhttp_result(0, message);")
    lines.append("    zhttp_close_socket(sock);")
    lines.append("    zhttp_map_put(out, \"handle\", zhttp_from_number(0));")
    lines.append("    zhttp_map_put(out, \"port\", zhttp_from_number(0));")
    lines.append("    zhttp_map_put(out, \"address\", zhttp_from_text(\"\"));")
    lines.append("    return out;")
    lines.append("  }")
    lines.append("#if defined(_WIN32)")
    lines.append("  { int length = (int)sizeof(address); getsockname(sock, (struct sockaddr *)&address, &length); }")
    lines.append("#else")
    lines.append("  { socklen_t length = sizeof(address); getsockname(sock, (struct sockaddr *)&address, &length); }")
    lines.append("#endif")
    lines.append("  handle = zhttp_register(sock, 1);")
    lines.append("  if (handle == 0) {")
    lines.append("    zhttp_value out = zhttp_result(0, \"http_listen failed: socket handle space exhausted\");")
    lines.append("    zhttp_close_socket(sock);")
    lines.append("    zhttp_map_put(out, \"handle\", zhttp_from_number(0));")
    lines.append("    zhttp_map_put(out, \"port\", zhttp_from_number(0));")
    lines.append("    zhttp_map_put(out, \"address\", zhttp_from_text(\"\"));")
    lines.append("    return out;")
    lines.append("  }")
    lines.append("  { long bound_port = (long)ntohs(address.sin_port);")
    lines.append("    char address_text[64];")
    lines.append("    zhttp_value out = zhttp_result(1, \"\");")
    lines.append("    snprintf(address_text, sizeof(address_text), \"127.0.0.1:%ld\", bound_port);")
    lines.append("    zhttp_map_put(out, \"handle\", zhttp_from_number(handle));")
    lines.append("    zhttp_map_put(out, \"port\", zhttp_from_number(bound_port));")
    lines.append("    zhttp_map_put(out, \"address\", zhttp_from_text(address_text));")
    lines.append("    return out; }")
    lines.append("}")
    lines.append("static int zhttp_utf8_valid(const unsigned char *text, size_t len) {")
    lines.append("  size_t i = 0;")
    lines.append("  while (i < len) {")
    lines.append("    unsigned char ch = text[i];")
    lines.append("    size_t extra;")
    lines.append("    unsigned long code;")
    lines.append("    size_t j;")
    lines.append("    if (ch < 0x80) { i += 1; continue; }")
    lines.append("    if ((ch & 0xe0) == 0xc0) { extra = 1; code = ch & 0x1f; if (code < 2) return 0; }")
    lines.append("    else if ((ch & 0xf0) == 0xe0) { extra = 2; code = ch & 0x0f; }")
    lines.append("    else if ((ch & 0xf8) == 0xf0) { extra = 3; code = ch & 0x07; }")
    lines.append("    else return 0;")
    lines.append("    if (i + extra >= len) return 0;")
    lines.append("    for (j = 1; j <= extra; ++j) {")
    lines.append("      if ((text[i + j] & 0xc0) != 0x80) return 0;")
    lines.append("      code = (code << 6) | (text[i + j] & 0x3f);")
    lines.append("    }")
    lines.append("    if (extra == 2 && code < 0x800) return 0;")
    lines.append("    if (extra == 3 && (code < 0x10000 || code > 0x10ffff)) return 0;")
    lines.append("    if (code >= 0xd800 && code <= 0xdfff) return 0;")
    lines.append("    i += extra + 1;")
    lines.append("  }")
    lines.append("  return 1;")
    lines.append("}")
    lines.append("static zhttp_value zhttp_accept_error(int conn, const char *error, int parse_error) {")
    lines.append("  zhttp_value out = zhttp_result(0, error);")
    lines.append("  zhttp_map_put(out, \"conn\", zhttp_from_number(conn));")
    lines.append("  zhttp_map_put(out, \"method\", zhttp_from_text(\"\"));")
    lines.append("  zhttp_map_put(out, \"path\", zhttp_from_text(\"\"));")
    lines.append("  zhttp_map_put(out, \"query\", zhttp_from_text(\"\"));")
    lines.append("  zhttp_map_put(out, \"headers\", zhttp_make_map());")
    lines.append("  zhttp_map_put(out, \"body\", zhttp_from_text(\"\"));")
    lines.append("  zhttp_map_put(out, \"parse_error\", zhttp_from_number(parse_error ? 1 : 0));")
    lines.append("  return out;")
    lines.append("}")
    lines.append("static zhttp_value zepa_http_accept_request(zhttp_value handle_value) {")
    lines.append("  zhttp_socket listener;")
    lines.append("  zhttp_socket conn_sock;")
    lines.append("  int conn;")
    lines.append("  char *raw;")
    lines.append("  size_t raw_len = 0;")
    lines.append("  size_t raw_cap = 8192;")
    lines.append("  size_t header_end = 0;")
    lines.append("  long content_length = 0;")
    lines.append("  zhttp_value headers;")
    lines.append("  char method[64];")
    lines.append("  char target[4096];")
    lines.append("  char *line_start;")
    lines.append("  char *headers_end;")
    lines.append("  if (!zhttp_is_number(handle_value)) zepa_fail(\"http_accept_request expects a listener handle\");")
    lines.append("  listener = zhttp_lookup(zhttp_number(handle_value), 1);")
    lines.append("  if (listener == ZHTTP_INVALID) return zhttp_accept_error(0, \"http_accept_request expects a listener handle returned by http_listen\", 0);")
    lines.append("  conn_sock = accept(listener, NULL, NULL);")
    lines.append("  if (conn_sock == ZHTTP_INVALID) return zhttp_accept_error(0, zhttp_os_error(), 0);")
    lines.append("#if defined(_WIN32)")
    lines.append("  { DWORD timeout = 2000; setsockopt(conn_sock, SOL_SOCKET, SO_RCVTIMEO, (const char *)&timeout, sizeof(timeout)); setsockopt(conn_sock, SOL_SOCKET, SO_SNDTIMEO, (const char *)&timeout, sizeof(timeout)); }")
    lines.append("#else")
    lines.append("  { struct timeval timeout; timeout.tv_sec = 2; timeout.tv_usec = 0; setsockopt(conn_sock, SOL_SOCKET, SO_RCVTIMEO, &timeout, sizeof(timeout)); setsockopt(conn_sock, SOL_SOCKET, SO_SNDTIMEO, &timeout, sizeof(timeout)); }")
    lines.append("#endif")
    lines.append("  conn = zhttp_register(conn_sock, 2);")
    lines.append("  if (conn == 0) { zhttp_close_socket(conn_sock); return zhttp_accept_error(0, \"http_accept_request failed: socket handle space exhausted\", 0); }")
    lines.append("  raw = (char *)malloc(raw_cap);")
    lines.append("  if (raw == NULL) return zhttp_accept_error(conn, \"out of memory\", 0);")
    lines.append("  while (header_end == 0) {")
    lines.append("    int got;")
    lines.append("    size_t scan;")
    lines.append("    if (raw_len + 4096 + 1 > raw_cap) { raw_cap *= 2; raw = (char *)realloc(raw, raw_cap); if (raw == NULL) return zhttp_accept_error(conn, \"out of memory\", 0); }")
    lines.append("    got = (int)recv(conn_sock, raw + raw_len, 4096, 0);")
    lines.append("    if (got < 0) { const char *message = zhttp_os_error(); zhttp_value out = zhttp_accept_error(conn, message, 1); free(raw); return out; }")
    lines.append("    if (got == 0) { free(raw); return zhttp_accept_error(conn, \"web_serve received an incomplete HTTP request\", 1); }")
    lines.append("    raw_len += (size_t)got;")
    lines.append("    if (raw_len > ZHTTP_MAX_REQUEST) { free(raw); return zhttp_accept_error(conn, \"web_serve request exceeds the 65536 byte limit\", 1); }")
    lines.append("    for (scan = 0; scan + 4 <= raw_len; ++scan) {")
    lines.append("      if (memcmp(raw + scan, \"\\r\\n\\r\\n\", 4) == 0) { header_end = scan + 4; break; }")
    lines.append("    }")
    lines.append("  }")
    lines.append("  raw[raw_len] = 0;")
    lines.append("  if (!zhttp_utf8_valid((const unsigned char *)raw, header_end)) { free(raw); return zhttp_accept_error(conn, \"web_serve request headers are not UTF-8\", 1); }")
    lines.append("  headers_end = raw + header_end - 2;")
    lines.append("  *headers_end = 0;")
    lines.append("  line_start = raw;")
    lines.append("  { char *line_end = strstr(line_start, \"\\r\\n\");")
    lines.append("    char version[64];")
    lines.append("    int fields;")
    lines.append("    if (line_end != NULL) *line_end = 0;")
    lines.append("    method[0] = 0; target[0] = 0; version[0] = 0;")
    lines.append("    fields = sscanf(line_start, \"%63s %4095s %63s\", method, target, version);")
    lines.append("    if (fields != 3 || method[0] == 0 || target[0] == 0 || (strcmp(version, \"HTTP/1.0\") != 0 && strcmp(version, \"HTTP/1.1\") != 0)) { free(raw); return zhttp_accept_error(conn, \"web_serve received a malformed HTTP request line\", 1); }")
    lines.append("    line_start = line_end ? line_end + 2 : headers_end;")
    lines.append("  }")
    lines.append("  headers = zhttp_make_map();")
    lines.append("  while (line_start < headers_end) {")
    lines.append("    char *line_end = strstr(line_start, \"\\r\\n\");")
    lines.append("    char *colon;")
    lines.append("    char *name;")
    lines.append("    char *value;")
    lines.append("    size_t i;")
    lines.append("    if (line_end == NULL) line_end = headers_end;")
    lines.append("    *line_end = 0;")
    lines.append("    if (line_start[0] != 0) {")
    lines.append("      colon = strchr(line_start, ':');")
    lines.append("      if (colon == NULL) { free(raw); return zhttp_accept_error(conn, \"web_serve received a malformed HTTP header\", 1); }")
    lines.append("      *colon = 0;")
    lines.append("      name = line_start;")
    lines.append("      value = colon + 1;")
    lines.append("      while (*name == ' ' || *name == '\\t') name += 1;")
    lines.append("      { size_t name_len = strlen(name); while (name_len > 0 && (name[name_len - 1] == ' ' || name[name_len - 1] == '\\t')) name[--name_len] = 0; }")
    lines.append("      while (*value == ' ' || *value == '\\t') value += 1;")
    lines.append("      { size_t value_len = strlen(value); while (value_len > 0 && (value[value_len - 1] == ' ' || value[value_len - 1] == '\\t')) value[--value_len] = 0; }")
    lines.append("      if (name[0] == 0) { free(raw); return zhttp_accept_error(conn, \"web_serve received an invalid HTTP header name\", 1); }")
    lines.append("      for (i = 0; name[i] != 0; ++i) {")
    lines.append("        unsigned char ch = (unsigned char)name[i];")
    lines.append("        if (ch >= 'A' && ch <= 'Z') name[i] = (char)(ch - 'A' + 'a');")
    lines.append("        else if (!((ch >= 'a' && ch <= 'z') || (ch >= '0' && ch <= '9') || ch == '-')) { free(raw); return zhttp_accept_error(conn, \"web_serve received an invalid HTTP header name\", 1); }")
    lines.append("      }")
    lines.append("      if (zhttp_map_has(headers, name)) { free(raw); return zhttp_accept_error(conn, \"web_serve received a duplicate HTTP header\", 1); }")
    lines.append("      if (strcmp(name, \"transfer-encoding\") == 0) { free(raw); return zhttp_accept_error(conn, \"web_serve does not accept transfer-encoded request bodies\", 1); }")
    lines.append("      if (strcmp(name, \"content-length\") == 0) {")
    lines.append("        char *end = NULL;")
    lines.append("        long parsed;")
    lines.append("        if (value[0] == 0) { free(raw); return zhttp_accept_error(conn, \"web_serve received an invalid content-length\", 1); }")
    lines.append("        for (i = 0; value[i] != 0; ++i) if (value[i] < '0' || value[i] > '9') { free(raw); return zhttp_accept_error(conn, \"web_serve received an invalid content-length\", 1); }")
    lines.append("        parsed = strtol(value, &end, 10);")
    lines.append("        if (end == value || *end != 0 || parsed < 0) { free(raw); return zhttp_accept_error(conn, \"web_serve received an invalid content-length\", 1); }")
    lines.append("        content_length = parsed;")
    lines.append("        if (content_length > ZHTTP_MAX_REQUEST) { free(raw); return zhttp_accept_error(conn, \"web_serve request body exceeds the 65536 byte limit\", 1); }")
    lines.append("      }")
    lines.append("      zhttp_map_put(headers, name, zhttp_from_text(value));")
    lines.append("    }")
    lines.append("    line_start = line_end + 2;")
    lines.append("  }")
    lines.append("  while (raw_len < header_end + (size_t)content_length) {")
    lines.append("    int got;")
    lines.append("    if (raw_len + 4096 + 1 > raw_cap) { raw_cap *= 2; raw = (char *)realloc(raw, raw_cap); if (raw == NULL) return zhttp_accept_error(conn, \"out of memory\", 0); }")
    lines.append("    got = (int)recv(conn_sock, raw + raw_len, 4096, 0);")
    lines.append("    if (got < 0) { const char *message = zhttp_os_error(); zhttp_value out = zhttp_accept_error(conn, message, 1); free(raw); return out; }")
    lines.append("    if (got == 0) { free(raw); return zhttp_accept_error(conn, \"web_serve received an incomplete request body\", 1); }")
    lines.append("    raw_len += (size_t)got;")
    lines.append("    if (raw_len > (size_t)ZHTTP_MAX_REQUEST + header_end) { free(raw); return zhttp_accept_error(conn, \"web_serve request exceeds the 65536 byte limit\", 1); }")
    lines.append("  }")
    lines.append("  if (!zhttp_utf8_valid((const unsigned char *)raw + header_end, (size_t)content_length)) { free(raw); return zhttp_accept_error(conn, \"web_serve request body is not UTF-8\", 1); }")
    lines.append("  { char *query_at = strchr(target, '?');")
    lines.append("    const char *query = \"\";")
    lines.append("    char *body;")
    lines.append("    zhttp_value out;")
    lines.append("    if (query_at != NULL) { *query_at = 0; query = query_at + 1; }")
    lines.append("    if (target[0] == 0 || strlen(target) > 2048 || target[0] != '/' || strstr(target, \"..\") != NULL) { free(raw); return zhttp_accept_error(conn, \"web_serve received an invalid request path\", 1); }")
    lines.append("    body = (char *)malloc((size_t)content_length + 1);")
    lines.append("    if (body == NULL) { free(raw); return zhttp_accept_error(conn, \"out of memory\", 0); }")
    lines.append("    memcpy(body, raw + header_end, (size_t)content_length);")
    lines.append("    body[content_length] = 0;")
    lines.append("    out = zhttp_result(1, \"\");")
    lines.append("    zhttp_map_put(out, \"conn\", zhttp_from_number(conn));")
    lines.append("    zhttp_map_put(out, \"method\", zhttp_from_text(method));")
    lines.append("    zhttp_map_put(out, \"path\", zhttp_from_text(target));")
    lines.append("    zhttp_map_put(out, \"query\", zhttp_from_text(query));")
    lines.append("    zhttp_map_put(out, \"headers\", headers);")
    lines.append("    zhttp_map_put(out, \"body\", zhttp_from_text(body));")
    lines.append("    zhttp_map_put(out, \"parse_error\", zhttp_from_number(0));")
    lines.append("    free(body);")
    lines.append("    free(raw);")
    lines.append("    return out; }")
    lines.append("}")
    lines.append("static zhttp_value zepa_http_respond(zhttp_value conn_value, zhttp_value response_value) {")
    lines.append("  zhttp_socket conn_sock;")
    lines.append("  const char *response;")
    lines.append("  size_t remaining;")
    lines.append("  if (!zhttp_is_number(conn_value)) zepa_fail(\"http_respond expects a connection handle\");")
    lines.append("  if (!zhttp_is_text(response_value)) zepa_fail(\"http_respond expects response text\");")
    lines.append("  conn_sock = zhttp_lookup(zhttp_number(conn_value), 2);")
    lines.append("  if (conn_sock == ZHTTP_INVALID) return zhttp_result(0, \"http_respond expects a connection handle returned by http_accept_request\");")
    lines.append("  response = zhttp_text(response_value);")
    lines.append("  remaining = strlen(response);")
    lines.append("  while (remaining > 0) {")
    lines.append("    int sent = (int)send(conn_sock, response, (int)remaining, 0);")
    lines.append("    if (sent <= 0) {")
    lines.append("      const char *message = zhttp_os_error();")
    lines.append("      zhttp_value out = zhttp_result(0, message);")
    lines.append("      zhttp_close_socket(conn_sock);")
    lines.append("      zhttp_socket_kind[zhttp_number(conn_value) - 1] = 0;")
    lines.append("      return out;")
    lines.append("    }")
    lines.append("    response += sent;")
    lines.append("    remaining -= (size_t)sent;")
    lines.append("  }")
    lines.append("  zhttp_close_socket(conn_sock);")
    lines.append("  zhttp_socket_kind[zhttp_number(conn_value) - 1] = 0;")
    lines.append("  return zhttp_result(1, \"\");")
    lines.append("}")
    lines.append("static zhttp_value zepa_http_close(zhttp_value handle_value) {")
    lines.append("  long handle;")
    lines.append("  if (!zhttp_is_number(handle_value)) zepa_fail(\"http_close expects a socket handle\");")
    lines.append("  handle = zhttp_number(handle_value);")
    lines.append("  if (handle < 1 || handle > zhttp_next_handle || zhttp_socket_kind[handle - 1] == 0) return zhttp_result(0, \"http_close expects a socket handle returned by http_listen or http_accept_request\");")
    lines.append("  zhttp_close_socket(zhttp_sockets[handle - 1]);")
    lines.append("  zhttp_socket_kind[handle - 1] = 0;")
    lines.append("  return zhttp_result(1, \"\");")
    lines.append("}")

def _emit_db_runtime(lines):
    """Append the db_* SQLite runtime (only for db-using programs)."""
    lines.append("typedef value *zepa_db_value;")
    lines.append("static int zdb_is_text(zepa_db_value v) { return v->kind == VK_STR; }")
    lines.append("static const char *zdb_text(zepa_db_value v) { return v->str ? v->str : \"\"; }")
    lines.append("static int zdb_is_list(zepa_db_value v) { return v->kind == VK_LIST; }")
    lines.append("static int zdb_list_len(zepa_db_value v) { return v->count; }")
    lines.append("static zepa_db_value zdb_list_get(zepa_db_value v, int i) { return v->items[i]; }")
    lines.append("static int zdb_is_none(zepa_db_value v) { return v->kind == VK_NONE; }")
    lines.append("static int zdb_is_bool(zepa_db_value v) { return v->kind == VK_BOOL; }")
    lines.append("static int zdb_bool_value(zepa_db_value v) { return v->str && strcmp(v->str, \"true\") == 0; }")
    lines.append("static int zdb_is_number(zepa_db_value v) { return v->kind == VK_NUM; }")
    lines.append("static long zdb_number_value(zepa_db_value v) { return atol(v->str ? v->str : \"0\"); }")
    lines.append("static long zdb_handle_number(zepa_db_value v) { return v->kind == VK_NUM ? atol(v->str ? v->str : \"0\") : 0; }")
    lines.append("static zepa_db_value zdb_from_handle(long h) { char buf[32]; snprintf(buf, sizeof(buf), \"%ld\", h); return vnum(buf); }")
    lines.append("static zepa_db_value zdb_from_number(long n) { char buf[32]; snprintf(buf, sizeof(buf), \"%ld\", n); return vnum(buf); }")
    lines.append("static zepa_db_value zdb_from_bool(int b) { return vbool(b); }")
    lines.append("static zepa_db_value zdb_from_text(const char *s) { return vstr(s); }")
    lines.append("static zepa_db_value zdb_none_value(void) { return vnone(); }")
    lines.append("static zepa_db_value zdb_make_list(void) { return vlist(); }")
    lines.append("static void zdb_list_push(zepa_db_value list, zepa_db_value item) { list_push(list, item); }")
    lines.append("static zepa_db_value zdb_make_map(void) { return vmap(); }")
    lines.append("static void zdb_map_put(zepa_db_value map, const char *key, zepa_db_value val) { map_set(map, key, val); }")
    lines.append("/* db_* SQLite linkage (mega-10 gate 38): emitted only when the program")
    lines.append("   calls a db_* builtin, so non-db binaries gain no sqlite dependency.")
    lines.append("   The sqlite3 C API is declared here (opaque handles) instead of")
    lines.append("   including <sqlite3.h>, which many toolchains lack; linking uses the")
    lines.append("   system libsqlite3 (-lsqlite3, added by compile_c when it sees this")
    lines.append("   marker: ZEPA_DB_SQLITE_LINK). Semantics mirror native stdlib_db.rs:")
    lines.append("   opaque never-reused handles (max 8 open), :memory: or a relative")
    lines.append("   .db/.sqlite/.sqlite3 path with no .. component (native binary: cwd")
    lines.append("   confinement, no workspace/capability gate -- documented divergence),")
    lines.append("   one statement per call, positional ? params only (none/number/bool/")
    lines.append("   text), db_query read-only only, db_exec no-row statements only,")
    lines.append("   REAL/BLOB/duplicate-column errors, authorizer denying ATTACH/DETACH,")
    lines.append("   vtable create/drop, readfile/writefile/load_extension and pragmas")
    lines.append("   outside the read-only introspection allowlist, host pragmas and the")
    lines.append("   same size bounds as the Rust reference. Errors are catchable via")
    lines.append("   zepa_fail. */")
    lines.append("typedef struct sqlite3 sqlite3;")
    lines.append("typedef struct sqlite3_stmt sqlite3_stmt;")
    lines.append("int sqlite3_open_v2(const char *, sqlite3 **, int, const char *);")
    lines.append("int sqlite3_close(sqlite3 *);")
    lines.append("int sqlite3_prepare_v2(sqlite3 *, const char *, int, sqlite3_stmt **, const char **);")
    lines.append("int sqlite3_step(sqlite3_stmt *);")
    lines.append("int sqlite3_finalize(sqlite3_stmt *);")
    lines.append("int sqlite3_column_count(sqlite3_stmt *);")
    lines.append("const char *sqlite3_column_name(sqlite3_stmt *, int);")
    lines.append("int sqlite3_column_type(sqlite3_stmt *, int);")
    lines.append("long long sqlite3_column_int64(sqlite3_stmt *, int);")
    lines.append("const unsigned char *sqlite3_column_text(sqlite3_stmt *, int);")
    lines.append("int sqlite3_column_bytes(sqlite3_stmt *, int);")
    lines.append("int sqlite3_bind_parameter_count(sqlite3_stmt *);")
    lines.append("const char *sqlite3_bind_parameter_name(sqlite3_stmt *, int);")
    lines.append("int sqlite3_bind_null(sqlite3_stmt *, int);")
    lines.append("int sqlite3_bind_int64(sqlite3_stmt *, int, long long);")
    lines.append("int sqlite3_bind_text(sqlite3_stmt *, int, const char *, int, void (*)(void *));")
    lines.append("int sqlite3_stmt_readonly(sqlite3_stmt *);")
    lines.append("int sqlite3_changes(sqlite3 *);")
    lines.append("long long sqlite3_last_insert_rowid(sqlite3 *);")
    lines.append("const char *sqlite3_errmsg(sqlite3 *);")
    lines.append("int sqlite3_busy_timeout(sqlite3 *, int);")
    lines.append("int sqlite3_set_authorizer(sqlite3 *, int (*)(void *, int, const char *, const char *, const char *, const char *), void *);")
    lines.append("void sqlite3_progress_handler(sqlite3 *, int, int (*)(void *), void *);")
    lines.append("#define ZDB_OK 0")
    lines.append("#define ZDB_ROW 100")
    lines.append("#define ZDB_DONE 101")
    lines.append("#define ZDB_MAX_OPEN 8")
    lines.append("static sqlite3 *zdb_conns[64];")
    lines.append("static long zdb_next_handle = 0;")
    lines.append("static int zdb_open_count = 0;")
    lines.append("static char zdb_errbuf[512];")
    lines.append("static void zdb_fail(const char *name, const char *detail) {")
    lines.append("  snprintf(zdb_errbuf, sizeof(zdb_errbuf), \"%s failed: %s\", name, detail ? detail : \"sqlite error\");")
    lines.append("  zepa_fail(zdb_errbuf);")
    lines.append("}")
    lines.append("static int zdb_ieq(const char *a, const char *b) {")
    lines.append("  if (a == NULL || b == NULL) return 0;")
    lines.append("  while (*a && *b) { char ca = *a, cb = *b; if (ca >= 'A' && ca <= 'Z') ca = (char)(ca + 32); if (cb >= 'A' && cb <= 'Z') cb = (char)(cb + 32); if (ca != cb) return 0; a++; b++; }")
    lines.append("  return *a == *b;")
    lines.append("}")
    lines.append("static int zdb_authorize(void *unused, int action, const char *arg1, const char *arg2, const char *db_name, const char *trigger) {")
    lines.append("  (void)unused; (void)db_name; (void)trigger;")
    lines.append("  if (action == 24 || action == 25 || action == 29 || action == 30) return 1;")
    lines.append("  if (action == 31 && (zdb_ieq(arg2, \"readfile\") || zdb_ieq(arg2, \"writefile\") || zdb_ieq(arg2, \"load_extension\"))) return 1;")
    lines.append("  if (action == 19) {")
    lines.append("    const char *allowed[6] = {\"table_info\", \"table_xinfo\", \"foreign_key_list\", \"index_list\", \"index_info\", \"index_xinfo\"};")
    lines.append("    int i; for (i = 0; i < 6; ++i) if (zdb_ieq(arg1, allowed[i])) return 0;")
    lines.append("    return 1;")
    lines.append("  }")
    lines.append("  return 0;")
    lines.append("}")
    lines.append("static long zdb_deadline_clock = 0;")
    lines.append("static int zdb_progress(void *unused) { (void)unused; return clock() >= zdb_deadline_clock; }")
    lines.append("static int zdb_path_ok(const char *path) {")
    lines.append("  size_t len = strlen(path);")
    lines.append("  const char *exts[3] = {\".db\", \".sqlite\", \".sqlite3\"};")
    lines.append("  int i, ext_ok = 0;")
    lines.append("  if (len == 0) return 0;")
    lines.append("  if (path[0] == '/' || path[0] == '\\\\') return 0;")
    lines.append("  if (len > 1 && path[1] == ':') return 0;")
    lines.append("  for (i = 0; path[i]; ++i) {")
    lines.append("    if ((i == 0 || path[i-1] == '/' || path[i-1] == '\\\\') && path[i] == '.' && path[i+1] == '.' && (path[i+2] == '/' || path[i+2] == '\\\\' || path[i+2] == 0)) return 0;")
    lines.append("  }")
    lines.append("  for (i = 0; i < 3; ++i) { size_t el = strlen(exts[i]); if (len > el && zdb_ieq(path + len - el, exts[i])) ext_ok = 1; }")
    lines.append("  return ext_ok;")
    lines.append("}")
    lines.append("static sqlite3 *zdb_conn(const char *name, zepa_db_value handle_value) {")
    lines.append("  long handle = zdb_handle_number(handle_value);")
    lines.append("  if (handle < 1 || handle > zdb_next_handle || handle > 64 || zdb_conns[handle - 1] == NULL) {")
    lines.append("    snprintf(zdb_errbuf, sizeof(zdb_errbuf), \"%s expects a database handle returned by db_open\", name);")
    lines.append("    if (handle >= 1 && handle <= zdb_next_handle) snprintf(zdb_errbuf, sizeof(zdb_errbuf), \"%s failed: unknown or closed database handle\", name);")
    lines.append("    zepa_fail(zdb_errbuf);")
    lines.append("  }")
    lines.append("  return zdb_conns[handle - 1];")
    lines.append("}")
    lines.append("static zepa_db_value zepa_db_open(zepa_db_value path_value) {")
    lines.append("  sqlite3 *conn = NULL;")
    lines.append("  const char *path;")
    lines.append("  int rc;")
    lines.append("  if (!zdb_is_text(path_value)) zepa_fail(\"db_open expects text path\");")
    lines.append("  path = zdb_text(path_value);")
    lines.append("  if (zdb_open_count >= ZDB_MAX_OPEN) zdb_fail(\"db_open\", \"more than 8 open databases; db_close one first\");")
    lines.append("  if (zdb_next_handle >= 64) zdb_fail(\"db_open\", \"handle space exhausted\");")
    lines.append("  if (strcmp(path, \":memory:\") != 0 && !zdb_path_ok(path)) zdb_fail(\"db_open\", \"database path must end in .db, .sqlite, or .sqlite3 (or be \\\":memory:\\\") and stay relative without ..\");")
    lines.append("  rc = sqlite3_open_v2(path, &conn, 0x2 | 0x4 | 0x10000, NULL);")
    lines.append("  if (rc != ZDB_OK || conn == NULL) { const char *msg = conn ? sqlite3_errmsg(conn) : \"out of memory\"; snprintf(zdb_errbuf, sizeof(zdb_errbuf), \"db_open failed: %s\", msg); if (conn) sqlite3_close(conn); zepa_fail(zdb_errbuf); }")
    lines.append("  sqlite3_busy_timeout(conn, 5000);")
    lines.append("  {")
    lines.append("    sqlite3_stmt *pragma_stmt = NULL;")
    lines.append("    const char *pragmas = \"PRAGMA foreign_keys = ON; PRAGMA trusted_schema = OFF; PRAGMA temp_store = MEMORY; PRAGMA mmap_size = 0; PRAGMA cache_size = -8192; PRAGMA max_page_count = 65536;\";")
    lines.append("    const char *tail = pragmas;")
    lines.append("    while (tail && *tail) {")
    lines.append("      if (sqlite3_prepare_v2(conn, tail, -1, &pragma_stmt, &tail) != ZDB_OK) break;")
    lines.append("      if (pragma_stmt) { sqlite3_step(pragma_stmt); sqlite3_finalize(pragma_stmt); pragma_stmt = NULL; }")
    lines.append("    }")
    lines.append("  }")
    lines.append("  sqlite3_set_authorizer(conn, zdb_authorize, NULL);")
    lines.append("  zdb_next_handle += 1;")
    lines.append("  zdb_conns[zdb_next_handle - 1] = conn;")
    lines.append("  zdb_open_count += 1;")
    lines.append("  return zdb_from_handle(zdb_next_handle);")
    lines.append("}")
    lines.append("static sqlite3_stmt *zdb_prepare(const char *name, sqlite3 *conn, zepa_db_value sql_value, zepa_db_value params) {")
    lines.append("  const char *sql;")
    lines.append("  const char *tail = NULL;")
    lines.append("  sqlite3_stmt *stmt = NULL;")
    lines.append("  int i, count;")
    lines.append("  long text_bytes = 0;")
    lines.append("  if (!zdb_is_text(sql_value)) { snprintf(zdb_errbuf, sizeof(zdb_errbuf), \"%s expects text SQL\", name); zepa_fail(zdb_errbuf); }")
    lines.append("  sql = zdb_text(sql_value);")
    lines.append("  if (!zdb_is_list(params)) { snprintf(zdb_errbuf, sizeof(zdb_errbuf), \"%s expects a list of parameters\", name); zepa_fail(zdb_errbuf); }")
    lines.append("  if (zdb_list_len(params) > 1024) zdb_fail(name, \"more than 1024 parameters\");")
    lines.append("  if (strlen(sql) > 65536) zdb_fail(name, \"SQL exceeds the 65536 byte limit\");")
    lines.append("  {")
    lines.append("    const char *p = sql; int blank = 1;")
    lines.append("    while (*p) { if (*p != ' ' && *p != '\\t' && *p != '\\n' && *p != '\\r') { blank = 0; break; } p++; }")
    lines.append("    if (blank) { snprintf(zdb_errbuf, sizeof(zdb_errbuf), \"%s expects a SQL statement\", name); zepa_fail(zdb_errbuf); }")
    lines.append("  }")
    lines.append("  if (sqlite3_prepare_v2(conn, sql, -1, &stmt, &tail) != ZDB_OK) zdb_fail(name, sqlite3_errmsg(conn));")
    lines.append("  if (stmt == NULL) { snprintf(zdb_errbuf, sizeof(zdb_errbuf), \"%s expects a SQL statement\", name); zepa_fail(zdb_errbuf); }")
    lines.append("  if (tail) {")
    lines.append("    const char *p = tail;")
    lines.append("    while (*p == ' ' || *p == '\\t' || *p == '\\n' || *p == '\\r' || *p == ';') p++;")
    lines.append("    if (*p) { sqlite3_finalize(stmt); zdb_fail(name, \"only one SQL statement per call\"); }")
    lines.append("  }")
    lines.append("  count = sqlite3_bind_parameter_count(stmt);")
    lines.append("  for (i = 1; i <= count; ++i) if (sqlite3_bind_parameter_name(stmt, i) != NULL) { sqlite3_finalize(stmt); zdb_fail(name, \"named parameters are not supported; use positional ? parameters\"); }")
    lines.append("  if (count != zdb_list_len(params)) {")
    lines.append("    snprintf(zdb_errbuf, sizeof(zdb_errbuf), \"%s failed: SQL expects %d parameters, got %d\", name, count, zdb_list_len(params));")
    lines.append("    sqlite3_finalize(stmt); zepa_fail(zdb_errbuf);")
    lines.append("  }")
    lines.append("  for (i = 0; i < count; ++i) {")
    lines.append("    zepa_db_value item = zdb_list_get(params, i);")
    lines.append("    int rc;")
    lines.append("    if (zdb_is_none(item)) rc = sqlite3_bind_null(stmt, i + 1);")
    lines.append("    else if (zdb_is_bool(item)) rc = sqlite3_bind_int64(stmt, i + 1, zdb_bool_value(item) ? 1 : 0);")
    lines.append("    else if (zdb_is_text(item)) {")
    lines.append("      const char *text = zdb_text(item);")
    lines.append("      text_bytes += (long)strlen(text);")
    lines.append("      if (text_bytes > 1048576) { sqlite3_finalize(stmt); zdb_fail(name, \"parameter text exceeds the 1048576 byte limit\"); }")
    lines.append("      rc = sqlite3_bind_text(stmt, i + 1, text, -1, (void (*)(void *))(-1));")
    lines.append("    } else if (zdb_is_number(item)) rc = sqlite3_bind_int64(stmt, i + 1, zdb_number_value(item));")
    lines.append("    else { sqlite3_finalize(stmt); snprintf(zdb_errbuf, sizeof(zdb_errbuf), \"%s parameters must be none, number, bool, or text\", name); zepa_fail(zdb_errbuf); rc = -1; }")
    lines.append("    if (rc != ZDB_OK) { sqlite3_finalize(stmt); zdb_fail(name, sqlite3_errmsg(conn)); }")
    lines.append("  }")
    lines.append("  zdb_deadline_clock = clock() + 10 * CLOCKS_PER_SEC;")
    lines.append("  sqlite3_progress_handler(conn, 1000, zdb_progress, NULL);")
    lines.append("  return stmt;")
    lines.append("}")
    lines.append("static zepa_db_value zepa_db_exec(zepa_db_value handle, zepa_db_value sql, zepa_db_value params) {")
    lines.append("  sqlite3 *conn = zdb_conn(\"db_exec\", handle);")
    lines.append("  sqlite3_stmt *stmt = zdb_prepare(\"db_exec\", conn, sql, params);")
    lines.append("  int rc;")
    lines.append("  zepa_db_value out;")
    lines.append("  if (sqlite3_column_count(stmt) > 0) { sqlite3_finalize(stmt); sqlite3_progress_handler(conn, 0, NULL, NULL); zdb_fail(\"db_exec\", \"statement returns rows; use db_query for SELECT (RETURNING is not supported)\"); }")
    lines.append("  rc = sqlite3_step(stmt);")
    lines.append("  sqlite3_finalize(stmt);")
    lines.append("  sqlite3_progress_handler(conn, 0, NULL, NULL);")
    lines.append("  if (rc != ZDB_DONE && rc != ZDB_ROW) zdb_fail(\"db_exec\", sqlite3_errmsg(conn));")
    lines.append("  out = zdb_make_map();")
    lines.append("  zdb_map_put(out, \"changes\", zdb_from_number(sqlite3_changes(conn)));")
    lines.append("  zdb_map_put(out, \"last_insert_id\", zdb_from_number((long)sqlite3_last_insert_rowid(conn)));")
    lines.append("  return out;")
    lines.append("}")
    lines.append("static zepa_db_value zepa_db_query(zepa_db_value handle, zepa_db_value sql, zepa_db_value params) {")
    lines.append("  sqlite3 *conn = zdb_conn(\"db_query\", handle);")
    lines.append("  sqlite3_stmt *stmt = zdb_prepare(\"db_query\", conn, sql, params);")
    lines.append("  int cols, i, rows = 0;")
    lines.append("  long text_bytes = 0;")
    lines.append("  zepa_db_value out;")
    lines.append("  if (!sqlite3_stmt_readonly(stmt)) { sqlite3_finalize(stmt); sqlite3_progress_handler(conn, 0, NULL, NULL); zdb_fail(\"db_query\", \"statement is not read-only; use db_exec for writes\"); }")
    lines.append("  cols = sqlite3_column_count(stmt);")
    lines.append("  if (cols > 128) { sqlite3_finalize(stmt); sqlite3_progress_handler(conn, 0, NULL, NULL); zdb_fail(\"db_query\", \"more than 128 result columns\"); }")
    lines.append("  for (i = 0; i < cols; ++i) {")
    lines.append("    int j;")
    lines.append("    for (j = i + 1; j < cols; ++j) if (strcmp(sqlite3_column_name(stmt, i), sqlite3_column_name(stmt, j)) == 0) {")
    lines.append("      snprintf(zdb_errbuf, sizeof(zdb_errbuf), \"db_query failed: duplicate result column `%s`; alias it in SQL\", sqlite3_column_name(stmt, i));")
    lines.append("      sqlite3_finalize(stmt); sqlite3_progress_handler(conn, 0, NULL, NULL); zepa_fail(zdb_errbuf);")
    lines.append("    }")
    lines.append("  }")
    lines.append("  out = zdb_make_list();")
    lines.append("  for (;;) {")
    lines.append("    int rc = sqlite3_step(stmt);")
    lines.append("    zepa_db_value row;")
    lines.append("    if (rc == ZDB_DONE) break;")
    lines.append("    if (rc != ZDB_ROW) { snprintf(zdb_errbuf, sizeof(zdb_errbuf), \"db_query failed: %s\", sqlite3_errmsg(conn)); sqlite3_finalize(stmt); sqlite3_progress_handler(conn, 0, NULL, NULL); zepa_fail(zdb_errbuf); }")
    lines.append("    if (rows >= 10000) { sqlite3_finalize(stmt); sqlite3_progress_handler(conn, 0, NULL, NULL); zdb_fail(\"db_query\", \"more than 10000 result rows; add LIMIT\"); }")
    lines.append("    rows += 1;")
    lines.append("    row = zdb_make_map();")
    lines.append("    for (i = 0; i < cols; ++i) {")
    lines.append("      const char *col = sqlite3_column_name(stmt, i);")
    lines.append("      int type = sqlite3_column_type(stmt, i);")
    lines.append("      if (type == 5) zdb_map_put(row, col, zdb_none_value());")
    lines.append("      else if (type == 1) zdb_map_put(row, col, zdb_from_number((long)sqlite3_column_int64(stmt, i)));")
    lines.append("      else if (type == 3) {")
    lines.append("        int bytes = sqlite3_column_bytes(stmt, i);")
    lines.append("        const unsigned char *text = sqlite3_column_text(stmt, i);")
    lines.append("        if (bytes > 262144) { snprintf(zdb_errbuf, sizeof(zdb_errbuf), \"db_query failed: column `%s` exceeds the 262144 byte text limit\", col); sqlite3_finalize(stmt); sqlite3_progress_handler(conn, 0, NULL, NULL); zepa_fail(zdb_errbuf); }")
    lines.append("        text_bytes += bytes;")
    lines.append("        if (text_bytes > 8388608) { sqlite3_finalize(stmt); sqlite3_progress_handler(conn, 0, NULL, NULL); zdb_fail(\"db_query\", \"result text exceeds the 8388608 byte limit\"); }")
    lines.append("        zdb_map_put(row, col, zdb_from_text(text ? (const char *)text : \"\"));")
    lines.append("      } else {")
    lines.append("        snprintf(zdb_errbuf, sizeof(zdb_errbuf), \"db_query failed: column `%s` is %s and Zepa has no %s type; CAST it in SQL\", col, type == 2 ? \"REAL\" : \"BLOB\", type == 2 ? \"float\" : \"blob\");")
    lines.append("        sqlite3_finalize(stmt); sqlite3_progress_handler(conn, 0, NULL, NULL); zepa_fail(zdb_errbuf);")
    lines.append("      }")
    lines.append("    }")
    lines.append("    zdb_list_push(out, row);")
    lines.append("  }")
    lines.append("  sqlite3_finalize(stmt);")
    lines.append("  sqlite3_progress_handler(conn, 0, NULL, NULL);")
    lines.append("  return out;")
    lines.append("}")
    lines.append("static zepa_db_value zepa_db_close(zepa_db_value handle_value) {")
    lines.append("  long handle = zdb_handle_number(handle_value);")
    lines.append("  if (handle < 1 || handle > 64 || handle > zdb_next_handle || zdb_conns[handle - 1] == NULL) return zdb_from_bool(0);")
    lines.append("  sqlite3_close(zdb_conns[handle - 1]);")
    lines.append("  zdb_conns[handle - 1] = NULL;")
    lines.append("  zdb_open_count -= 1;")
    lines.append("  return zdb_from_bool(1);")
    lines.append("}")

def emit_c(program, out_path):
    lines = []
    # POSIX feature macros first: process_run runtime needs
    # clock_gettime/kill/setpgid declarations under strict -std=c11
    # (glibc hides them otherwise); no-op on Windows/MSVC.
    lines.append("#ifndef _POSIX_C_SOURCE")
    lines.append("#define _POSIX_C_SOURCE 200809L")
    lines.append("#endif")
    lines.append("#ifndef _DEFAULT_SOURCE")
    lines.append("#define _DEFAULT_SOURCE 1")
    lines.append("#endif")
    lines.append("#include <stdio.h>")
    lines.append("#include <stdlib.h>")
    lines.append("#include <string.h>")
    lines.append("#include <stdint.h>")
    lines.append("#include <stdbool.h>")
    lines.append("#include <setjmp.h>")
    lines.append("#if defined(_WIN32)")
    lines.append("#ifndef WIN32_LEAN_AND_MEAN")
    lines.append("#define WIN32_LEAN_AND_MEAN")
    lines.append("#endif")
    lines.append("#include <windows.h>")
    lines.append("#include <direct.h>")
    lines.append("#include <io.h>")
    lines.append("#include <fcntl.h>")
    lines.append("#else")
    lines.append("#include <sys/stat.h>")
    lines.append("#include <unistd.h>")
    lines.append("#endif")
    lines.append("")
    lines.append("typedef struct value value;")
    lines.append("typedef struct frame frame;")
    lines.append("")
    lines.append("static char *fmt(value *v);")
    lines.append("static void zepa_fail(const char *message);")
    lines.append("")
    lines.append("enum { VK_STR = 0, VK_LIST = 1, VK_MAP = 2, VK_ERROR = 3, VK_SOME = 4, VK_NONE = 5, VK_TASK = 6, VK_NUM = 7, VK_BOOL = 8, VK_OBJECT = 9 };")
    lines.append("")
    lines.append("struct value {")
    lines.append("  int kind;")
    lines.append("  char *str;")
    lines.append("  value **items;")
    lines.append("  value **vals;")
    lines.append("  int count;")
    lines.append("  int cap;")
    lines.append("  int vcount;")
    lines.append("  int vcap;")
    lines.append("  int task_id;")
    lines.append("  value *next_intern;")
    lines.append("};")
    lines.append("")
    lines.append("struct frame {")
    lines.append("  int return_site;")
    lines.append("  value **saved_locals;")
    lines.append("  int saved_local_count;")
    lines.append("  int saved_stack_count;")
    lines.append("  int argc;")
    lines.append("};")
    lines.append("")
    lines.append("/* Heap registry grows dynamically: every allocated value is tracked")
    lines.append("   for free_all, with no fixed cap (seed compiling the compiler-driver")
    lines.append("   chain allocates far more than any static limit). Immutable scalars")
    lines.append("   (str/num/bool/none) are interned so repeated constants, keys and")
    lines.append("   small numbers share one allocation. */")
    lines.append("static value **g_heap = NULL;")
    lines.append("static long g_heap_count = 0;")
    lines.append("static long g_heap_cap = 0;")
    lines.append("#define ZEPA_INTERN_BUCKETS 65536")
    lines.append("static value *g_intern[ZEPA_INTERN_BUCKETS];")
    lines.append("")
    lines.append("static value *track(value *v) {")
    lines.append("  if (g_heap_count >= g_heap_cap) {")
    lines.append("    g_heap_cap = g_heap_cap ? g_heap_cap * 2 : 65536;")
    lines.append("    g_heap = (value **)realloc(g_heap, sizeof(value *) * (size_t)g_heap_cap);")
    lines.append("    if (g_heap == NULL) { fprintf(stderr, \"out of memory\\n\"); exit(1); }")
    lines.append("  }")
    lines.append("  g_heap[g_heap_count++] = v;")
    lines.append("  return v;")
    lines.append("}")
    lines.append("")
    lines.append("static unsigned long intern_hash(int kind, const char *s) {")
    lines.append("  unsigned long h = 5381UL + (unsigned long)kind * 131UL;")
    lines.append("  while (*s) h = h * 33UL + (unsigned char)*s++;")
    lines.append("  return h & (ZEPA_INTERN_BUCKETS - 1);")
    lines.append("}")
    lines.append("")
    lines.append("static value *vmake(int kind) {")
    lines.append("  value *v = (value *)calloc(1, sizeof(value));")
    lines.append("  if (v == NULL) { fprintf(stderr, \"out of memory\\n\"); exit(1); }")
    lines.append("  v->kind = kind;")
    lines.append("  return track(v);")
    lines.append("}")
    lines.append("")
    lines.append("static value *vintern(int kind, const char *s) {")
    lines.append("  if (s == NULL) s = \"\";")
    lines.append("  unsigned long h = intern_hash(kind, s);")
    lines.append("  for (value *v = g_intern[h]; v != NULL; v = v->next_intern) {")
    lines.append("    if (v->kind == kind && strcmp(v->str, s) == 0) return v;")
    lines.append("  }")
    lines.append("  value *v = vmake(kind);")
    lines.append("  v->str = strdup(s);")
    lines.append("  v->next_intern = g_intern[h];")
    lines.append("  g_intern[h] = v;")
    lines.append("  return v;")
    lines.append("}")
    lines.append("")
    lines.append("static value *vstr(const char *s) { return vintern(VK_STR, s ? s : \"\"); }")
    lines.append("")
    lines.append("static value *vnum(const char *s) { return vintern(VK_NUM, s ? s : \"0\"); }")
    lines.append("")
    lines.append("static value *vbool(int matched) { return vintern(VK_BOOL, matched ? \"true\" : \"false\"); }")
    lines.append("")
    lines.append("static value *vlist(void) {")
    lines.append("  return vmake(VK_LIST);")
    lines.append("}")
    lines.append("")
    lines.append("static value *vmap(void) {")
    lines.append("  return vmake(VK_MAP);")
    lines.append("}")
    lines.append("")
    # Class instances (M5): kind VK_OBJECT, str = class name, fields
    # in the map items/vals storage. Handle semantics like lists/maps
    # in this backend (the seed VM copies objects on field_store;
    # aliasing divergence is pre-existing for collections here).
    lines.append("static value *vobject(const char *class_name) {")
    lines.append("  value *v = vmake(VK_OBJECT);")
    lines.append("  v->str = strdup(class_name ? class_name : \"\");")
    lines.append("  return v;")
    lines.append("}")
    lines.append("")
    lines.append("static value *verr(const char *msg) {")
    lines.append("  value *v = vmake(VK_ERROR);")
    lines.append("  v->str = strdup(msg ? msg : \"\");")
    lines.append("  return v;")
    lines.append("}")
    lines.append("")
    lines.append("static value *vsome(value *payload) {")
    lines.append("  value *v = vmake(VK_SOME);")
    lines.append("  v->items = (value **)malloc(sizeof(value *));")
    lines.append("  v->items[0] = payload;")
    lines.append("  v->count = 1;")
    lines.append("  v->cap = 1;")
    lines.append("  return v;")
    lines.append("}")
    lines.append("")
    lines.append("static value *vnone(void) { return vintern(VK_NONE, \"\"); }")
    lines.append("")
    lines.append("static value *vtask(int id) {")
    lines.append("  value *v = vmake(VK_TASK);")
    lines.append("  v->task_id = id;")
    lines.append("  return v;")
    lines.append("}")
    lines.append("")
    lines.append("typedef struct {")
    lines.append("  value **stack;")
    lines.append("  int stack_count;")
    lines.append("  int stack_cap;")
    lines.append("  value **locals;")
    lines.append("  int local_count;")
    lines.append("  char **output;")
    lines.append("  int output_count;")
    lines.append("  int output_cap;")
    lines.append("  frame *frames;")
    lines.append("  int frame_count;")
    lines.append("} state;")
    lines.append("")
    lines.append("static state *g_state = NULL;")
    lines.append("")
    lines.append("static void push(state *st, value *v) {")
    lines.append("  if (st->stack_count >= st->stack_cap) {")
    lines.append("    st->stack_cap = st->stack_cap ? st->stack_cap * 2 : 16;")
    lines.append("    st->stack = (value **)realloc(st->stack, sizeof(value *) * st->stack_cap);")
    lines.append("  }")
    lines.append("  st->stack[st->stack_count++] = v;")
    lines.append("}")
    lines.append("")
    lines.append("static value *pop(state *st) {")
    lines.append("  if (st->stack_count <= 0) { fprintf(stderr, \"stack underflow\\n\"); exit(1); }")
    lines.append("  return st->stack[--st->stack_count];")
    lines.append("}")
    lines.append("")
    lines.append("static void store_local(state *st, int index, value *v) {")
    lines.append("  if (index >= st->local_count) {")
    lines.append("    int new_count = index + 1;")
    lines.append("    st->locals = (value **)realloc(st->locals, sizeof(value *) * new_count);")
    lines.append("    for (int i = st->local_count; i < new_count; ++i) st->locals[i] = NULL;")
    lines.append("    st->local_count = new_count;")
    lines.append("  }")
    lines.append("  st->locals[index] = v;")
    lines.append("}")
    lines.append("")
    lines.append("static value *load_local(state *st, int index, const char *name) {")
    lines.append("  if (index < 0 || index >= st->local_count || st->locals[index] == NULL) {")
    lines.append("    fprintf(stderr, \"undefined local %d (%s)\\n\", index, name ? name : \"?\");")
    lines.append("    exit(1);")
    lines.append("  }")
    lines.append("  return st->locals[index];")
    lines.append("}")
    lines.append("")
    lines.append("#define ZEPA_GLOBALS_MAX 4096")
    lines.append("static value *g_globals[ZEPA_GLOBALS_MAX];")
    lines.append("static int g_globals_count = 0;")
    lines.append("")
    lines.append("/* Top-level bindings live in a process-wide table so function frames")
    lines.append("   can read and mutate them without owning a copy. */")
    lines.append("static void store_global(state *st, int index, value *v) {")
    lines.append("  (void)st;")
    lines.append("  if (index < 0 || index >= ZEPA_GLOBALS_MAX) { fprintf(stderr, \"global index out of range\\n\"); exit(1); }")
    lines.append("  if (index + 1 > g_globals_count) g_globals_count = index + 1;")
    lines.append("  g_globals[index] = v;")
    lines.append("}")
    lines.append("")
    lines.append("static value *load_global(state *st, int index) {")
    lines.append("  (void)st;")
    lines.append("  if (index < 0 || index >= g_globals_count || g_globals[index] == NULL) {")
    lines.append("    fprintf(stderr, \"undefined global %d\\n\", index);")
    lines.append("    exit(1);")
    lines.append("  }")
    lines.append("  return g_globals[index];")
    lines.append("}")
    lines.append("")
    lines.append("static jmp_buf zepa_handler_jmp[64];")
    lines.append("static int zepa_handler_count = 0;")
    lines.append("static int zepa_handler_stack[64];")
    lines.append("static int zepa_handler_frames[64];")
    lines.append("static value **zepa_handler_locals[64];")
    lines.append("static int zepa_handler_local_count[64];")
    lines.append("static int zepa_handler_binding_kind[64]; /* 0 none, 1 local, 2 global */")
    lines.append("static int zepa_handler_binding_index[64];")
    lines.append("static int zepa_handler_push(state *st, int kind, int index) {")
    lines.append("  if (zepa_handler_count >= 64) { fprintf(stderr, \"handler limit exceeded\\n\"); exit(1); }")
    lines.append("  int h = zepa_handler_count++;")
    lines.append("  zepa_handler_stack[h] = st->stack_count;")
    lines.append("  zepa_handler_frames[h] = st->frame_count;")
    lines.append("  zepa_handler_locals[h] = st->locals;")
    lines.append("  zepa_handler_local_count[h] = st->local_count;")
    lines.append("  zepa_handler_binding_kind[h] = kind;")
    lines.append("  zepa_handler_binding_index[h] = index;")
    lines.append("  return h;")
    lines.append("}")
    lines.append("static void zepa_handler_pop(void) { if (zepa_handler_count > 0) zepa_handler_count--; }")
    lines.append("static void zepa_raise_value(value *v) {")
    lines.append("  if (zepa_handler_count == 0 || g_state == NULL) {")
    lines.append("    if (v != NULL && v->str != NULL && v->str[0] != 0) fprintf(stderr, \"%s\\n\", v->str);")
    lines.append("    else fprintf(stderr, \"raised\\n\");")
    lines.append("    exit(1);")
    lines.append("  }")
    lines.append("  int h = --zepa_handler_count;")
    lines.append("  g_state->stack_count = zepa_handler_stack[h];")
    lines.append("  g_state->frame_count = zepa_handler_frames[h];")
    lines.append("  g_state->locals = zepa_handler_locals[h];")
    lines.append("  g_state->local_count = zepa_handler_local_count[h];")
    lines.append("  if (zepa_handler_binding_kind[h] == 1) store_local(g_state, zepa_handler_binding_index[h], v);")
    lines.append("  if (zepa_handler_binding_kind[h] == 2) store_global(g_state, zepa_handler_binding_index[h], v);")
    lines.append("  longjmp(zepa_handler_jmp[h], 1);")
    lines.append("}")
    lines.append("static void zepa_fail(const char *message) { zepa_raise_value(vstr(message)); }")
    lines.append("")
    lines.append("static int32_t to_int(const char *s) {")
    lines.append("  if (s == NULL) return 0;")
    lines.append("  size_t len = strlen(s);")
    lines.append("  int negative = 0;")
    lines.append("  size_t i = 0;")
    lines.append("  if (len > 0 && s[0] == '-') { negative = 1; i = 1; }")
    lines.append("  if (i >= len) return 0;")
    lines.append("  int32_t result = 0;")
    lines.append("  while (i < len) {")
    lines.append("    char c = s[i++];")
    lines.append("    if (c < '0' || c > '9') return 0;")
    lines.append("    result = result * 10 + (c - '0');")
    lines.append("  }")
    lines.append("  return negative ? -result : result;")
    lines.append("}")
    lines.append("")
    lines.append("static bool is_int_str(const char *s) {")
    lines.append("  if (s == NULL) return false;")
    lines.append("  size_t len = strlen(s);")
    lines.append("  size_t i = 0;")
    lines.append("  if (len == 0) return false;")
    lines.append("  if (s[0] == '-') { i = 1; }")
    lines.append("  if (i >= len) return false;")
    lines.append("  for (; i < len; ++i) {")
    lines.append("    if (s[i] < '0' || s[i] > '9') return false;")
    lines.append("  }")
    lines.append("  return true;")
    lines.append("}")
    lines.append("")
    lines.append("static char *from_int(int32_t n) {")
    lines.append("  char buf[32];")
    lines.append("  snprintf(buf, sizeof(buf), \"%d\", n);")
    lines.append("  return strdup(buf);")
    lines.append("}")
    lines.append("")
    lines.append("static bool to_bool(value *v) {")
    lines.append("  if (v == NULL) return false;")
    lines.append("  if (v->kind == VK_NONE) return false;")
    lines.append("  if (v->kind == VK_STR || v->kind == VK_NUM || v->kind == VK_BOOL) {")
    lines.append("    if (v->str == NULL || v->str[0] == 0) return false;")
    lines.append("    if (strcmp(v->str, \"false\") == 0) return false;")
    lines.append("    if (strcmp(v->str, \"0\") == 0) return false;")
    lines.append("    return true;")
    lines.append("  }")
    lines.append("  return true;")
    lines.append("}")
    lines.append("")
    lines.append("static void list_push(value *list, value *item) {")
    lines.append("  if (list->count >= list->cap) {")
    lines.append("    list->cap = list->cap ? list->cap * 2 : 8;")
    lines.append("    list->items = (value **)realloc(list->items, sizeof(value *) * list->cap);")
    lines.append("  }")
    lines.append("  list->items[list->count++] = item;")
    lines.append("}")
    lines.append("")
    lines.append("static value *list_get(value *list, int32_t index) {")
    lines.append("  if (list->kind != VK_LIST) zepa_fail(\"list_get_non_list\");")
    lines.append("  if (index < 0 || index >= list->count) zepa_fail(\"list index out of range\");")
    lines.append("  return list->items[index];")
    lines.append("}")
    lines.append("")
    lines.append("static void list_set(value *list, int32_t index, value *item) {")
    lines.append("  if (list->kind != VK_LIST) zepa_fail(\"list_set_non_list\");")
    lines.append("  if (index < 0 || index >= list->count) zepa_fail(\"list index out of range\");")
    lines.append("  list->items[index] = item;")
    lines.append("}")
    lines.append("")
    lines.append("static int map_find(value *map, const char *key) {")
    lines.append("  for (int i = 0; i < map->count; ++i) {")
    lines.append("    if (map->items[i]->str != NULL && strcmp(map->items[i]->str, key) == 0) return i;")
    lines.append("  }")
    lines.append("  return -1;")
    lines.append("}")
    lines.append("")
    lines.append("static value *map_get(value *map, const char *key) {")
    lines.append("  if (map->kind != VK_MAP) zepa_fail(\"map_get expects a map\");")
    lines.append("  int idx = map_find(map, key);")
    lines.append("  if (idx < 0) return vstr(\"\");")
    lines.append("  return map->vals[idx];")
    lines.append("}")
    lines.append("")
    lines.append("static void map_set(value *map, const char *key, value *val) {")
    lines.append("  if (map->kind != VK_MAP) zepa_fail(\"map_set expects a map\");")
    lines.append("  int idx = map_find(map, key);")
    lines.append("  if (idx >= 0) { map->vals[idx] = val; return; }")
    lines.append("  if (map->count >= map->cap) {")
    lines.append("    map->cap = map->cap ? map->cap * 2 : 8;")
    lines.append("    map->items = (value **)realloc(map->items, sizeof(value *) * map->cap);")
    lines.append("    map->vals = (value **)realloc(map->vals, sizeof(value *) * map->cap);")
    lines.append("  }")
    lines.append("  map->items[map->count] = vstr(key);")
    lines.append("  map->vals[map->count] = val;")
    lines.append("  map->count++;")
    lines.append("}")
    lines.append("")
    lines.append("static value *map_has_key(value *map, const char *key) {")
    lines.append("  if (map->kind != VK_MAP) zepa_fail(\"has_key expects a map\");")
    lines.append("  return vbool(map_find(map, key) >= 0);")
    lines.append("}")
    lines.append("")
    lines.append("static value *map_keys(value *map) {")
    lines.append("  if (map->kind != VK_MAP) zepa_fail(\"keys expects a map\");")
    lines.append("  value *out = vlist();")
    lines.append("  for (int i = 0; i < map->count; ++i) list_push(out, vstr(map->items[i]->str));")
    lines.append("  for (int i = 1; i < out->count; ++i) { value *item = out->items[i]; int j = i - 1; while (j >= 0 && strcmp(out->items[j]->str, item->str) > 0) { out->items[j + 1] = out->items[j]; j--; } out->items[j + 1] = item; }")
    lines.append("  return out;")
    lines.append("}")
    lines.append("")
    lines.append("static value *map_values(value *map) {")
    lines.append("  if (map->kind != VK_MAP) zepa_fail(\"values expects a map\");")
    lines.append("  value *keys = map_keys(map);")
    lines.append("  value *out = vlist();")
    lines.append("  for (int i = 0; i < keys->count; ++i) list_push(out, map_get(map, keys->items[i]->str));")
    lines.append("  return out;")
    lines.append("}")
    lines.append("")
    lines.append("static value *field_get_value(value *obj, const char *field) {")
    lines.append("  if (obj == NULL || obj->kind != VK_OBJECT) zepa_fail(\"not_object\");")
    lines.append("  int idx = map_find(obj, field);")
    lines.append("  if (idx < 0) { char buf[256]; snprintf(buf, sizeof(buf), \"unknown_field:%s\", field); zepa_fail(buf); }")
    lines.append("  return obj->vals[idx];")
    lines.append("}")
    lines.append("")
    lines.append("static void field_set_value(value *obj, const char *field, value *val) {")
    lines.append("  if (obj == NULL || obj->kind != VK_OBJECT) zepa_fail(\"not_object\");")
    lines.append("  int idx = map_find(obj, field);")
    lines.append("  if (idx >= 0) { obj->vals[idx] = val; return; }")
    lines.append("  if (obj->count >= obj->cap) {")
    lines.append("    obj->cap = obj->cap ? obj->cap * 2 : 8;")
    lines.append("    obj->items = (value **)realloc(obj->items, sizeof(value *) * obj->cap);")
    lines.append("    obj->vals = (value **)realloc(obj->vals, sizeof(value *) * obj->cap);")
    lines.append("  }")
    lines.append("  obj->items[obj->count] = vstr(field);")
    lines.append("  obj->vals[obj->count] = val;")
    lines.append("  obj->count++;")
    lines.append("}")
    lines.append("")
    # Missing intermediate on a field_store_path becomes a Dynamic
    # object, mirroring vm_object_set_path; an existing non-object
    # intermediate fails not_object via field_get/set on the next hop.
    lines.append("static value *field_child_or_dynamic(value *obj, const char *field) {")
    lines.append("  if (obj == NULL || obj->kind != VK_OBJECT) zepa_fail(\"not_object\");")
    lines.append("  int idx = map_find(obj, field);")
    lines.append("  if (idx >= 0) return obj->vals[idx];")
    lines.append("  value *child = vobject(\"Dynamic\");")
    lines.append("  field_set_value(obj, field, child);")
    lines.append("  return child;")
    lines.append("}")
    lines.append("")
    # Insert a receiver/instance below argc already-pushed arguments
    # so entry parameter binding (reversed pops) sees self first.
    lines.append("static void push_below(state *st, value *v, int argc) {")
    lines.append("  push(st, v);")
    lines.append("  for (int i = st->stack_count - 1; i > st->stack_count - 1 - argc; --i) {")
    lines.append("    value *tmp = st->stack[i]; st->stack[i] = st->stack[i - 1]; st->stack[i - 1] = tmp;")
    lines.append("  }")
    lines.append("}")
    lines.append("")
    # assert truthiness mirrors seed VM vm_assert_truthy exactly
    # (none/false/"false"/0/empty text/empty list are falsy; empty
    # map stays truthy as in the VM -- declared divergence from the
    # Rust Value::truthy, which also makes "false" truthy). Failure
    # raises through zepa_fail so try/catch sees the same message
    # as the seed VM: "<message>: expected true, got <value>".
    lines.append("static int assert_truthy(value *v) { if (v->kind == VK_NONE) return 0; if (v->kind == VK_BOOL) return strcmp(v->str ? v->str : \"\", \"true\") == 0; if (v->kind == VK_NUM) return strtod(v->str ? v->str : \"0\", NULL) != 0; if (v->kind == VK_STR) return v->str != NULL && v->str[0] != 0 && strcmp(v->str, \"false\") != 0; if (v->kind == VK_LIST) return v->count > 0; return 1; }")
    lines.append("static value *assert_builtin(value *v, value *message) { if (assert_truthy(v)) return vnone(); const char *text = \"assertion failed\"; if (message != NULL) { if (message->kind != VK_STR) zepa_fail(\"assert expects message as text\"); text = message->str ? message->str : \"\"; } char *shown = fmt(v); size_t n = strlen(text) + strlen(shown) + 32; char *buffer = (char *)malloc(n); if (buffer == NULL) zepa_fail(\"assertion failed\"); snprintf(buffer, n, \"%s: expected true, got %s\", text, shown); free(shown); zepa_fail(buffer); return vnone(); }")
    lines.append("static value *abs_value(value *v) { if (v->kind != VK_NUM) zepa_fail(\"abs expects a number\"); int32_t n = to_int(v->str ? v->str : \"0\"); return vnum(from_int(n < 0 ? -n : n)); }")
    lines.append("static value *len_value(value *v) { if (v->kind == VK_LIST || v->kind == VK_MAP) return vnum(from_int(v->count)); if (v->kind == VK_STR) { const unsigned char *p = (const unsigned char *)(v->str ? v->str : \"\"); int32_t chars = 0; while (*p != 0) { if ((*p & 0xC0) != 0x80) chars++; p++; } return vnum(from_int(chars)); } zepa_fail(\"len expects text, list, or map\"); return vnone(); }")
    lines.append("static value *map_get_builtin(value *map, value *key) { if (map->kind != VK_MAP) zepa_fail(\"map_get expects a map\"); int idx = map_find(map, key->str ? key->str : \"\"); if (idx < 0) return vnone(); return map->vals[idx]; }")
    lines.append("static value *map_set_builtin(value *map, value *key, value *val) { if (map->kind != VK_MAP) zepa_fail(\"map_set expects a map\"); map_set(map, key->str ? key->str : \"\", val); return map; }")
    if any(instr.get("op") == "call" and instr.get("name") in _DB_BUILTINS for instr in program):
        lines.append("#include <time.h>")
        _emit_db_runtime(lines)
    if any(instr.get("op") == "call" and instr.get("name") == "process_run" for instr in program):
        _emit_process_runtime(lines)
    if any(instr.get("op") == "call" and instr.get("name") == "list_dir" for instr in program):
        _emit_list_dir_runtime(lines)
    if any(instr.get("op") == "call" and instr.get("name") in _HTTP_BUILTINS for instr in program):
        _emit_http_runtime(lines)
    lines.append("static value *list_concat_value(value *a, value *b) {")
    lines.append("  if (a->kind != VK_LIST || b->kind != VK_LIST) zepa_fail(\"list_concat_non_list\");")
    lines.append("  value *out = vlist();")
    lines.append("  for (int i = 0; i < a->count; ++i) list_push(out, a->items[i]);")
    lines.append("  for (int i = 0; i < b->count; ++i) list_push(out, b->items[i]);")
    lines.append("  return out;")
    lines.append("}")
    lines.append("")
    lines.append("static value *vconcat(value *a, value *b) {")
    lines.append("  if (a->kind == VK_LIST && b->kind == VK_LIST) return list_concat_value(a, b);")
    lines.append("  char *left_s = fmt(a);")
    lines.append("  char *right_s = fmt(b);")
    lines.append("  size_t nn = strlen(left_s) + strlen(right_s) + 1;")
    lines.append("  char *buf = (char *)malloc(nn);")
    lines.append("  if (buf == NULL) { fprintf(stderr, \"out of memory\\n\"); exit(1); }")
    lines.append("  strcpy(buf, left_s);")
    lines.append("  strcat(buf, right_s);")
    lines.append("  free(left_s);")
    lines.append("  free(right_s);")
    lines.append("  value *out = vmake(VK_STR);")
    lines.append("  out->str = buf;")
    lines.append("  return out;")
    lines.append("}")
    lines.append("")
    lines.append("static value *index_get(value *container, value *key) {")
    lines.append("  if (container->kind == VK_LIST) return list_get(container, to_int(key->str));")
    lines.append("  if (container->kind == VK_MAP) return map_get(container, key->str ? key->str : \"\");")
    lines.append("  zepa_fail(\"index_get_non_container\");")
    lines.append("}")
    lines.append("")
    lines.append("static void index_set(value *container, value *key, value *item) {")
    lines.append("  if (container->kind == VK_LIST) { list_set(container, to_int(key->str), item); return; }")
    lines.append("  if (container->kind == VK_MAP) { map_set(container, key->str ? key->str : \"\", item); return; }")
    lines.append("  zepa_fail(\"index_set_non_container\");")
    lines.append("}")
    lines.append("")
    lines.append("static value *contains_value(value *container, value *needle) {")
    lines.append("  if (container->kind == VK_LIST) {")
    lines.append("    for (int i = 0; i < container->count; ++i) {")
    lines.append("      value *item = container->items[i];")
    lines.append("      if (item == needle) return vbool(1);")
    lines.append("      if (item->kind == needle->kind && item->str != NULL && needle->str != NULL && strcmp(item->str, needle->str) == 0) return vbool(1);")
    lines.append("    }")
    lines.append("    return vbool(0);")
    lines.append("  }")
    lines.append("  if (container->kind == VK_MAP) {")
    lines.append("    return vbool(map_find(container, needle->str ? needle->str : \"\") >= 0);")
    lines.append("  }")
    lines.append("  if (container->kind == VK_STR) {")
    lines.append("    const char *haystack = container->str ? container->str : \"\";")
    lines.append("    const char *needle_text = needle->str ? needle->str : \"\";")
    lines.append("    return vbool(strstr(haystack, needle_text) != NULL);")
    lines.append("  }")
    lines.append("  zepa_fail(\"contains_non_container\");")
    lines.append("}")
    lines.append("")
    lines.append("static bool is_error(value *v) {")
    lines.append("  return v != NULL && v->kind == VK_ERROR;")
    lines.append("}")
    lines.append("")
    lines.append("static value *list_append_value(value *list, value *item) {")
    lines.append("  if (list->kind != VK_LIST) zepa_fail(\"list_append_non_list\");")
    lines.append("  list_push(list, item);")
    lines.append("  return list;")
    lines.append("}")
    lines.append("")
    lines.append("static value *list_reverse_value(value *list) {")
    lines.append("  if (list->kind != VK_LIST) zepa_fail(\"list_reverse_non_list\");")
    lines.append("  value *out = vlist();")
    lines.append("  for (int i = list->count - 1; i >= 0; --i) list_push(out, list->items[i]);")
    lines.append("  return out;")
    lines.append("}")
    lines.append("")
    lines.append("static value *list_join_value(value *list, const char *separator) {")
    lines.append("  if (list->kind != VK_LIST) zepa_fail(\"join_non_list\");")
    lines.append("  size_t total = 1;")
    lines.append("  size_t sep_len = strlen(separator ? separator : \"\");")
    lines.append("  char **parts = (char **)malloc(sizeof(char *) * (list->count > 0 ? list->count : 1));")
    lines.append("  for (int i = 0; i < list->count; ++i) {")
    lines.append("    parts[i] = fmt(list->items[i]);")
    lines.append("    total += strlen(parts[i]) + (i > 0 ? sep_len : 0);")
    lines.append("  }")
    lines.append("  char *buf = (char *)malloc(total);")
    lines.append("  if (buf == NULL) { fprintf(stderr, \"out of memory\\n\"); exit(1); }")
    lines.append("  buf[0] = 0;")
    lines.append("  for (int i = 0; i < list->count; ++i) {")
    lines.append("    if (i > 0) strcat(buf, separator ? separator : \"\");")
    lines.append("    strcat(buf, parts[i]);")
    lines.append("    free(parts[i]);")
    lines.append("  }")
    lines.append("  free(parts);")
    lines.append("  value *out = vstr(buf);")
    lines.append("  free(buf);")
    lines.append("  return out;")
    lines.append("}")
    lines.append("")
    lines.append("static value *unwrap_value(value *v) {")
    lines.append("  if (v->kind == VK_SOME) return v->items[0];")
    lines.append("  if (v->kind == VK_ERROR) zepa_fail(\"unwrap failed\");")
    lines.append("  if (v->kind == VK_NONE) zepa_fail(\"unwrap failed: option is none\");")
    lines.append("  return v;")
    lines.append("}")
    lines.append("")
    lines.append("static value *option_unwrap_or_value(value *v, value *fallback) {")
    lines.append("  if (v->kind == VK_SOME) return v->items[0];")
    lines.append("  return fallback;")
    lines.append("}")
    lines.append("")
    lines.append("static const char *diagnostic_format(const char *code, const char *message) {")
    lines.append("  static char buf[512];")
    lines.append("  snprintf(buf, sizeof(buf), \"%s %s\", code ? code : \"ZEPA-DIAG-000\", message ? message : \"\");")
    lines.append("  return buf;")
    lines.append("}")
    lines.append("")
    lines.append("static value *kind_of(value *v) {")
    lines.append("  if (v == NULL) return vstr(\"unknown\");")
    lines.append("  switch (v->kind) {")
    lines.append("    case VK_LIST: return vstr(\"list\");")
    lines.append("    case VK_MAP: return vstr(\"map\");")
    lines.append("    case VK_ERROR: return vstr(\"error\");")
    lines.append("    case VK_SOME: return vstr(\"some\");")
    lines.append("    case VK_NONE: return vstr(\"none\");")
    lines.append("    case VK_TASK: return vstr(\"task\");")
    lines.append("    case VK_OBJECT: return vstr(v->str ? v->str : \"object\");")
    lines.append("    default: break;")
    lines.append("  }")
    lines.append("  if (v->kind == VK_NUM) return vstr(\"int\");")
    lines.append("  if (v->kind == VK_BOOL) return vstr(\"bool\");")
    lines.append("  return vstr(\"str\");")
    lines.append("}")
    lines.append("")
    lines.append("#define ZEPA_READ_MAX 4194304")
    lines.append("static int g_argc = 0;")
    lines.append("static char **g_argv = NULL;")
    lines.append("")
    lines.append("static value *builtin_argv(void) {")
    lines.append("  value *out = vlist();")
    lines.append("  for (int i = 1; i < g_argc; ++i) list_push(out, vstr(g_argv[i]));")
    lines.append("  return out;")
    lines.append("}")
    lines.append("")
    lines.append("static value *builtin_exit(value *code) {")
    lines.append("  if (g_state != NULL) { for (int i = 0; i < g_state->output_count; ++i) printf(\"%s\\n\", g_state->output[i]); g_state->output_count = 0; }")
    lines.append("  fflush(stdout);")
    lines.append("  exit((int)to_int(code->str ? code->str : \"0\"));")
    lines.append("  return vnone();")
    lines.append("}")
    lines.append("")
    lines.append("static const char *value_text(value *v) {")
    lines.append("  return (v != NULL && v->str != NULL) ? v->str : \"\";")
    lines.append("}")
    lines.append("static value *bool_value(int matched) {")
    lines.append("  return vbool(matched);")
    lines.append("}")
    lines.append("static value *string_starts_with(value *v, value *part) {")
    lines.append("  const char *s = value_text(v);")
    lines.append("  const char *p = value_text(part);")
    lines.append("  return bool_value(strncmp(s, p, strlen(p)) == 0);")
    lines.append("}")
    lines.append("static value *string_ends_with(value *v, value *part) {")
    lines.append("  const char *s = value_text(v);")
    lines.append("  const char *p = value_text(part);")
    lines.append("  size_t sl = strlen(s);")
    lines.append("  size_t pl = strlen(p);")
    lines.append("  if (pl > sl) return bool_value(0);")
    lines.append("  return bool_value(strcmp(s + sl - pl, p) == 0);")
    lines.append("}")
    lines.append("static size_t utf8_char_len(const char *s) {")
    lines.append("  unsigned char c = (unsigned char)s[0];")
    lines.append("  if (c < 0x80) return 1;")
    lines.append("  if ((c & 0xE0) == 0xC0 && (s[1] & 0xC0) == 0x80) return 2;")
    lines.append("  if ((c & 0xF0) == 0xE0 && (s[1] & 0xC0) == 0x80 && (s[2] & 0xC0) == 0x80) return 3;")
    lines.append("  if ((c & 0xF8) == 0xF0 && (s[1] & 0xC0) == 0x80 && (s[2] & 0xC0) == 0x80 && (s[3] & 0xC0) == 0x80) return 4;")
    lines.append("  return 1;")
    lines.append("}")
    lines.append("static size_t utf8_byte_offset(const char *s, long index) {")
    lines.append("  size_t offset = 0;")
    lines.append("  long i = 0;")
    lines.append("  while (s[offset] != 0 && i < index) {")
    lines.append("    offset += utf8_char_len(s + offset);")
    lines.append("    i++;")
    lines.append("  }")
    lines.append("  return offset;")
    lines.append("}")
    lines.append("static value *string_substring(value *v, value *start_v, value *end_v) {")
    lines.append("  const char *s = value_text(v);")
    lines.append("  long start = to_int(value_text(start_v));")
    lines.append("  long end = to_int(value_text(end_v));")
    lines.append("  if (start < 0 || end < 0 || start > end) {")
    lines.append("    zepa_fail(\"substring expects non-negative start/end indices\");")
    lines.append("  }")
    lines.append("  size_t from = utf8_byte_offset(s, start);")
    lines.append("  size_t to = utf8_byte_offset(s, end);")
    lines.append("  size_t n = to - from;")
    lines.append("  char *buf = (char *)malloc(n + 1);")
    lines.append("  if (buf == NULL) { fprintf(stderr, \"out of memory\\n\"); exit(1); }")
    lines.append("  memcpy(buf, s + from, n);")
    lines.append("  buf[n] = 0;")
    lines.append("  value *out = vstr(buf);")
    lines.append("  free(buf);")
    lines.append("  return out;")
    lines.append("}")
    lines.append("static value *string_char_at(value *v, value *index_v) {")
    lines.append("  const char *s = value_text(v);")
    lines.append("  long index = to_int(value_text(index_v));")
    lines.append("  if (index < 0) {")
    lines.append("    zepa_fail(\"char_at expects a non-negative index\");")
    lines.append("  }")
    lines.append("  size_t offset = utf8_byte_offset(s, index);")
    lines.append("  if (s[offset] == 0) {")
    lines.append("    zepa_fail(\"char_at index out of range\");")
    lines.append("  }")
    lines.append("  size_t n = utf8_char_len(s + offset);")
    lines.append("  char buf[8];")
    lines.append("  memcpy(buf, s + offset, n);")
    lines.append("  buf[n] = 0;")
    lines.append("  return vstr(buf);")
    lines.append("}")
    lines.append("static int is_space_byte(char c) {")
    lines.append("  return c == ' ' || c == '\\t' || c == '\\n' || c == '\\r' || c == '\\v' || c == '\\f';")
    lines.append("}")
    lines.append("static value *string_trim(value *v) {")
    lines.append("  const char *s = value_text(v);")
    lines.append("  size_t from = 0;")
    lines.append("  size_t to = strlen(s);")
    lines.append("  while (from < to && is_space_byte(s[from])) from++;")
    lines.append("  while (to > from && is_space_byte(s[to - 1])) to--;")
    lines.append("  size_t n = to - from;")
    lines.append("  char *buf = (char *)malloc(n + 1);")
    lines.append("  if (buf == NULL) { fprintf(stderr, \"out of memory\\n\"); exit(1); }")
    lines.append("  memcpy(buf, s + from, n);")
    lines.append("  buf[n] = 0;")
    lines.append("  value *out = vstr(buf);")
    lines.append("  free(buf);")
    lines.append("  return out;")
    lines.append("}")
    lines.append("static value *string_split(value *v, value *sep_v) {")
    lines.append("  const char *s = value_text(v);")
    lines.append("  const char *sep = value_text(sep_v);")
    lines.append("  value *out = vlist();")
    lines.append("  size_t sep_len = strlen(sep);")
    lines.append("  if (sep_len == 0) {")
    lines.append("    list_push(out, vstr(\"\"));")
    lines.append("    size_t offset = 0;")
    lines.append("    while (s[offset] != 0) {")
    lines.append("      size_t n = utf8_char_len(s + offset);")
    lines.append("      char buf[8];")
    lines.append("      memcpy(buf, s + offset, n);")
    lines.append("      buf[n] = 0;")
    lines.append("      list_push(out, vstr(buf));")
    lines.append("      offset += n;")
    lines.append("    }")
    lines.append("    list_push(out, vstr(\"\"));")
    lines.append("    return out;")
    lines.append("  }")
    lines.append("  const char *cursor = s;")
    lines.append("  for (;;) {")
    lines.append("    const char *hit = strstr(cursor, sep);")
    lines.append("    if (hit == NULL) {")
    lines.append("      list_push(out, vstr(cursor));")
    lines.append("      return out;")
    lines.append("    }")
    lines.append("    size_t n = (size_t)(hit - cursor);")
    lines.append("    char *buf = (char *)malloc(n + 1);")
    lines.append("    if (buf == NULL) { fprintf(stderr, \"out of memory\\n\"); exit(1); }")
    lines.append("    memcpy(buf, cursor, n);")
    lines.append("    buf[n] = 0;")
    lines.append("    list_push(out, vstr(buf));")
    lines.append("    free(buf);")
    lines.append("    cursor = hit + sep_len;")
    lines.append("  }")
    lines.append("}")
    lines.append("static value *string_replace(value *v, value *from_v, value *to_v) {")
    lines.append("  const char *s = value_text(v);")
    lines.append("  const char *from = value_text(from_v);")
    lines.append("  const char *to = value_text(to_v);")
    lines.append("  size_t from_len = strlen(from);")
    lines.append("  size_t to_len = strlen(to);")
    lines.append("  size_t cap = strlen(s) + 64;")
    lines.append("  size_t len = 0;")
    lines.append("  char *buf = (char *)malloc(cap);")
    lines.append("  if (buf == NULL) { fprintf(stderr, \"out of memory\\n\"); exit(1); }")
    lines.append("  buf[0] = 0;")
    lines.append("  const char *cursor = s;")
    lines.append("  for (;;) {")
    lines.append("    const char *hit = from_len == 0 ? cursor : strstr(cursor, from);")
    lines.append("    size_t chunk = hit == NULL ? strlen(cursor) : (size_t)(hit - cursor);")
    lines.append("    size_t need = len + chunk + to_len + 1;")
    lines.append("    while (need > cap) {")
    lines.append("      cap *= 2;")
    lines.append("      buf = (char *)realloc(buf, cap);")
    lines.append("      if (buf == NULL) { fprintf(stderr, \"out of memory\\n\"); exit(1); }")
    lines.append("    }")
    lines.append("    memcpy(buf + len, cursor, chunk);")
    lines.append("    len += chunk;")
    lines.append("    if (hit == NULL) break;")
    lines.append("    memcpy(buf + len, to, to_len);")
    lines.append("    len += to_len;")
    lines.append("    cursor = hit + from_len;")
    lines.append("    if (from_len == 0) {")
    lines.append("      if (*cursor == 0) break;")
    lines.append("      size_t n = utf8_char_len(cursor);")
    lines.append("      need = len + n + 1;")
    lines.append("      while (need > cap) {")
    lines.append("        cap *= 2;")
    lines.append("        buf = (char *)realloc(buf, cap);")
    lines.append("        if (buf == NULL) { fprintf(stderr, \"out of memory\\n\"); exit(1); }")
    lines.append("      }")
    lines.append("      memcpy(buf + len, cursor, n);")
    lines.append("      len += n;")
    lines.append("      cursor += n;")
    lines.append("      if (*cursor == 0) {")
    lines.append("        need = len + to_len + 1;")
    lines.append("        while (need > cap) {")
    lines.append("          cap *= 2;")
    lines.append("          buf = (char *)realloc(buf, cap);")
    lines.append("          if (buf == NULL) { fprintf(stderr, \"out of memory\\n\"); exit(1); }")
    lines.append("        }")
    lines.append("        memcpy(buf + len, to, to_len);")
    lines.append("        len += to_len;")
    lines.append("        break;")
    lines.append("      }")
    lines.append("    }")
    lines.append("  }")
    lines.append("  buf[len] = 0;")
    lines.append("  value *out = vstr(buf);")
    lines.append("  free(buf);")
    lines.append("  return out;")
    lines.append("}")
    lines.append("static int sort_compare(value *a, value *b) {")
    lines.append("  const char *l = value_text(a);")
    lines.append("  const char *r = value_text(b);")
    lines.append("  if (a->kind == VK_NUM && b->kind == VK_NUM) {")
    lines.append("    int32_t li = to_int(l);")
    lines.append("    int32_t ri = to_int(r);")
    lines.append("    if (li < ri) return -1;")
    lines.append("    if (li > ri) return 1;")
    lines.append("    return 0;")
    lines.append("  }")
    lines.append("  return strcmp(l, r);")
    lines.append("}")
    lines.append("static const unsigned int zepa_sha_k[64] = {0x428a2f98u,0x71374491u,0xb5c0fbcfu,0xe9b5dba5u,0x3956c25bu,0x59f111f1u,0x923f82a4u,0xab1c5ed5u,0xd807aa98u,0x12835b01u,0x243185beu,0x550c7dc3u,0x72be5d74u,0x80deb1feu,0x9bdc06a7u,0xc19bf174u,0xe49b69c1u,0xefbe4786u,0x0fc19dc6u,0x240ca1ccu,0x2de92c6fu,0x4a7484aau,0x5cb0a9dcu,0x76f988dau,0x983e5152u,0xa831c66du,0xb00327c8u,0xbf597fc7u,0xc6e00bf3u,0xd5a79147u,0x06ca6351u,0x14292967u,0x27b70a85u,0x2e1b2138u,0x4d2c6dfcu,0x53380d13u,0x650a7354u,0x766a0abbu,0x81c2c92eu,0x92722c85u,0xa2bfe8a1u,0xa81a664bu,0xc24b8b70u,0xc76c51a3u,0xd192e819u,0xd6990624u,0xf40e3585u,0x106aa070u,0x19a4c116u,0x1e376c08u,0x2748774cu,0x34b0bcb5u,0x391c0cb3u,0x4ed8aa4au,0x5b9cca4fu,0x682e6ff3u,0x748f82eeu,0x78a5636fu,0x84c87814u,0x8cc70208u,0x90befffau,0xa4506cebu,0xbef9a3f7u,0xc67178f2u};")
    lines.append("#define ZEPA_ROR(x,n) (((x) >> (n)) | ((x) << (32 - (n))))")
    lines.append("static void zepa_sha256(const unsigned char *data, size_t len, unsigned char out[32]) {")
    lines.append("  unsigned int h[8] = {0x6a09e667u,0xbb67ae85u,0x3c6ef372u,0xa54ff53au,0x510e527fu,0x9b05688cu,0x1f83d9abu,0x5be0cd19u};")
    lines.append("  size_t total = ((len + 9 + 63) / 64) * 64;")
    lines.append("  unsigned char *msg = (unsigned char *)calloc(total, 1);")
    lines.append("  if (msg == NULL) { fprintf(stderr, \"out of memory\\n\"); exit(1); }")
    lines.append("  memcpy(msg, data, len); msg[len] = 0x80;")
    lines.append("  unsigned long long bits = (unsigned long long)len * 8ULL;")
    lines.append("  int i; for (i = 0; i < 8; ++i) msg[total - 1 - i] = (unsigned char)(bits >> (8 * i));")
    lines.append("  size_t block;")
    lines.append("  for (block = 0; block < total; block += 64) {")
    lines.append("    unsigned int w[64];")
    lines.append("    for (i = 0; i < 16; ++i) w[i] = ((unsigned int)msg[block+4*i] << 24) | ((unsigned int)msg[block+4*i+1] << 16) | ((unsigned int)msg[block+4*i+2] << 8) | (unsigned int)msg[block+4*i+3];")
    lines.append("    for (i = 16; i < 64; ++i) { unsigned int s0 = ZEPA_ROR(w[i-15],7) ^ ZEPA_ROR(w[i-15],18) ^ (w[i-15] >> 3); unsigned int s1 = ZEPA_ROR(w[i-2],17) ^ ZEPA_ROR(w[i-2],19) ^ (w[i-2] >> 10); w[i] = w[i-16] + s0 + w[i-7] + s1; }")
    lines.append("    unsigned int a=h[0],b=h[1],c=h[2],d=h[3],e=h[4],f=h[5],g=h[6],hh=h[7];")
    lines.append("    for (i = 0; i < 64; ++i) { unsigned int s1 = ZEPA_ROR(e,6) ^ ZEPA_ROR(e,11) ^ ZEPA_ROR(e,25); unsigned int ch = (e & f) ^ ((~e) & g); unsigned int t1 = hh + s1 + ch + zepa_sha_k[i] + w[i]; unsigned int s0 = ZEPA_ROR(a,2) ^ ZEPA_ROR(a,13) ^ ZEPA_ROR(a,22); unsigned int maj = (a & b) ^ (a & c) ^ (b & c); unsigned int t2 = s0 + maj; hh=g; g=f; f=e; e=d+t1; d=c; c=b; b=a; a=t1+t2; }")
    lines.append("    h[0]+=a; h[1]+=b; h[2]+=c; h[3]+=d; h[4]+=e; h[5]+=f; h[6]+=g; h[7]+=hh;")
    lines.append("  }")
    lines.append("  free(msg);")
    lines.append("  for (i = 0; i < 8; ++i) { out[4*i] = (unsigned char)(h[i] >> 24); out[4*i+1] = (unsigned char)(h[i] >> 16); out[4*i+2] = (unsigned char)(h[i] >> 8); out[4*i+3] = (unsigned char)h[i]; }")
    lines.append("}")
    lines.append("static void zepa_hmac_sha256(const unsigned char *key, size_t key_len, const unsigned char *data, size_t len, unsigned char out[32]) {")
    lines.append("  unsigned char key_block[64]; memset(key_block, 0, 64);")
    lines.append("  if (key_len > 64) zepa_sha256(key, key_len, key_block); else memcpy(key_block, key, key_len);")
    lines.append("  unsigned char *inner = (unsigned char *)malloc(64 + len);")
    lines.append("  unsigned char *outer = (unsigned char *)malloc(64 + 32);")
    lines.append("  if (inner == NULL || outer == NULL) { fprintf(stderr, \"out of memory\\n\"); exit(1); }")
    lines.append("  int i; for (i = 0; i < 64; ++i) { inner[i] = (unsigned char)(key_block[i] ^ 0x36); outer[i] = (unsigned char)(key_block[i] ^ 0x5c); }")
    lines.append("  memcpy(inner + 64, data, len);")
    lines.append("  unsigned char inner_hash[32]; zepa_sha256(inner, 64 + len, inner_hash);")
    lines.append("  memcpy(outer + 64, inner_hash, 32);")
    lines.append("  zepa_sha256(outer, 64 + 32, out);")
    lines.append("  free(inner); free(outer);")
    lines.append("}")
    lines.append("static void zepa_hex_encode(const unsigned char *data, size_t len, char *out) {")
    lines.append("  static const char *digits = \"0123456789abcdef\";")
    lines.append("  size_t i; for (i = 0; i < len; ++i) { out[2*i] = digits[data[i] >> 4]; out[2*i+1] = digits[data[i] & 15]; } out[2*len] = 0;")
    lines.append("}")
    lines.append("static size_t zepa_b64url_encode(const unsigned char *data, size_t len, char *out) {")
    lines.append("  static const char *alpha = \"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_\";")
    lines.append("  size_t i = 0, o = 0;")
    lines.append("  while (i + 3 <= len) { unsigned int v = ((unsigned int)data[i] << 16) | ((unsigned int)data[i+1] << 8) | data[i+2]; out[o++] = alpha[(v >> 18) & 63]; out[o++] = alpha[(v >> 12) & 63]; out[o++] = alpha[(v >> 6) & 63]; out[o++] = alpha[v & 63]; i += 3; }")
    lines.append("  if (len - i == 1) { unsigned int v = (unsigned int)data[i] << 16; out[o++] = alpha[(v >> 18) & 63]; out[o++] = alpha[(v >> 12) & 63]; }")
    lines.append("  if (len - i == 2) { unsigned int v = ((unsigned int)data[i] << 16) | ((unsigned int)data[i+1] << 8); out[o++] = alpha[(v >> 18) & 63]; out[o++] = alpha[(v >> 12) & 63]; out[o++] = alpha[(v >> 6) & 63]; }")
    lines.append("  out[o] = 0; return o;")
    lines.append("}")
    lines.append("static int zepa_b64url_value(char c) {")
    lines.append("  if (c >= 'A' && c <= 'Z') return c - 'A';")
    lines.append("  if (c >= 'a' && c <= 'z') return c - 'a' + 26;")
    lines.append("  if (c >= '0' && c <= '9') return c - '0' + 52;")
    lines.append("  if (c == '-') return 62;")
    lines.append("  if (c == '_') return 63;")
    lines.append("  return -1;")
    lines.append("}")
    lines.append("static long zepa_b64url_decode(const char *text, unsigned char *out, size_t cap) {")
    lines.append("  size_t len = strlen(text);")
    lines.append("  while (len > 0 && text[len-1] == '=') len--;")
    lines.append("  if (len % 4 == 1) return -1;")
    lines.append("  size_t i = 0, o = 0;")
    lines.append("  while (i + 4 <= len) { int a=zepa_b64url_value(text[i]), b=zepa_b64url_value(text[i+1]), c=zepa_b64url_value(text[i+2]), d=zepa_b64url_value(text[i+3]); if (a<0||b<0||c<0||d<0||o+3>cap) return -1; out[o++]=(unsigned char)((a<<2)|(b>>4)); out[o++]=(unsigned char)(((b&15)<<4)|(c>>2)); out[o++]=(unsigned char)(((c&3)<<6)|d); i += 4; }")
    lines.append("  if (len - i == 2) { int a=zepa_b64url_value(text[i]), b=zepa_b64url_value(text[i+1]); if (a<0||b<0||o+1>cap) return -1; out[o++]=(unsigned char)((a<<2)|(b>>4)); }")
    lines.append("  if (len - i == 3) { int a=zepa_b64url_value(text[i]), b=zepa_b64url_value(text[i+1]), c=zepa_b64url_value(text[i+2]); if (a<0||b<0||c<0||o+2>cap) return -1; out[o++]=(unsigned char)((a<<2)|(b>>4)); out[o++]=(unsigned char)(((b&15)<<4)|(c>>2)); }")
    lines.append("  return (long)o;")
    lines.append("}")
    lines.append("static value *sha256_builtin(value *v) { if (v->kind != VK_STR) zepa_fail(\"sha256 expects text\"); unsigned char digest[32]; char hex[65]; zepa_sha256((const unsigned char *)(v->str ? v->str : \"\"), strlen(v->str ? v->str : \"\"), digest); zepa_hex_encode(digest, 32, hex); return vstr(hex); }")
    lines.append("static value *hmac_builtin(value *key, value *message, int url) { if (key->kind != VK_STR) zepa_fail(url ? \"hmac_sha256_base64url expects a text key\" : \"hmac_sha256 expects a text key\"); if (message->kind != VK_STR) zepa_fail(url ? \"hmac_sha256_base64url expects a text message\" : \"hmac_sha256 expects a text message\"); const char *k = key->str ? key->str : \"\"; const char *m = message->str ? message->str : \"\"; if (k[0] == 0) zepa_fail(\"hmac_sha256 expects a non-empty key\"); unsigned char digest[32]; zepa_hmac_sha256((const unsigned char *)k, strlen(k), (const unsigned char *)m, strlen(m), digest); if (url) { char encoded[64]; zepa_b64url_encode(digest, 32, encoded); return vstr(encoded); } char hex[65]; zepa_hex_encode(digest, 32, hex); return vstr(hex); }")
    lines.append("static value *b64url_encode_builtin(value *v) { if (v->kind != VK_STR) zepa_fail(\"base64url_encode expects text\"); const char *text = v->str ? v->str : \"\"; char *encoded = (char *)malloc(strlen(text) * 2 + 8); if (encoded == NULL) { fprintf(stderr, \"out of memory\\n\"); exit(1); } zepa_b64url_encode((const unsigned char *)text, strlen(text), encoded); value *out = vstr(encoded); free(encoded); return out; }")
    lines.append("static value *b64url_decode_builtin(value *v) { if (v->kind != VK_STR) zepa_fail(\"base64url_decode expects text\"); const char *text = v->str ? v->str : \"\"; unsigned char *decoded = (unsigned char *)malloc(strlen(text) + 8); if (decoded == NULL) { fprintf(stderr, \"out of memory\\n\"); exit(1); } long n = zepa_b64url_decode(text, decoded, strlen(text) + 7); if (n < 0) { free(decoded); zepa_fail(\"base64url_decode failed: invalid base64url\"); } decoded[n] = 0; value *out = vstr((const char *)decoded); free(decoded); return out; }")
    lines.append("static value *constant_time_equals_builtin(value *left, value *right) { if (left->kind != VK_STR || right->kind != VK_STR) zepa_fail(\"constant_time_equals expects text\"); const char *a = left->str ? left->str : \"\"; const char *b = right->str ? right->str : \"\"; size_t la = strlen(a), lb = strlen(b); size_t n = la > lb ? la : lb; unsigned int diff = (unsigned int)(la ^ lb); for (size_t i = 0; i < n; ++i) { unsigned char ca = i < la ? (unsigned char)a[i] : 0; unsigned char cb = i < lb ? (unsigned char)b[i] : 0; diff |= (unsigned int)(ca ^ cb); } return vbool(diff == 0); }")
    lines.append("static value *list_sort_value(value *list) {")
    lines.append("  if (list->kind != VK_LIST) zepa_fail(\"sort expects a list\");")
    lines.append("  { int seen_num = 0; int seen_str = 0; for (int i = 0; i < list->count; ++i) { if (list->items[i]->kind == VK_NUM) seen_num = 1; else if (list->items[i]->kind == VK_STR) seen_str = 1; else zepa_fail(\"sort expects a list of numbers or text\"); } if (seen_num && seen_str) zepa_fail(\"sort expects a list of numbers or text\"); }")
    lines.append("  value *out = vlist();")
    lines.append("  for (int i = 0; i < list->count; ++i) list_push(out, list->items[i]);")
    lines.append("  for (int i = 1; i < out->count; ++i) {")
    lines.append("    value *item = out->items[i];")
    lines.append("    int j = i - 1;")
    lines.append("    while (j >= 0 && sort_compare(out->items[j], item) > 0) {")
    lines.append("      out->items[j + 1] = out->items[j];")
    lines.append("      j--;")
    lines.append("    }")
    lines.append("    out->items[j + 1] = item;")
    lines.append("  }")
    lines.append("  return out;")
    lines.append("}")
    lines.append("static value *range_value(value *start_v, value *end_v) {")
    lines.append("  long start = to_int(value_text(start_v));")
    lines.append("  long end = to_int(value_text(end_v));")
    lines.append("  value *out = vlist();")
    lines.append("  for (long i = start; i < end; ++i) list_push(out, vnum(from_int((int32_t)i)));")
    lines.append("  return out;")
    lines.append("}")
    lines.append("static value *type_value(value *v) {")
    lines.append("  if (v == NULL) return vstr(\"none\");")
    lines.append("  switch (v->kind) {")
    lines.append("    case VK_LIST: return vstr(\"list\");")
    lines.append("    case VK_MAP: return vstr(\"map\");")
    lines.append("    case VK_NONE: return vstr(\"none\");")
    lines.append("    case VK_SOME: return vstr(\"option\");")
    lines.append("    case VK_ERROR: return vstr(\"result\");")
    lines.append("    case VK_TASK: return vstr(\"future\");")
    lines.append("    case VK_OBJECT: return vstr(v->str ? v->str : \"object\");")
    lines.append("    default: break;")
    lines.append("  }")
    lines.append("  if (v->kind == VK_BOOL) return vstr(\"bool\");")
    lines.append("  if (v->kind == VK_NUM) return vstr(\"number\");")
    lines.append("  return vstr(\"text\");")
    lines.append("}")
    lines.append("static const char *g_json_cursor = NULL;")
    lines.append("static void json_skip_space(void) {")
    lines.append("  while (*g_json_cursor == ' ' || *g_json_cursor == '\\t' || *g_json_cursor == '\\n' || *g_json_cursor == '\\r') g_json_cursor++;")
    lines.append("}")
    lines.append("static value *json_parse_any(void);")
    lines.append("static value *json_parse_string(void) {")
    lines.append("  g_json_cursor++;")
    lines.append("  size_t cap = 64;")
    lines.append("  size_t len = 0;")
    lines.append("  char *buf = (char *)malloc(cap);")
    lines.append("  if (buf == NULL) { fprintf(stderr, \"out of memory\\n\"); exit(1); }")
    lines.append("  while (*g_json_cursor != 0 && *g_json_cursor != '\"') {")
    lines.append("    char chunk[8];")
    lines.append("    size_t n = 0;")
    lines.append("    if (*g_json_cursor == '\\\\') {")
    lines.append("      g_json_cursor++;")
    lines.append("      char esc = *g_json_cursor;")
    lines.append("      if (esc == 'n') chunk[n++] = '\\n';")
    lines.append("      else if (esc == 't') chunk[n++] = '\\t';")
    lines.append("      else if (esc == 'r') chunk[n++] = '\\r';")
    lines.append("      else if (esc == 'b') chunk[n++] = '\\b';")
    lines.append("      else if (esc == 'f') chunk[n++] = '\\f';")
    lines.append("      else if (esc == 'u') {")
    lines.append("        unsigned code = 0;")
    lines.append("        for (int i = 0; i < 4; ++i) {")
    lines.append("          g_json_cursor++;")
    lines.append("          char h = *g_json_cursor;")
    lines.append("          code *= 16;")
    lines.append("          if (h >= '0' && h <= '9') code += (unsigned)(h - '0');")
    lines.append("          else if (h >= 'a' && h <= 'f') code += (unsigned)(h - 'a' + 10);")
    lines.append("          else if (h >= 'A' && h <= 'F') code += (unsigned)(h - 'A' + 10);")
    lines.append("        }")
    lines.append("        if (code >= 0xD800 && code <= 0xDBFF && g_json_cursor[1] == '\\\\' && g_json_cursor[2] == 'u') {")
    lines.append("          const char *save = g_json_cursor;")
    lines.append("          g_json_cursor += 2;")
    lines.append("          unsigned low = 0;")
    lines.append("          int valid = 1;")
    lines.append("          for (int i = 0; i < 4; ++i) {")
    lines.append("            g_json_cursor++;")
    lines.append("            char h = *g_json_cursor;")
    lines.append("            low *= 16;")
    lines.append("            if (h >= '0' && h <= '9') low += (unsigned)(h - '0');")
    lines.append("            else if (h >= 'a' && h <= 'f') low += (unsigned)(h - 'a' + 10);")
    lines.append("            else if (h >= 'A' && h <= 'F') low += (unsigned)(h - 'A' + 10);")
    lines.append("            else valid = 0;")
    lines.append("          }")
    lines.append("          if (valid && low >= 0xDC00 && low <= 0xDFFF) {")
    lines.append("            code = 0x10000 + ((code - 0xD800) << 10) + (low - 0xDC00);")
    lines.append("          } else {")
    lines.append("            g_json_cursor = save;")
    lines.append("          }")
    lines.append("        }")
    lines.append("        if (code < 0x80) {")
    lines.append("          chunk[n++] = (char)code;")
    lines.append("        } else if (code < 0x800) {")
    lines.append("          chunk[n++] = (char)(0xC0 | (code >> 6));")
    lines.append("          chunk[n++] = (char)(0x80 | (code & 0x3F));")
    lines.append("        } else if (code < 0x10000) {")
    lines.append("          chunk[n++] = (char)(0xE0 | (code >> 12));")
    lines.append("          chunk[n++] = (char)(0x80 | ((code >> 6) & 0x3F));")
    lines.append("          chunk[n++] = (char)(0x80 | (code & 0x3F));")
    lines.append("        } else {")
    lines.append("          chunk[n++] = (char)(0xF0 | (code >> 18));")
    lines.append("          chunk[n++] = (char)(0x80 | ((code >> 12) & 0x3F));")
    lines.append("          chunk[n++] = (char)(0x80 | ((code >> 6) & 0x3F));")
    lines.append("          chunk[n++] = (char)(0x80 | (code & 0x3F));")
    lines.append("        }")
    lines.append("      } else {")
    lines.append("        chunk[n++] = esc;")
    lines.append("      }")
    lines.append("      if (*g_json_cursor != 0) g_json_cursor++;")
    lines.append("    } else {")
    lines.append("      n = utf8_char_len(g_json_cursor);")
    lines.append("      memcpy(chunk, g_json_cursor, n);")
    lines.append("      g_json_cursor += n;")
    lines.append("    }")
    lines.append("    while (len + n + 1 > cap) {")
    lines.append("      cap *= 2;")
    lines.append("      buf = (char *)realloc(buf, cap);")
    lines.append("      if (buf == NULL) { fprintf(stderr, \"out of memory\\n\"); exit(1); }")
    lines.append("    }")
    lines.append("    memcpy(buf + len, chunk, n);")
    lines.append("    len += n;")
    lines.append("  }")
    lines.append("  if (*g_json_cursor == '\"') g_json_cursor++;")
    lines.append("  buf[len] = 0;")
    lines.append("  value *out = vstr(buf);")
    lines.append("  free(buf);")
    lines.append("  return out;")
    lines.append("}")
    lines.append("static value *json_parse_any(void) {")
    lines.append("  json_skip_space();")
    lines.append("  char c = *g_json_cursor;")
    lines.append("  if (c == '\"') return json_parse_string();")
    lines.append("  if (c == '[') {")
    lines.append("    g_json_cursor++;")
    lines.append("    value *out = vlist();")
    lines.append("    json_skip_space();")
    lines.append("    if (*g_json_cursor == ']') { g_json_cursor++; return out; }")
    lines.append("    for (;;) {")
    lines.append("      list_push(out, json_parse_any());")
    lines.append("      json_skip_space();")
    lines.append("      if (*g_json_cursor == ',') { g_json_cursor++; continue; }")
    lines.append("      if (*g_json_cursor == ']') g_json_cursor++;")
    lines.append("      return out;")
    lines.append("    }")
    lines.append("  }")
    lines.append("  if (c == '{') {")
    lines.append("    g_json_cursor++;")
    lines.append("    value *out = vmap();")
    lines.append("    json_skip_space();")
    lines.append("    if (*g_json_cursor == '}') { g_json_cursor++; return out; }")
    lines.append("    for (;;) {")
    lines.append("      json_skip_space();")
    lines.append("      value *key = json_parse_string();")
    lines.append("      json_skip_space();")
    lines.append("      if (*g_json_cursor == ':') g_json_cursor++;")
    lines.append("      value *item = json_parse_any();")
    lines.append("      map_set(out, value_text(key), item);")
    lines.append("      json_skip_space();")
    lines.append("      if (*g_json_cursor == ',') { g_json_cursor++; continue; }")
    lines.append("      if (*g_json_cursor == '}') g_json_cursor++;")
    lines.append("      return out;")
    lines.append("    }")
    lines.append("  }")
    lines.append("  if (strncmp(g_json_cursor, \"true\", 4) == 0) { g_json_cursor += 4; return vbool(1); }")
    lines.append("  if (strncmp(g_json_cursor, \"false\", 5) == 0) { g_json_cursor += 5; return vbool(0); }")
    lines.append("  if (strncmp(g_json_cursor, \"null\", 4) == 0) { g_json_cursor += 4; return vnone(); }")
    lines.append("  const char *start = g_json_cursor;")
    lines.append("  while ((*g_json_cursor >= '0' && *g_json_cursor <= '9') || *g_json_cursor == '-' || *g_json_cursor == '+' || *g_json_cursor == '.' || *g_json_cursor == 'e' || *g_json_cursor == 'E') g_json_cursor++;")
    lines.append("  if (g_json_cursor == start) {")
    lines.append("    fprintf(stderr, \"from_json failed: unexpected character\\n\");")
    lines.append("    exit(1);")
    lines.append("  }")
    lines.append("  size_t n = (size_t)(g_json_cursor - start);")
    lines.append("  char *buf = (char *)malloc(n + 1);")
    lines.append("  if (buf == NULL) { fprintf(stderr, \"out of memory\\n\"); exit(1); }")
    lines.append("  memcpy(buf, start, n);")
    lines.append("  buf[n] = 0;")
    lines.append("  value *out = vnum(buf);")
    lines.append("  free(buf);")
    lines.append("  return out;")
    lines.append("}")
    lines.append("static value *json_parse_value(value *v) {")
    lines.append("  g_json_cursor = value_text(v);")
    lines.append("  value *out = json_parse_any();")
    lines.append("  json_skip_space();")
    lines.append("  return out;")
    lines.append("}")
    lines.append("static value *write_text_value(value *path, value *content);")
    lines.append("")
    lines.append("static value *read_file_text(const char *path) {")
    lines.append("  FILE *fh = fopen(path, \"rb\");")
    lines.append("  if (fh == NULL) return verr(\"read_file_failed\");")
    lines.append("  size_t cap = 4096;")
    lines.append("  size_t len = 0;")
    lines.append("  char *buf = (char *)malloc(cap);")
    lines.append("  if (buf == NULL) { fclose(fh); return verr(\"out_of_memory\"); }")
    lines.append("  size_t n;")
    lines.append("  while ((n = fread(buf + len, 1, cap - len - 1, fh)) > 0) {")
    lines.append("    len += n;")
    lines.append("    if (len + 1 >= cap) {")
    lines.append("      if (cap >= ZEPA_READ_MAX) break;")
    lines.append("      cap *= 2;")
    lines.append("      buf = (char *)realloc(buf, cap);")
    lines.append("      if (buf == NULL) { fclose(fh); return verr(\"out_of_memory\"); }")
    lines.append("    }")
    lines.append("  }")
    lines.append("  fclose(fh);")
    lines.append("  buf[len] = 0;")
    lines.append("  value *out = vstr(buf);")
    lines.append("  free(buf);")
    lines.append("  return out;")
    lines.append("}")
    lines.append("")
    lines.append("static value *write_file_text(const char *path, const char *content) {")
    lines.append("  FILE *fh = fopen(path, \"wb\");")
    lines.append("  if (fh == NULL) return vbool(0);")
    lines.append("  if (content != NULL && content[0] != 0) fwrite(content, 1, strlen(content), fh);")
    lines.append("  fclose(fh);")
    lines.append("  return vbool(1);")
    lines.append("}")
    lines.append("")
    lines.append("static value *write_text_value(value *path, value *content) {")
    lines.append("  value *written = write_file_text(value_text(path), value_text(content));")
    lines.append("  if (strcmp(value_text(written), \"true\") != 0) zepa_fail(\"write_text failed\");")
    lines.append("  return vnone();")
    lines.append("}")
    lines.append("")
    lines.append("static value *file_exists(const char *path) {")
    lines.append("  FILE *fh = fopen(path, \"rb\");")
    lines.append("  if (fh == NULL) return vbool(0);")
    lines.append("  fclose(fh);")
    lines.append("  return vbool(1);")
    lines.append("}")
    lines.append("")
    lines.append("/* Batch2 primitives: see _BUILTIN_SPECS note. */")
    lines.append("static value *env_builtin(value *name) { if (name->kind != VK_STR) zepa_fail(\"env expects a text key\"); const char *v = getenv(name->str ? name->str : \"\"); return vstr(v ? v : \"\"); }")
    lines.append("static value *has_env_builtin(value *name) { if (name->kind != VK_STR) zepa_fail(\"has_env expects a text key\"); return vbool(getenv(name->str ? name->str : \"\") != NULL); }")
    lines.append("static value *env_get_builtin(value *name, value *fallback) { if (name->kind != VK_STR || fallback->kind != VK_STR) zepa_fail(\"env_get expects two text arguments\"); const char *v = getenv(name->str ? name->str : \"\"); return vstr(v ? v : (fallback->str ? fallback->str : \"\")); }")
    # url_parse/config_dir/config_path: see _BUILTIN_SPECS note.
    lines.append('static value *vstr_len(const char *text, size_t len) { char *copy = (char *)malloc(len + 1); if (copy == NULL) zepa_fail("out of memory"); memcpy(copy, text, len); copy[len] = 0; value *out = vstr(copy); free(copy); return out; }')
    lines.append("static int url_port_parse(const char *text, size_t len, int32_t *out) { if (len == 0 || len > 5) return 0; int32_t value = 0; size_t i; for (i = 0; i < len; ++i) { if (text[i] < '0' || text[i] > '9') return 0; value = value * 10 + (text[i] - '0'); } if (value > 65535) return 0; *out = value; return 1; }")
    lines.append('static value *url_parse_builtin(value *input) {')
    lines.append('  if (input->kind != VK_STR) zepa_fail("url_parse expects a text URL");')
    lines.append('  const char *url = input->str ? input->str : ""; size_t len = strlen(url);')
    lines.append('  if (len > 8192) zepa_fail("url_parse input exceeds the 8192 byte limit");')
    lines.append('  const char *sep = strstr(url, "://");')
    lines.append('  if (sep == NULL) zepa_fail("url_parse expects an absolute URL with a scheme");')
    lines.append('  size_t scheme_len = (size_t)(sep - url); size_t i;')
    lines.append('  if (scheme_len == 0) zepa_fail("url_parse found an invalid scheme");')
    lines.append('  for (i = 0; i < scheme_len; ++i) { char c = url[i]; int ok = (c >= \'a\' && c <= \'z\') || (c >= \'A\' && c <= \'Z\') || (c >= \'0\' && c <= \'9\') || c == \'+\' || c == \'-\' || c == \'.\'; if (!ok) zepa_fail("url_parse found an invalid scheme"); }')
    lines.append('  const char *rest = sep + 3; size_t rest_len = len - scheme_len - 3;')
    lines.append('  size_t authority_end = rest_len;')
    lines.append("  for (i = 0; i < rest_len; ++i) { if (rest[i] == '/' || rest[i] == '?' || rest[i] == '#') { authority_end = i; break; } }")
    lines.append('  if (authority_end == 0) zepa_fail("url_parse requires a host");')
    lines.append('  size_t host_len = authority_end;')
    lines.append('  value *port = vnone();')
    lines.append("  if (rest[0] == '[') {")
    lines.append("    const char *close = memchr(rest, ']', authority_end);")
    lines.append('    if (close == NULL) zepa_fail("url_parse found an invalid IPv6 host");')
    lines.append('    host_len = (size_t)(close - rest) + 1;')
    lines.append('    if (host_len < authority_end) {')
    lines.append('      if (rest[host_len] != \':\') zepa_fail("url_parse found an invalid port");')
    lines.append('      int32_t parsed = 0;')
    lines.append('      if (!url_port_parse(rest + host_len + 1, authority_end - host_len - 1, &parsed)) zepa_fail("url_parse found an invalid port");')
    lines.append('      port = vsome(vnum(from_int(parsed)));')
    lines.append('    }')
    lines.append('  } else {')
    lines.append('    size_t colon = authority_end; int found = 0;')
    lines.append("    for (i = authority_end; i > 0; --i) { if (rest[i - 1] == ':') { colon = i - 1; found = 1; break; } }")
    lines.append('    if (found) {')
    lines.append('      int32_t parsed = 0;')
    lines.append('      if (!url_port_parse(rest + colon + 1, authority_end - colon - 1, &parsed)) zepa_fail("url_parse found an invalid port");')
    lines.append('      host_len = colon;')
    lines.append('      port = vsome(vnum(from_int(parsed)));')
    lines.append('    }')
    lines.append('  }')
    lines.append('  if (host_len == 0) zepa_fail("url_parse requires a host");')
    lines.append('  const char *suffix = rest + authority_end; size_t suffix_len = rest_len - authority_end;')
    lines.append('  const char *fragment = ""; size_t fragment_len = 0;')
    lines.append("  const char *hash = memchr(suffix, '#', suffix_len);")
    lines.append('  if (hash != NULL) { fragment = hash + 1; fragment_len = suffix_len - (size_t)(hash - suffix) - 1; suffix_len = (size_t)(hash - suffix); }')
    lines.append('  const char *path = suffix; size_t path_len = suffix_len;')
    lines.append('  const char *query = ""; size_t query_len = 0;')
    lines.append("  const char *qmark = memchr(suffix, '?', suffix_len);")
    lines.append('  if (qmark != NULL) { path_len = (size_t)(qmark - suffix); query = qmark + 1; query_len = suffix_len - path_len - 1; }')
    lines.append('  if (path_len == 0) { path = "/"; path_len = 1; }')
    lines.append('  char *scheme = (char *)malloc(scheme_len + 1);')
    lines.append('  if (scheme == NULL) zepa_fail("out of memory");')
    lines.append("  for (i = 0; i < scheme_len; ++i) { char c = url[i]; scheme[i] = (c >= 'A' && c <= 'Z') ? (char)(c - 'A' + 'a') : c; }")
    lines.append('  scheme[scheme_len] = 0;')
    lines.append('  value *out = vmap();')
    lines.append('  map_set(out, "scheme", vstr(scheme)); free(scheme);')
    lines.append('  map_set(out, "host", vstr_len(rest, host_len));')
    lines.append('  map_set(out, "path", vstr_len(path, path_len));')
    lines.append('  map_set(out, "query", vstr_len(query, query_len));')
    lines.append('  map_set(out, "fragment", vstr_len(fragment, fragment_len));')
    lines.append('  map_set(out, "port", port);')
    lines.append('  return out;')
    lines.append('}')
    lines.append('static value *config_dir_builtin(void) {')
    lines.append('#if defined(_WIN32)')
    lines.append('  const char *appdata = getenv("APPDATA");')
    lines.append('  if (appdata != NULL && appdata[0] != 0) return vstr(appdata);')
    lines.append('  const char *local = getenv("LOCALAPPDATA");')
    lines.append('  if (local != NULL && local[0] != 0) return vstr(local);')
    lines.append('  return vstr(".");')
    lines.append('#elif defined(__APPLE__)')
    lines.append('  const char *home = getenv("HOME");')
    lines.append('  if (home == NULL || home[0] == 0) return vstr(".");')
    lines.append('  size_t n = strlen(home) + 32; char *buf = (char *)malloc(n);')
    lines.append('  if (buf == NULL) zepa_fail("out of memory");')
    lines.append('  snprintf(buf, n, "%s/Library/Application Support", home);')
    lines.append('  value *out = vstr(buf); free(buf); return out;')
    lines.append('#else')
    lines.append('  const char *xdg = getenv("XDG_CONFIG_HOME");')
    lines.append('  if (xdg != NULL && xdg[0] != 0) return vstr(xdg);')
    lines.append('  const char *home = getenv("HOME");')
    lines.append('  if (home == NULL || home[0] == 0) return vstr(".");')
    lines.append('  size_t n = strlen(home) + 16; char *buf = (char *)malloc(n);')
    lines.append('  if (buf == NULL) zepa_fail("out of memory");')
    lines.append('  snprintf(buf, n, "%s/.config", home);')
    lines.append('  value *out = vstr(buf); free(buf); return out;')
    lines.append('#endif')
    lines.append('}')
    lines.append('static value *config_path_builtin(value *name) {')
    lines.append('  if (name->kind != VK_STR) zepa_fail("config_path expects a text file name");')
    lines.append('  const char *text = name->str ? name->str : "";')
    lines.append('  if (text[0] == 0 || strchr(text, \'/\') != NULL || strchr(text, \'\\\\\') != NULL || strcmp(text, ".") == 0 || strcmp(text, "..") == 0) zepa_fail("config_path expects a single relative file name");')
    lines.append('  value *dir = config_dir_builtin();')
    lines.append('  const char *dir_text = dir->str ? dir->str : ".";')
    lines.append('  size_t n = strlen(dir_text) + strlen(text) + 2; char *buf = (char *)malloc(n);')
    lines.append('  if (buf == NULL) zepa_fail("out of memory");')
    lines.append('#if defined(_WIN32)')
    lines.append('  snprintf(buf, n, "%s\\\\%s", dir_text, text);')
    lines.append('#else')
    lines.append('  snprintf(buf, n, "%s/%s", dir_text, text);')
    lines.append('#endif')
    lines.append('  value *out = vstr(buf); free(buf); return out;')
    lines.append('}')
    lines.append("static value *stderr_write_builtin(value *v) { if (v->kind != VK_STR) zepa_fail(\"stderr_write expects text\"); const char *text = v->str ? v->str : \"\"; size_t len = strlen(text); if (len > 8388608) zepa_fail(\"stderr_write exceeds the 8388608 byte limit\"); if (len > 0 && fwrite(text, 1, len, stderr) != len) zepa_fail(\"stderr_write failed\"); fflush(stderr); return vnum(from_int((int32_t)len)); }")
    lines.append("static value *codepoints_builtin(value *v) { if (v->kind != VK_STR) zepa_fail(\"codepoints expects text\"); const unsigned char *s = (const unsigned char *)(v->str ? v->str : \"\"); value *out = vlist(); size_t i = 0; while (s[i] != 0) { unsigned long cp; size_t n; if (s[i] < 0x80) { cp = s[i]; n = 1; } else if ((s[i] & 0xE0) == 0xC0 && (s[i + 1] & 0xC0) == 0x80) { cp = ((unsigned long)(s[i] & 0x1F) << 6) | (unsigned long)(s[i + 1] & 0x3F); n = 2; } else if ((s[i] & 0xF0) == 0xE0 && (s[i + 1] & 0xC0) == 0x80 && (s[i + 2] & 0xC0) == 0x80) { cp = ((unsigned long)(s[i] & 0x0F) << 12) | ((unsigned long)(s[i + 1] & 0x3F) << 6) | (unsigned long)(s[i + 2] & 0x3F); n = 3; } else if ((s[i] & 0xF8) == 0xF0 && (s[i + 1] & 0xC0) == 0x80 && (s[i + 2] & 0xC0) == 0x80 && (s[i + 3] & 0xC0) == 0x80) { cp = ((unsigned long)(s[i] & 0x07) << 18) | ((unsigned long)(s[i + 1] & 0x3F) << 12) | ((unsigned long)(s[i + 2] & 0x3F) << 6) | (unsigned long)(s[i + 3] & 0x3F); n = 4; } else { cp = s[i]; n = 1; } list_append_value(out, vnum(from_int((int32_t)cp))); i += n; } return out; }")
    lines.append("static void stdio_binary(void) {")
    lines.append("#if defined(_WIN32)")
    lines.append("  static int done = 0; if (!done) { done = 1; _setmode(_fileno(stdin), _O_BINARY); _setmode(_fileno(stdout), _O_BINARY); }")
    lines.append("#endif")
    lines.append("}")
    lines.append("static value *stdin_read_line_builtin(void) { stdio_binary(); size_t cap = 256; size_t len = 0; char *data = (char *)malloc(cap); if (data == NULL) zepa_fail(\"out of memory\"); int c; int any = 0; int saw_newline = 0; while ((c = fgetc(stdin)) != EOF) { any = 1; if (c == '\\n') { saw_newline = 1; break; } if (len + 1 >= cap) { cap *= 2; data = (char *)realloc(data, cap); if (data == NULL) zepa_fail(\"out of memory\"); } data[len++] = (char)c; if (len > 8388608) { free(data); zepa_fail(\"stdin_read_line exceeds the 8388608 byte limit\"); } } if (!any) { free(data); return vnone(); } if (saw_newline && len > 0 && data[len - 1] == '\\r') len -= 1; data[len] = 0; value *out = vstr(data); free(data); return out; }")
    lines.append("static value *stdin_read_exact_builtin(value *v) { if (v->kind != VK_NUM) zepa_fail(\"stdin_read_exact expects a byte count\"); long count = strtol(v->str ? v->str : \"0\", NULL, 10); if (count < 0 || count > 8388608) zepa_fail(\"stdin_read_exact byte count must be between 0 and 8388608\"); stdio_binary(); if (count == 0) return vstr(\"\"); char *data = (char *)malloc((size_t)count + 1); if (data == NULL) zepa_fail(\"out of memory\"); size_t filled = 0; while (filled < (size_t)count) { size_t got = fread(data + filled, 1, (size_t)count - filled, stdin); if (got == 0) { if (filled == 0) { free(data); return vnone(); } free(data); zepa_fail(\"stdin_read_exact reached end of input before the requested byte count\"); } filled += got; } data[count] = 0; value *out = vstr(data); free(data); return out; }")
    lines.append("static value *stdout_write_builtin(value *v) { if (v->kind != VK_STR) zepa_fail(\"stdout_write expects text\"); stdio_binary(); const char *text = v->str ? v->str : \"\"; size_t len = strlen(text); if (len > 8388608) zepa_fail(\"stdout_write exceeds the 8388608 byte limit\"); if (len > 0 && fwrite(text, 1, len, stdout) != len) zepa_fail(\"stdout_write failed\"); return vnum(from_int((int32_t)len)); }")
    lines.append("static value *stdout_flush_builtin(void) { if (fflush(stdout) != 0) zepa_fail(\"stdout_flush failed\"); return vnone(); }")
    lines.append("static value *platform_builtin(void) {")
    lines.append("#if defined(_WIN32)")
    lines.append("  return vstr(\"windows\");")
    lines.append("#elif defined(__APPLE__)")
    lines.append("  return vstr(\"macos\");")
    lines.append("#elif defined(__linux__)")
    lines.append("  return vstr(\"linux\");")
    lines.append("#else")
    lines.append("  return vstr(\"unknown\");")
    lines.append("#endif")
    lines.append("}")
    lines.append("static value *exe_suffix_builtin(void) {")
    lines.append("#if defined(_WIN32)")
    lines.append("  return vstr(\".exe\");")
    lines.append("#else")
    lines.append("  return vstr(\"\");")
    lines.append("#endif")
    lines.append("}")
    lines.append("static unsigned char *bytes_from_list(value *v, const char *name, size_t *out_len) { char buffer[128]; if (v->kind != VK_LIST) { snprintf(buffer, sizeof(buffer), \"%s expects a list of byte values\", name); zepa_fail(buffer); } if (v->count > 8388608) { snprintf(buffer, sizeof(buffer), \"%s exceeds the 8388608 byte limit\", name); zepa_fail(buffer); } unsigned char *bytes = (unsigned char *)malloc(v->count > 0 ? (size_t)v->count : 1); if (bytes == NULL) zepa_fail(\"out of memory\"); int i; for (i = 0; i < v->count; ++i) { value *item = v->items[i]; char *end = NULL; long n = item->kind == VK_NUM && item->str ? strtol(item->str, &end, 10) : -1; if (end == NULL || *end != 0 || n < 0 || n > 255) { snprintf(buffer, sizeof(buffer), \"%s expects byte values 0-255\", name); free(bytes); zepa_fail(buffer); } bytes[i] = (unsigned char)n; } *out_len = (size_t)v->count; return bytes; }")
    lines.append("static value *read_bytes_builtin(value *path) { if (path->kind != VK_STR) zepa_fail(\"read_bytes expects a text path\"); FILE *fh = fopen(path->str ? path->str : \"\", \"rb\"); if (fh == NULL) return verr(\"read_bytes_failed\"); value *out = vlist(); unsigned char chunk[8192]; size_t got; size_t total = 0; while ((got = fread(chunk, 1, sizeof(chunk), fh)) > 0) { total += got; if (total > 8388608) { fclose(fh); return verr(\"read_bytes_failed\"); } size_t i; for (i = 0; i < got; ++i) list_append_value(out, vnum(from_int((int32_t)chunk[i]))); } int failed = ferror(fh); fclose(fh); if (failed) return verr(\"read_bytes_failed\"); return out; }")
    lines.append("static value *write_bytes_builtin(value *path, value *content) { if (path->kind != VK_STR) zepa_fail(\"write_bytes expects a text path\"); size_t len = 0; unsigned char *bytes = bytes_from_list(content, \"write_bytes\", &len); FILE *fh = fopen(path->str ? path->str : \"\", \"wb\"); if (fh == NULL) { free(bytes); return vbool(0); } int ok = len == 0 || fwrite(bytes, 1, len, fh) == len; if (fclose(fh) != 0) ok = 0; free(bytes); return vbool(ok); }")
    lines.append("static value *sha256_bytes_builtin(value *v) { size_t len = 0; unsigned char *bytes = bytes_from_list(v, \"sha256_bytes\", &len); unsigned char digest[32]; char hex[65]; zepa_sha256(bytes, len, digest); free(bytes); zepa_hex_encode(digest, 32, hex); return vstr(hex); }")
    lines.append("static value *sha256_file_builtin(value *path) { if (path->kind != VK_STR) zepa_fail(\"sha256_file expects a text path\"); FILE *fh = fopen(path->str ? path->str : \"\", \"rb\"); if (fh == NULL) return verr(\"sha256_file_failed\"); size_t cap = 65536; size_t len = 0; unsigned char *buf = (unsigned char *)malloc(cap); if (buf == NULL) { fclose(fh); zepa_fail(\"out of memory\"); } size_t got; while ((got = fread(buf + len, 1, cap - len, fh)) > 0) { len += got; if (len == cap) { cap *= 2; buf = (unsigned char *)realloc(buf, cap); if (buf == NULL) { fclose(fh); zepa_fail(\"out of memory\"); } } } int failed = ferror(fh); fclose(fh); if (failed) { free(buf); return verr(\"sha256_file_failed\"); } unsigned char digest[32]; char hex[65]; zepa_sha256(buf, len, digest); free(buf); zepa_hex_encode(digest, 32, hex); return vstr(hex); }")
    lines.append("static int path_is_dir(const char *name) {")
    lines.append("#if defined(_WIN32)")
    lines.append("  DWORD attrs = GetFileAttributesA(name); return attrs != INVALID_FILE_ATTRIBUTES && (attrs & FILE_ATTRIBUTE_DIRECTORY) != 0;")
    lines.append("#else")
    lines.append("  struct stat st; return stat(name, &st) == 0 && S_ISDIR(st.st_mode);")
    lines.append("#endif")
    lines.append("}")
    lines.append("static value *make_dir_builtin(value *path) { if (path->kind != VK_STR) zepa_fail(\"make_dir expects a text path\"); const char *name = path->str ? path->str : \"\"; if (name[0] == 0) return vbool(0);")
    lines.append("#if defined(_WIN32)")
    lines.append("  if (_mkdir(name) == 0) return vbool(1);")
    lines.append("#else")
    lines.append("  if (mkdir(name, 0777) == 0) return vbool(1);")
    lines.append("#endif")
    lines.append("  return vbool(path_is_dir(name)); }")
    lines.append("static value *remove_file_builtin(value *path) { if (path->kind != VK_STR) zepa_fail(\"remove_file expects a text path\"); const char *name = path->str ? path->str : \"\"; if (name[0] == 0 || path_is_dir(name)) return vbool(0); return vbool(remove(name) == 0); }")
    lines.append("static value *remove_dir_builtin(value *path) { if (path->kind != VK_STR) zepa_fail(\"remove_dir expects a text path\"); const char *name = path->str ? path->str : \"\"; if (name[0] == 0) return vbool(0);")
    lines.append("#if defined(_WIN32)")
    lines.append("  return vbool(_rmdir(name) == 0);")
    lines.append("#else")
    lines.append("  return vbool(rmdir(name) == 0);")
    lines.append("#endif")
    lines.append("}")
    lines.append("static value *rename_path_builtin(value *from, value *to) { if (from->kind != VK_STR || to->kind != VK_STR) zepa_fail(\"rename_path expects two text paths\"); const char *src = from->str ? from->str : \"\"; const char *dst = to->str ? to->str : \"\"; if (src[0] == 0 || dst[0] == 0) return vbool(0); return vbool(rename(src, dst) == 0); }")
    lines.append("")
    lines.append("static value *string_length(value *v) {")
    lines.append("  const char *s = (v != NULL && v->str != NULL) ? v->str : \"\";")
    lines.append("  int32_t chars = 0;")
    lines.append("  for (const unsigned char *p = (const unsigned char *)s; *p != 0; ++p) {")
    lines.append("    if ((*p & 0xC0) != 0x80) chars++;")
    lines.append("  }")
    lines.append("  return vnum(from_int(chars));")
    lines.append("}")
    lines.append("")
    lines.append("static bool string_equals(value *a, value *b) {")
    lines.append("  const char *l = (a != NULL && a->str != NULL) ? a->str : \"\";")
    lines.append("  const char *r = (b != NULL && b->str != NULL) ? b->str : \"\";")
    lines.append("  return strcmp(l, r) == 0;")
    lines.append("}")
    lines.append("")
    lines.append("static bool values_equal(value *a, value *b) {")
    lines.append("  if (a == b) return true;")
    lines.append("  if (a == NULL || b == NULL) return false;")
    lines.append("  if (a->kind != b->kind) return false;")
    lines.append("  switch (a->kind) {")
    lines.append("    case VK_STR: case VK_NUM: case VK_BOOL: return string_equals(a, b);")
    lines.append("    case VK_NONE: return true;")
    lines.append("    case VK_ERROR: return string_equals(a, b);")
    lines.append("    case VK_SOME: return values_equal(a->items[0], b->items[0]);")
    lines.append("    case VK_LIST: {")
    lines.append("      if (a->count != b->count) return false;")
    lines.append("      for (int i = 0; i < a->count; ++i) {")
    lines.append("        if (!values_equal(a->items[i], b->items[i])) return false;")
    lines.append("      }")
    lines.append("      return true;")
    lines.append("    }")
    lines.append("    case VK_OBJECT: if (strcmp(a->str ? a->str : \"\", b->str ? b->str : \"\") != 0) return false;")
    lines.append("    /* fallthrough: fields compare like a map */")
    lines.append("    case VK_MAP: {")
    lines.append("      if (a->count != b->count) return false;")
    lines.append("      for (int i = 0; i < a->count; ++i) {")
    lines.append("        int idx = map_find(b, a->items[i]->str);")
    lines.append("        if (idx < 0) return false;")
    lines.append("        if (!values_equal(a->vals[i], b->vals[idx])) return false;")
    lines.append("      }")
    lines.append("      return true;")
    lines.append("    }")
    lines.append("    case VK_TASK: return a->task_id == b->task_id;")
    lines.append("  }")
    lines.append("  return false;")
    lines.append("}")
    lines.append("")
    lines.append("static value *json_serialize(value *v);")
    lines.append("")
    lines.append("static char *json_escape(const char *s) {")
    lines.append("  size_t cap = strlen(s) * 6 + 3;")
    lines.append("  char *buf = (char *)malloc(cap);")
    lines.append("  size_t len = 0;")
    lines.append("  buf[len++] = '\\\"';")
    lines.append("  for (const unsigned char *p = (const unsigned char *)s; *p != 0; ++p) {")
    lines.append("    unsigned char c = *p;")
    lines.append("    if (c == '\\\"' || c == '\\\\') { buf[len++] = '\\\\'; buf[len++] = (char)c; }")
    lines.append("    else if (c == '\\n') { buf[len++] = '\\\\'; buf[len++] = 'n'; }")
    lines.append("    else if (c == '\\r') { buf[len++] = '\\\\'; buf[len++] = 'r'; }")
    lines.append("    else if (c == '\\t') { buf[len++] = '\\\\'; buf[len++] = 't'; }")
    lines.append("    else if (c < 0x20) { len += (size_t)snprintf(buf + len, cap - len, \"\\\\u%04x\", c); }")
    lines.append("    else buf[len++] = (char)c;")
    lines.append("  }")
    lines.append("  buf[len++] = '\\\"';")
    lines.append("  buf[len] = 0;")
    lines.append("  return buf;")
    lines.append("}")
    lines.append("")
    lines.append("static char *json_text(value *v) {")
    lines.append("  if (v == NULL || v->kind == VK_NONE) return strdup(\"null\");")
    lines.append("  if (v->kind == VK_STR || v->kind == VK_ERROR) return json_escape(v->str ? v->str : \"\");")
    lines.append("  if (v->kind == VK_NUM || v->kind == VK_BOOL) return strdup(v->str ? v->str : \"0\");")
    lines.append("  if (v->kind == VK_SOME) return json_text(v->items[0]);")
    lines.append("  if (v->kind == VK_LIST || v->kind == VK_MAP || v->kind == VK_OBJECT) {")
    lines.append("    size_t cap = 64; size_t len = 0;")
    lines.append("    char *buf = (char *)malloc(cap);")
    lines.append("    buf[len++] = v->kind == VK_LIST ? '[' : '{';")
    lines.append("    for (int i = 0; i < v->count; ++i) {")
    lines.append("      char *part = NULL;")
    lines.append("      if (v->kind == VK_MAP || v->kind == VK_OBJECT) {")
    lines.append("        char *key = json_escape(v->items[i]->str ? v->items[i]->str : \"\");")
    lines.append("        char *val = json_text(v->vals[i]);")
    lines.append("        part = (char *)malloc(strlen(key) + strlen(val) + 2);")
    lines.append("        sprintf(part, \"%s:%s\", key, val);")
    lines.append("        free(key); free(val);")
    lines.append("      } else {")
    lines.append("        part = json_text(v->items[i]);")
    lines.append("      }")
    lines.append("      size_t need = len + strlen(part) + 3;")
    lines.append("      while (need > cap) { cap *= 2; buf = (char *)realloc(buf, cap); }")
    lines.append("      if (i > 0) buf[len++] = ',';")
    lines.append("      strcpy(buf + len, part); len += strlen(part); free(part);")
    lines.append("    }")
    lines.append("    buf[len++] = v->kind == VK_LIST ? ']' : '}';")
    lines.append("    buf[len] = 0;")
    lines.append("    return buf;")
    lines.append("  }")
    lines.append("  return strdup(\"null\");")
    lines.append("}")
    lines.append("")
    lines.append("static value *json_serialize(value *v) {")
    lines.append("  char *s = json_text(v);")
    lines.append("  value *out = vstr(s);")
    lines.append("  free(s);")
    lines.append("  return out;")
    lines.append("}")
    lines.append("")
    lines.append("")
    lines.append("static char *fmt(value *v);")
    lines.append("")
    lines.append("static char *fmt(value *v) {")
    lines.append("  if (v == NULL) return strdup(\"\");")
    lines.append("  if (v->kind == VK_STR || v->kind == VK_NUM || v->kind == VK_BOOL) return strdup(v->str ? v->str : \"\");")
    lines.append("  if (v->kind == VK_NONE) return strdup(\"none\");")
    lines.append("  if (v->kind == VK_ERROR) {")
    lines.append("    size_t n = strlen(v->str ? v->str : \"\") + 32;")
    lines.append("    char *buf = (char *)malloc(n);")
    lines.append("    snprintf(buf, n, \"error(\\\"%s\\\")\", v->str ? v->str : \"\");")
    lines.append("    return buf;")
    lines.append("  }")
    lines.append("  if (v->kind == VK_SOME) {")
    lines.append("    char *inner = fmt(v->items[0]);")
    lines.append("    size_t n = strlen(inner) + 16;")
    lines.append("    char *buf = (char *)malloc(n);")
    lines.append("    snprintf(buf, n, \"some(%s)\", inner);")
    lines.append("    free(inner);")
    lines.append("    return buf;")
    lines.append("  }")
    lines.append("  if (v->kind == VK_TASK) {")
    lines.append("    char *buf = (char *)malloc(48);")
    lines.append("    snprintf(buf, 48, \"<task %d>\", v->task_id);")
    lines.append("    return buf;")
    lines.append("  }")
    lines.append("  if (v->kind == VK_LIST) {")
    lines.append("    size_t n = 16;")
    lines.append("    char **parts = (char **)malloc(sizeof(char *) * (v->count > 0 ? v->count : 1));")
    lines.append("    for (int i = 0; i < v->count; ++i) { parts[i] = fmt(v->items[i]); n += strlen(parts[i]) + 2; }")
    lines.append("    char *buf = (char *)malloc(n);")
    lines.append("    strcpy(buf, \"[\");")
    lines.append("    for (int i = 0; i < v->count; ++i) {")
    lines.append("      if (i > 0) strcat(buf, \", \");")
    lines.append("      strcat(buf, parts[i]);")
    lines.append("      free(parts[i]);")
    lines.append("    }")
    lines.append("    strcat(buf, \"]\");")
    lines.append("    free(parts);")
    lines.append("    return buf;")
    lines.append("  }")
    lines.append("  if (v->kind == VK_MAP || v->kind == VK_OBJECT) {")
    lines.append("    size_t n = 16;")
    lines.append("    char **parts = (char **)malloc(sizeof(char *) * (v->count > 0 ? v->count : 1));")
    lines.append("    for (int i = 0; i < v->count; ++i) {")
    lines.append("      char *val_s = fmt(v->vals[i]);")
    lines.append("      parts[i] = (char *)malloc(strlen(v->items[i]->str) + strlen(val_s) + 4);")
    lines.append("      sprintf(parts[i], \"%s: %s\", v->items[i]->str, val_s);")
    lines.append("      free(val_s);")
    lines.append("      n += strlen(parts[i]) + 2;")
    lines.append("    }")
    lines.append("    char *buf = (char *)malloc(n);")
    lines.append("    strcpy(buf, \"{\");")
    lines.append("    for (int i = 0; i < v->count; ++i) {")
    lines.append("      if (i > 0) strcat(buf, \", \");")
    lines.append("      strcat(buf, parts[i]);")
    lines.append("      free(parts[i]);")
    lines.append("    }")
    lines.append("    strcat(buf, \"}\");")
    lines.append("    free(parts);")
    lines.append("    return buf;")
    lines.append("  }")
    lines.append("  return strdup(\"\");")
    lines.append("}")
    lines.append("")
    lines.append("static void print_value(state *st, value *v) {")
    lines.append("  char *s = fmt(v);")
    lines.append("  if (st->output_count >= st->output_cap) {")
    lines.append("    st->output_cap = st->output_cap ? st->output_cap * 2 : 16;")
    lines.append("    st->output = (char **)realloc(st->output, sizeof(char *) * st->output_cap);")
    lines.append("  }")
    lines.append("  st->output[st->output_count++] = s;")
    lines.append("}")
    lines.append("")
    lines.append("static void call_push(state *st, int return_site, int argc) {")
    lines.append("  st->frames = (frame *)realloc(st->frames, sizeof(frame) * (st->frame_count + 1));")
    lines.append("  frame *f = &st->frames[st->frame_count++];")
    lines.append("  f->return_site = return_site;")
    lines.append("  f->saved_locals = st->locals;")
    lines.append("  f->saved_local_count = st->local_count;")
    lines.append("  f->saved_stack_count = st->stack_count;")
    lines.append("  f->argc = argc;")
    lines.append("  /* The callee gets a fresh local array so parameter binding never")
    lines.append("     reallocates (or clobbers) the caller's locals. */")
    lines.append("  st->locals = NULL;")
    lines.append("  st->local_count = 0;")
    lines.append("}")
    lines.append("")
    lines.append("static int call_pop(state *st) {")
    lines.append("  if (st->frame_count == 0) return -1;")
    lines.append("  frame *f = &st->frames[--st->frame_count];")
    lines.append("  value *ret = NULL;")
    lines.append("  int callee_base = f->saved_stack_count - f->argc;")
    lines.append("  if (st->stack_count > callee_base) {")
    lines.append("    ret = st->stack[st->stack_count - 1];")
    lines.append("  }")
    lines.append("  st->stack_count = callee_base;")
    lines.append("  free(st->locals);")
    lines.append("  st->locals = f->saved_locals;")
    lines.append("  st->local_count = f->saved_local_count;")
    lines.append("  if (ret != NULL) push(st, ret);")
    lines.append("  return f->return_site;")
    lines.append("}")
    lines.append("")
    lines.append("#define ZEPA_MODULES_MAX 64")
    lines.append("static value *g_modules[ZEPA_MODULES_MAX];")
    lines.append("static char *g_module_names[ZEPA_MODULES_MAX];")
    lines.append("static int g_module_count = 0;")
    lines.append("static value *g_exports[ZEPA_MODULES_MAX];")
    lines.append("static int g_active_module = -1;")
    lines.append("")
    lines.append("static value *module_registry(const char *name) {")
    lines.append("  for (int i = 0; i < g_module_count; ++i) {")
    lines.append("    if (strcmp(g_module_names[i], name) == 0) { g_active_module = i; return g_modules[i]; }")
    lines.append("  }")
    lines.append("  if (g_module_count >= ZEPA_MODULES_MAX) { fprintf(stderr, \"module registry exhausted\\n\"); exit(1); }")
    lines.append("  g_modules[g_module_count] = vmap();")
    lines.append("  g_module_names[g_module_count] = strdup(name);")
    lines.append("  g_exports[g_module_count] = vmap();")
    lines.append("  g_active_module = g_module_count;")
    lines.append("  return g_modules[g_module_count++];")
    lines.append("}")
    lines.append("")
    lines.append("static void export_value(const char *name, value *v) {")
    lines.append("  if (g_module_count == 0) { module_registry(\"__main__\"); g_active_module = 0; }")
    lines.append("  map_set(g_exports[g_active_module], name, v);")
    lines.append("}")
    lines.append("")
    lines.append("#define ZEPA_TASKS_MAX 256")
    lines.append("static value *g_task_results[ZEPA_TASKS_MAX];")
    lines.append("static int g_task_count = 0;")
    lines.append("")
    lines.append("static value *task_run(int id) {")
    lines.append("  if (id >= 0 && id < g_task_count && g_task_results[id] != NULL) return g_task_results[id];")
    lines.append("  return vstr(\"\");")
    lines.append("}")
    lines.append("")
    lines.append("static value *async_new_value(value *payload) {")
    lines.append("  if (g_task_count >= ZEPA_TASKS_MAX) { fprintf(stderr, \"task registry exhausted\\n\"); exit(1); }")
    lines.append("  g_task_results[g_task_count] = payload;")
    lines.append("  value *task = vtask(g_task_count);")
    lines.append("  g_task_count++;")
    lines.append("  return task;")
    lines.append("}")
    lines.append("")
    lines.append("static void free_all(void) {")
    lines.append("  for (int i = 0; i < g_heap_count; ++i) {")
    lines.append("    value *v = g_heap[i];")
    lines.append("    free(v->str);")
    lines.append("    free(v->items);")
    lines.append("    free(v->vals);")
    lines.append("    free(v);")
    lines.append("  }")
    lines.append("  g_heap_count = 0;")
    lines.append("  memset(g_intern, 0, sizeof(g_intern));")
    lines.append("  for (int i = 0; i < g_module_count; ++i) free(g_module_names[i]);")
    lines.append("  g_module_count = 0;")
    lines.append("}")
    lines.append("")
    # Precompute function entry points. Methods (function_def with
    # an owner) and classes are indexed separately (M5): previously
    # a method overwrote / was overwritten by a plain function of
    # the same name in this dict.
    functions = {}
    methods = {}
    classes = {}
    all_defs = []
    for idx, instr in enumerate(program):
        if instr.get("op") == "function_def":
            info = {
                "entry": instr["entry"],
                "params": instr.get("params", []),
                "min_argc": instr.get("min_argc", len(instr.get("params", []))),
                "owner": instr.get("owner"),
                "name": instr["name"],
                "end": instr.get("end", instr["entry"]),
            }
            all_defs.append(info)
            if info["owner"]:
                methods[(info["owner"], info["name"])] = info
            else:
                functions[instr["name"]] = info
        elif instr.get("op") == "class_def":
            parents = instr.get("parents") or (
                [instr["base"]] if instr.get("base") else [])
            classes[instr["name"]] = {
                "parents": list(parents), "end": instr.get("end", idx + 1)}
    entry_bindings = {}
    for info in all_defs:
        entry_bindings[info["entry"]] = list(reversed(info["params"]))

    def _mro(class_name):
        """Class + ancestors, depth-first, cycle-safe (VM vm_class_mro
        shape for the single-parent chains seed lowering emits)."""
        out, seen = [], set()
        stack = [class_name]
        while stack:
            name = stack.pop(0)
            if name in seen:
                continue
            seen.add(name)
            out.append(name)
            for parent in classes.get(name, {}).get("parents", []):
                if parent not in seen:
                    stack.append(parent)
        return out

    def _resolve_method(class_name, method, after_owner=None):
        mro = _mro(class_name)
        start = 0
        if after_owner is not None:
            if after_owner not in mro:
                return None
            start = mro.index(after_owner) + 1
        for owner in mro[start:]:
            info = methods.get((owner, method))
            if info is not None:
                return info
        return None

    name_index = {}
    current_index = [0]

    def _name_index(name):
        if name not in name_index:
            name_index[name] = current_index[0]
            current_index[0] += 1
        return name_index[name]

    # Scope model: top-level bindings live in the process-wide globals table so
    # function frames can read (and mutate) them, while function-internal names
    # (including parameters) live in the per-call local array. A name that is
    # used as a parameter anywhere is treated as function-scoped everywhere so
    # shadowing stays consistent.
    function_ranges = []
    for instr in program:
        if instr.get("op") == "function_def":
            function_ranges.append((instr.get("entry", 0),
                                    instr.get("end", instr.get("entry", 0))))

    # Precomputed membership (was O(instructions x functions) linear scan).
    _in_function_flags = bytearray(len(program))
    for _start, _end in function_ranges:
        for _i in range(max(_start, 0), min(_end, len(program))):
            _in_function_flags[_i] = 1

    def _in_function(instr_index):
        return 0 <= instr_index < len(program) and bool(_in_function_flags[instr_index])

    param_names = set()
    for info in all_defs:
        param_names.update(info["params"])

    top_level_names = set()
    for instr_index, instr in enumerate(program):
        if instr.get("op") == "try_begin" and not _in_function(instr_index):
            bound = instr.get("binding")
            if bound and bound not in param_names:
                top_level_names.add(bound)
            continue
        if instr.get("op") not in ("store", "set_index"):
            continue
        if _in_function(instr_index):
            continue
        bound = instr.get("name")
        if bound and bound not in param_names:
            top_level_names.add(bound)

    global_index = {}

    def _global_index(name):
        if name not in global_index:
            global_index[name] = len(global_index)
        return global_index[name]

    def _store(name):
        if name in top_level_names:
            return f"  store_global(&st, {_global_index(name)}, pop(&st));"
        return f"  store_local(&st, {_name_index(name)}, pop(&st));"

    def _load(name):
        if name in top_level_names:
            return f"  push(&st, load_global(&st, {_global_index(name)}));"
        return f"  push(&st, load_local(&st, {_name_index(name)}, {json.dumps(name)}));"

    # Jump destinations and function entries become labels.
    label_targets = set()
    for idx, instr in enumerate(program):
        if instr.get("op") in ("jump", "jump_if_false", "jump_if_true", "try_begin"):
            label_targets.add(instr.get("target", idx))
    for fn_info in all_defs:
        label_targets.add(fn_info["entry"])
    for class_info in classes.values():
        label_targets.add(class_info["end"])
    label_targets.add(len(program))
    for idx, instr in enumerate(program):
        if instr.get("op") in ("function_def", "class_def"):
            label_targets.add(instr.get("end", 0))
        elif instr.get("op") in ("and", "or"):
            short_label = idx + len(program) + 1
            end_label = idx + len(program) + 2
            label_targets.add(short_label)
            label_targets.add(end_label)

    # Call sites get sequential ids for return dispatch (precomputed so
    # return instructions can reference every return site). Only calls to
    # Zepa-defined functions create frames, so only those sites get a return
    # label; builtin calls are dispatched natively without a frame.
    return_sites = []
    site_ids = {}
    for idx, instr in enumerate(program):
        if instr.get("op") == "call":
            site_ids[idx] = idx + 1
            if instr.get("name") in functions or instr.get("name") not in _BUILTIN_SPECS:
                return_sites.append(idx + 1)
        elif instr.get("op") in ("method_call", "super_call"):
            site_ids[idx] = idx + 1
            return_sites.append(idx + 1)
    # Return sites need their own labels to avoid conflicting with instruction indices
    for site in return_sites:
        label_targets.add(site)
    call_site_count = len(return_sites)

    def _const_push(value):
        """Emit a stack push for a constant with the correct value kind."""
        if value is None:
            return "  push(&st, vnone());"
        if isinstance(value, bool):
            return "  push(&st, vbool(%d));" % (1 if value else 0)
        if isinstance(value, float):
            # M5: was int(value) -- 1.5 silently became 1. Numbers are
            # integers in the language surface, but a float const in
            # canonical bytecode must round-trip (print/str/json),
            # not truncate. Arithmetic still goes through to_int.
            return "  push(&st, vnum(%s));" % json.dumps(repr(value))
        if isinstance(value, int):
            if -(2 ** 31) <= value < 2 ** 31:
                return "  push(&st, vnum(from_int(%d)));" % value
            return "  push(&st, vnum(%s));" % json.dumps(str(value))
        return "  push(&st, vstr(%s));" % json.dumps(str(value))

    lines.append("int main(int argc, char **argv) {")
    lines.append("  g_argc = argc;")
    lines.append("  g_argv = argv;")
    lines.append("  state st = {0};")
    lines.append("  g_state = &st;")
    lines.append("  value *a;")
    lines.append("  value *b;")
    lines.append("  value *c;")
    lines.append("  int32_t ia;")
    lines.append("  int32_t ib;")
    lines.append("  int target;")
    lines.append("")
    site_counter = 0
    for idx, instr in enumerate(program):
        if idx in label_targets:
            lines.append(f"label_{idx}: ;")
        if idx in entry_bindings:
            for param in entry_bindings[idx]:
                lines.append(f"  store_local(&st, {_name_index(param)}, pop(&st));")
        op = instr.get("op")
        if op == "const":
            lines.append(_const_push(instr["value"]))
        elif op == "store":
            lines.append(_store(instr["name"]))
        elif op == "load":
            lines.append(_load(instr["name"]))
        elif op == "jump":
            lines.append(f"  goto label_{instr['target']};")
        elif op == "jump_if_false":
            lines.append("  a = pop(&st);")
            lines.append(f"  if (!to_bool(a)) goto label_{instr['target']};")
        elif op == "jump_if_true":
            lines.append("  a = pop(&st);")
            lines.append(f"  if (to_bool(a)) goto label_{instr['target']};")
        elif op == "and":
            lines.append("  a = pop(&st);")
            lines.append("  b = pop(&st);")
            short_label = idx + len(program) + 1
            end_label = idx + len(program) + 2
            lines.append("  if (!to_bool(b)) { goto label_%d; }" % short_label)
            lines.append("  push(&st, vbool(to_bool(a)));")
            lines.append("  goto label_%d;" % end_label)
            lines.append("label_%d:" % short_label)
            lines.append("  push(&st, vbool(0));")
            lines.append("label_%d:" % end_label)
        elif op == "or":
            lines.append("  a = pop(&st);")
            lines.append("  b = pop(&st);")
            short_label = idx + len(program) + 1
            end_label = idx + len(program) + 2
            lines.append("  if (to_bool(b)) { goto label_%d; }" % short_label)
            lines.append("  push(&st, vbool(to_bool(a)));")
            lines.append("  goto label_%d;" % end_label)
            lines.append("label_%d:" % short_label)
            lines.append("  push(&st, vbool(1));")
            lines.append("label_%d:" % end_label)
        elif op in ("add", "subtract", "multiply", "divide", "remainder", "less", "greater",
                    "equal", "not_equal", "less_equal", "greater_equal", "in",
                    "str_concat", "list_concat"):
                lines.append("  b = pop(&st);")
                lines.append("  a = pop(&st);")
                lines.append("  ia = to_int(a->str);")
                lines.append("  ib = to_int(b->str);")
                if op == "add":
                    lines.append("  if (a->kind == VK_NUM && b->kind == VK_NUM) push(&st, vnum(from_int(ia + ib)));")
                    lines.append("  else push(&st, vconcat(a, b));")
                elif op == "subtract":
                    lines.append("  push(&st, vnum(from_int(ia - ib)));")
                elif op == "multiply":
                    lines.append("  push(&st, vnum(from_int(ia * ib)));")
                elif op == "divide":
                    lines.append("  if (ib == 0) zepa_fail(\"division by zero\");")
                    lines.append("  push(&st, vnum(from_int(ia / ib)));")
                elif op == "remainder":
                    lines.append("  if (ib == 0) zepa_fail(\"division by zero\");")
                    lines.append("  push(&st, vnum(from_int(ia % ib)));")
                elif op == "less":
                    # Text ordering is lexicographic, matching the
                    # Rust runtime and the owned C backend; mixed
                    # ordering is an invalid operation, not a
                    # numeric coercion of the text.
                    lines.append("  if (a->kind == VK_STR && b->kind == VK_STR) push(&st, vbool(strcmp(a->str, b->str) < 0));")
                    lines.append("  else if (a->kind == VK_NUM && b->kind == VK_NUM) push(&st, vbool(ia < ib));")
                    lines.append("  else zepa_fail(\"invalid operation\");")
                elif op == "less_equal":
                    # Text ordering is lexicographic, matching the
                    # Rust runtime and the owned C backend; mixed
                    # ordering is an invalid operation, not a
                    # numeric coercion of the text.
                    lines.append("  if (a->kind == VK_STR && b->kind == VK_STR) push(&st, vbool(strcmp(a->str, b->str) <= 0));")
                    lines.append("  else if (a->kind == VK_NUM && b->kind == VK_NUM) push(&st, vbool(ia <= ib));")
                    lines.append("  else zepa_fail(\"invalid operation\");")
                elif op == "greater":
                    # Text ordering is lexicographic, matching the
                    # Rust runtime and the owned C backend; mixed
                    # ordering is an invalid operation, not a
                    # numeric coercion of the text.
                    lines.append("  if (a->kind == VK_STR && b->kind == VK_STR) push(&st, vbool(strcmp(a->str, b->str) > 0));")
                    lines.append("  else if (a->kind == VK_NUM && b->kind == VK_NUM) push(&st, vbool(ia > ib));")
                    lines.append("  else zepa_fail(\"invalid operation\");")
                elif op == "greater_equal":
                    # Text ordering is lexicographic, matching the
                    # Rust runtime and the owned C backend; mixed
                    # ordering is an invalid operation, not a
                    # numeric coercion of the text.
                    lines.append("  if (a->kind == VK_STR && b->kind == VK_STR) push(&st, vbool(strcmp(a->str, b->str) >= 0));")
                    lines.append("  else if (a->kind == VK_NUM && b->kind == VK_NUM) push(&st, vbool(ia >= ib));")
                    lines.append("  else zepa_fail(\"invalid operation\");")
                elif op == "equal":
                    lines.append("  push(&st, vbool(values_equal(a, b)));")
                elif op == "not_equal":
                    lines.append("  push(&st, vbool(!values_equal(a, b)));")
                elif op == "in":
                    lines.append("  push(&st, contains_value(b, a));")
                elif op == "list_concat":
                    lines.append("  push(&st, vconcat(a, b));")
                elif op == "str_concat":
                    lines.append("  push(&st, vconcat(a, b));")
        elif op == "not":
            lines.append("  a = pop(&st);")
            lines.append("  push(&st, vbool(!to_bool(a)));")
        elif op == "dup":
            lines.append("  a = pop(&st);")
            lines.append("  push(&st, a);")
            lines.append("  push(&st, a);")
        elif op == "pop":
            lines.append("  (void)pop(&st);")
        elif op == "print":
            lines.append("  print_value(&st, pop(&st));")
        elif op == "try_begin":
            binding = instr.get("binding")
            if binding and binding in top_level_names:
                kind, index = 2, _global_index(binding)
            elif binding:
                kind, index = 1, _name_index(binding)
            else:
                kind, index = 0, 0
            lines.append("  { int zepa_h = zepa_handler_push(&st, %d, %d);" % (kind, index))
            lines.append("    if (setjmp(zepa_handler_jmp[zepa_h])) goto label_%d; }" % instr["target"])
        elif op == "try_end":
            lines.append("  zepa_handler_pop();")
        elif op == "raise":
            lines.append("  zepa_raise_value(pop(&st));")
        elif op == "return_value":
            lines.append("  a = pop(&st);")
            lines.append("  push(&st, a);")
            lines.append("  ia = call_pop(&st);")
            lines.append(f"  if (ia < 0) {{ goto label_{len(program)}; }}")
            lines.append("  goto return_dispatch;")
        elif op == "return_none":
            lines.append("  push(&st, vnone());")
            lines.append("  ia = call_pop(&st);")
            lines.append(f"  if (ia < 0) {{ goto label_{len(program)}; }}")
            lines.append("  goto return_dispatch;")
        elif op == "make_list":
            count = int(instr.get("count", 0))
            lines.append("  {")
            lines.append("    value *elems[64];")
            lines.append(f"    if ({count} > 64) {{ fprintf(stderr, \"make_list too large\\n\"); exit(1); }}")
            lines.append(f"    for (ia = {count} - 1; ia >= 0; --ia) elems[ia] = pop(&st);")
            lines.append("    c = vlist();")
            lines.append(f"    for (ia = 0; ia < {count}; ++ia) list_push(c, elems[ia]);")
            lines.append("    push(&st, c);")
            lines.append("  }")
        elif op == "list_len":
            lines.append("  a = pop(&st);")
            lines.append("  if (a->kind == VK_STR) { push(&st, string_length(a)); }")
            lines.append("  else if (a->kind == VK_LIST || a->kind == VK_MAP) { push(&st, vnum(from_int(a->count))); }")
            lines.append("  else zepa_fail(\"list_len_non_list\");")
        elif op == "list_get":
            lines.append("  b = pop(&st);")
            lines.append("  a = pop(&st);")
            lines.append("  push(&st, index_get(a, b));")
        elif op == "index":
            lines.append("  b = pop(&st);")
            lines.append("  a = pop(&st);")
            lines.append("  push(&st, index_get(a, b));")
        elif op == "list_set":
            lines.append("  c = pop(&st);")
            lines.append("  b = pop(&st);")
            lines.append("  a = pop(&st);")
            lines.append("  index_set(a, b, c);")
            lines.append("  push(&st, a);")
        elif op == "list_append":
            lines.append("  b = pop(&st);")
            lines.append("  a = pop(&st);")
            lines.append("  list_push(a, b);")
            lines.append("  push(&st, a);")
        elif op == "list_reverse":
            lines.append("  a = pop(&st);")
            lines.append("  c = vlist();")
            lines.append("  for (ia = a->count - 1; ia >= 0; --ia) list_push(c, a->items[ia]);")
            lines.append("  push(&st, c);")
        elif op == "list_contains":
            lines.append("  b = pop(&st);")
            lines.append("  a = pop(&st);")
            lines.append("  push(&st, contains_value(a, b));")
        elif op == "make_map":
            lines.append("  push(&st, vmap());")
        elif op == "map_set_pair":
            lines.append("  c = pop(&st);")
            lines.append("  b = pop(&st);")
            lines.append("  a = pop(&st);")
            lines.append("  map_set(a, b->str ? b->str : \"\", c);")
            lines.append("  push(&st, a);")
        elif op == "map_get":
            lines.append("  b = pop(&st);")
            lines.append("  a = pop(&st);")
            lines.append("  push(&st, map_get(a, b->str ? b->str : \"\"));")
        elif op == "map_set":
            lines.append("  c = pop(&st);")
            lines.append("  b = pop(&st);")
            lines.append("  a = pop(&st);")
            lines.append("  map_set(a, b->str ? b->str : \"\", c);")
            lines.append("  push(&st, a);")
        elif op == "map_has_key":
            lines.append("  b = pop(&st);")
            lines.append("  a = pop(&st);")
            lines.append("  push(&st, map_has_key(a, b->str ? b->str : \"\"));")
        elif op == "map_keys":
            lines.append("  a = pop(&st);")
            lines.append("  push(&st, map_keys(a));")
        elif op == "map_values":
            lines.append("  a = pop(&st);")
            lines.append("  push(&st, map_values(a));")
        elif op == "struct_new":
            lines.append("  push(&st, vmap());")
        elif op == "struct_get":
            lines.append("  b = pop(&st);")
            lines.append("  a = pop(&st);")
            lines.append("  push(&st, map_get(a, b->str ? b->str : \"\"));")
        elif op == "struct_set":
            lines.append("  c = pop(&st);")
            lines.append("  b = pop(&st);")
            lines.append("  a = pop(&st);")
            lines.append("  map_set(a, b->str ? b->str : \"\", c);")
            lines.append("  push(&st, a);")
        elif op == "struct_has_field":
            lines.append("  b = pop(&st);")
            lines.append("  a = pop(&st);")
            lines.append("  push(&st, map_has_key(a, b->str ? b->str : \"\"));")
        elif op == "struct_field_names":
            lines.append("  a = pop(&st);")
            lines.append("  push(&st, map_keys(a));")
        elif op == "error_new":
            lines.append("  a = pop(&st);")
            lines.append("  push(&st, verr(a->str ? a->str : \"\"));")
        elif op == "error_message":
            lines.append("  a = pop(&st);")
            lines.append("  push(&st, vstr(is_error(a) && a->str ? a->str : \"\"));")
        elif op == "error_is_error":
            lines.append("  a = pop(&st);")
            lines.append("  push(&st, vbool(is_error(a)));")
        elif op == "error_unwrap":
            lines.append("  a = pop(&st);")
            lines.append("  if (is_error(a)) zepa_fail(\"unwrap failed\");")
            lines.append("  push(&st, a);")
        elif op == "option_some":
            lines.append("  a = pop(&st);")
            lines.append("  push(&st, vsome(a));")
        elif op == "option_none":
            lines.append("  push(&st, vnone());")
        elif op == "option_is_some":
            lines.append("  a = pop(&st);")
            lines.append("  push(&st, vbool(a->kind == VK_SOME));")
        elif op == "option_is_none":
            lines.append("  a = pop(&st);")
            lines.append("  push(&st, vbool(a->kind == VK_NONE));")
        elif op == "option_unwrap":
            lines.append("  a = pop(&st);")
            lines.append("  if (a->kind != VK_SOME) zepa_fail(\"unwrap failed: option is none\");")
            lines.append("  push(&st, a->items[0]);")
        elif op == "option_unwrap_or":
            lines.append("  b = pop(&st);")
            lines.append("  a = pop(&st);")
            lines.append("  if (a->kind == VK_SOME) push(&st, a->items[0]);")
            lines.append("  else push(&st, b);")
        elif op == "async_new":
            lines.append("  a = pop(&st);")
            lines.append("  if (g_task_count >= ZEPA_TASKS_MAX) { fprintf(stderr, \"task registry exhausted\\n\"); exit(1); }")
            lines.append("  g_task_results[g_task_count] = a;")
            lines.append("  push(&st, vtask(g_task_count));")
            lines.append("  g_task_count++;")
        elif op == "await":
            lines.append("  a = pop(&st);")
            lines.append("  push(&st, task_run(a->task_id));")
        elif op == "import_module":
            lines.append("  a = pop(&st);")
            lines.append("  push(&st, module_registry(a->str ? a->str : \"\"));")
        elif op == "import_symbol":
            lines.append("  c = pop(&st);")
            lines.append("  b = pop(&st);")
            lines.append("  push(&st, map_get(b, c->str ? c->str : \"\"));")
        elif op == "export_value":
            lines.append("  c = pop(&st);")
            lines.append("  b = pop(&st);")
            lines.append("  export_value(b->str ? b->str : \"\", c);")
        elif op in ("function_def", "class_def"):
            lines.append(f"  target = {instr.get('end', idx + 1)};")
            lines.append(f"  goto label_{instr.get('end', idx + 1)};")
        elif op == "field_load":
            lines.append(_load(instr["receiver"]))
            lines.append("  a = pop(&st);")
            lines.append(
                f"  push(&st, field_get_value(a, {json.dumps(instr['field'])}));")
        elif op == "field_load_value":
            lines.append("  a = pop(&st);")
            lines.append(
                f"  push(&st, field_get_value(a, {json.dumps(instr['field'])}));")
        elif op == "field_load_path":
            path = instr["path"]
            lines.append(_load(path[0]))
            for field in path[1:]:
                lines.append("  a = pop(&st);")
                lines.append(
                    f"  push(&st, field_get_value(a, {json.dumps(field)}));")
        elif op == "field_store":
            lines.append("  c = pop(&st);")
            lines.append(_load(instr["receiver"]))
            lines.append("  a = pop(&st);")
            lines.append(
                f"  field_set_value(a, {json.dumps(instr['field'])}, c);")
        elif op == "field_store_path":
            path = instr["path"]
            lines.append("  c = pop(&st);")
            lines.append(_load(path[0]))
            lines.append("  a = pop(&st);")
            for field in path[1:-1]:
                lines.append(
                    f"  a = field_child_or_dynamic(a, {json.dumps(field)});")
            lines.append(
                f"  field_set_value(a, {json.dumps(path[-1])}, c);")
        elif op in ("method_call", "super_call"):
            # Runtime dispatch on the receiver's class name; the
            # branch table is resolved at emit time over every known
            # class (MRO incl. inheritance; super starts after the
            # enclosing method's owner, mirroring vm super_call).
            method = instr["method"]
            argc = int(instr.get("argc", 0))
            site = site_ids[idx]
            receiver = instr.get("receiver", "self")
            after_owner = None
            if op == "super_call":
                for info in all_defs:
                    if info["owner"] and info["entry"] <= idx:
                        # enclosing def = greatest entry <= idx whose
                        # range contains idx (defs do not nest here)
                        if after_owner is None or info["entry"] >= after_owner[0]:
                            after_owner = (info["entry"], info["owner"])
                after_owner = after_owner[1] if after_owner else None
            lines.append(_load(receiver))
            lines.append("  a = pop(&st);")
            lines.append(
                '  if (a == NULL || a->kind != VK_OBJECT) '
                f'zepa_fail("unknown_call:{method}");')
            branches = []
            for class_name in classes:
                info = _resolve_method(class_name, method, after_owner)
                if info is not None:
                    branches.append((class_name, info))
            for class_name, info in branches:
                lines.append(
                    f"  if (strcmp(a->str ? a->str : \"\", "
                    f"{json.dumps(class_name)}) == 0) {{")
                if argc + 1 < info["min_argc"] or argc + 1 > len(info["params"]):
                    lines.append(
                        f'    zepa_fail("arity_error:{method}");')
                else:
                    # Default parameters: pad omitted trailing
                    # params with the missing-argument sentinel the
                    # lowering prologue replaces with the default.
                    for _pad in range(len(info["params"]) - 1 - argc):
                        lines.append(
                            '    push(&st, vstr("__zepa_missing_arg__"));')
                    lines.append(
                        f"    push_below(&st, a, {len(info['params']) - 1});")
                    lines.append(
                        f"    call_push(&st, {site}, {len(info['params'])});")
                    lines.append(f"    goto label_{info['entry']};")
                lines.append("  }")
            lines.append(f'  zepa_fail("unknown_call:{method}");')
        elif op == "call":
            name = instr["name"]
            argc = int(instr.get("argc", 0))
            site = site_ids[idx]
            fn_info = functions.get(name)
            builtin = _BUILTIN_SPECS.get(name)
            if fn_info is None and builtin is None and name in classes:
                # Constructor call (VM: class resolved after plain
                # functions; __init__ arity is argc + 1 with self).
                init = _resolve_method(name, "__init__")
                if init is None:
                    if argc == 0:
                        lines.append(
                            f"  push(&st, vobject({json.dumps(name)}));")
                    else:
                        lines.append(
                            f'  zepa_fail("arity_error:{name}");')
                elif argc + 1 < init["min_argc"] or argc + 1 > len(init["params"]):
                    lines.append('  zepa_fail("arity_error:__init__");')
                else:
                    for _pad in range(len(init["params"]) - 1 - argc):
                        lines.append(
                            '  push(&st, vstr("__zepa_missing_arg__"));')
                    lines.append(
                        f"  push_below(&st, vobject({json.dumps(name)}), {len(init['params']) - 1});")
                    lines.append(f"  call_push(&st, {site}, {len(init['params'])});")
                    lines.append(f"  target = {init['entry']};")
                    lines.append(f"  goto label_{init['entry']};")
            elif fn_info is None and builtin is None:
                lines.append(f"  fprintf(stderr, \"unknown function: {name}\\n\");")
                lines.append("  exit(1);")
            elif builtin is not None:
                arity, body = builtin
                if name == "assert" and argc == 1:
                    lines.append("  push(&st, assert_builtin(pop(&st), NULL));")
                elif name == "assert" and argc != 2:
                    lines.append(
                        f'  zepa_fail("assert expects one or two arguments, got {argc}");')
                elif name == "process_run" and argc == 3:
                    lines.append("  {")
                    lines.append("    value *bi_args[3];")
                    lines.append("    for (ia = 2; ia >= 0; --ia) bi_args[ia] = pop(&st);")
                    lines.append("    push(&st, process_run_builtin(bi_args[0], bi_args[1], bi_args[2]));")
                    lines.append("  }")
                elif name == "range" and argc == 1:
                    lines.append("  {")
                    lines.append("    value *bi_args[1];")
                    lines.append("    bi_args[0] = pop(&st);")
                    lines.append("    push(&st, range_value(vnum(\"0\"), bi_args[0]));")
                    lines.append("  }")
                elif argc != arity:
                    lines.append(f"  fprintf(stderr, \"arity mismatch calling builtin {name}\\n\");")
                    lines.append("  exit(1);")
                else:
                    lines.append("  {")
                    lines.append(f"    value *bi_args[{max(arity, 1)}];")
                    lines.append(f"    for (ia = {arity} - 1; ia >= 0; --ia) bi_args[ia] = pop(&st);")
                    lines.append(f"    push(&st, {body});")
                    lines.append("  }")
            else:
                if argc < fn_info["min_argc"] or argc > len(fn_info["params"]):
                    lines.append(f"  fprintf(stderr, \"arity mismatch calling {name}\\n\");")
                    lines.append("  exit(1);")
                for _pad in range(len(fn_info["params"]) - argc):
                    lines.append(
                        '  push(&st, vstr("__zepa_missing_arg__"));')
                lines.append(f"  call_push(&st, {site}, {len(fn_info['params'])});")
                lines.append(f"  target = {fn_info['entry']};")
                lines.append(f"  goto label_{fn_info['entry']};")
        elif op == "halt":
            lines.append(f"  goto label_{len(program)};")
        else:
            lines.append(f"  fprintf(stderr, \"unsupported opcode: {op}\\n\");")
            lines.append("  exit(1);")
    lines.append(f"label_{len(program)}: ;")
    lines.append("  free_all();")
    lines.append("  for (ia = 0; ia < st.output_count; ++ia) {")
    lines.append("    printf(\"%s\\n\", st.output[ia]);")
    lines.append("  }")
    lines.append("  return 0;")
    # Single shared return dispatch (seed-speed fix): previously every
    # return_value/return_none emitted a linear if-chain over ALL return
    # sites, so the general-purpose seed (717 returns x 1092 sites)
    # generated 782,964 dispatch lines / 32.6 MB of C in one main() and
    # cc -O2 took hours (CI 50114588153: Windows 5h35m). One switch here
    # is semantically identical: ia still holds the call_pop site id,
    # the return value is already on the stack, ia<0 still goes to the
    # end label, unknown sites still print "invalid return site" and
    # exit(1). Placed after `return 0;` so fall-through cannot reach it;
    # only the goto from a return instruction can.
    lines.append("return_dispatch: ;")
    lines.append("  switch (ia) {")
    for site in return_sites:
        lines.append(f"    case {site}: goto label_{site};")
    lines.append("    default: fprintf(stderr, \"invalid return site\\n\"); exit(1);")
    lines.append("  }")
    lines.append("}")

    with open(out_path, "w", newline="\n") as fh:
        fh.write("\n".join(lines) + "\n")
    return "\n".join(lines)


def compile_program_to_c(source, out_path):
    """Compile Zepa source all the way to an emitted C file."""
    program = compile_program(source)
    return emit_c(program, out_path)


def find_c_compiler():
    """Locate a system C compiler without ever consulting Rust/Cargo."""
    preferred = [
        _env("ZEPA_CC"),
        os.environ.get("CC"),
        shutil.which("gcc"),
        shutil.which("clang"),
        shutil.which("cc"),
    ]
    for candidate in preferred:
        if candidate and os.path.isfile(candidate) and os.access(candidate, os.X_OK):
            return candidate
    if _is_windows_host():
        cl_candidates = [
            _env("ZEPA_MSVC_CL"),
        ]
        for base in (
            r"C:\Program Files\Microsoft Visual Studio",
            r"C:\Program Files (x86)\Microsoft Visual Studio",
        ):
            if not os.path.isdir(base):
                continue
            for root, dirs, files in os.walk(base):
                if "cl.exe" in files and "Hostx64" in root:
                    cl_candidates.append(os.path.join(root, "cl.exe"))
        for candidate in cl_candidates:
            if candidate and os.path.isfile(candidate):
                return candidate
        for candidate in (
            r"C:\msys64\mingw64\bin\gcc.exe",
            r"C:\msys64\ucrt64\bin\gcc.exe",
            r"C:\TDM-GCC-64\bin\gcc.exe",
        ):
            if os.path.isfile(candidate):
                return candidate
    return None


def _find_vcvars(cl_path):
    """Locate the vcvars batch file that belongs to a discovered cl.exe."""
    current = os.path.dirname(os.path.abspath(cl_path))
    for _ in range(8):
        candidate = os.path.join(current, "VC", "Auxiliary", "Build", "vcvars64.bat")
        if os.path.isfile(candidate):
            return candidate
        current = os.path.dirname(current)
    for candidate in (
        r"C:\Program Files\Microsoft Visual Studio\2022\Community\VC\Auxiliary\Build\vcvars64.bat",
        r"C:\Program Files\Microsoft Visual Studio\2022\Professional\VC\Auxiliary\Build\vcvars64.bat",
        r"C:\Program Files\Microsoft Visual Studio\2022\Enterprise\VC\Auxiliary\Build\vcvars64.bat",
        r"C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\VC\Auxiliary\Build\vcvars64.bat",
    ):
        if os.path.isfile(candidate):
            return candidate
    return None


def _normalize_windows_pe(path):
    """Clear the wall-clock COFF timestamp and recompute the PE checksum."""
    with open(path, "rb") as handle:
        image = bytearray(handle.read())
    if len(image) < 0x40 or image[:2] != b"MZ":
        raise RuntimeError(f"MSVC output is not a PE executable: {path}")

    pe_offset = int.from_bytes(image[0x3C:0x40], "little")
    coff_offset = pe_offset + 4
    if (
        pe_offset + 24 > len(image)
        or image[pe_offset:pe_offset + 4] != b"PE\0\0"
    ):
        raise RuntimeError(f"MSVC output has an invalid PE header: {path}")

    optional_size = int.from_bytes(image[coff_offset + 16:coff_offset + 18], "little")
    optional_offset = coff_offset + 20
    if (
        optional_size < 68
        or optional_offset + optional_size > len(image)
        or int.from_bytes(image[optional_offset:optional_offset + 2], "little")
        not in (0x10B, 0x20B)
    ):
        raise RuntimeError(f"MSVC output has an invalid PE optional header: {path}")

    timestamp_offset = coff_offset + 4
    checksum_offset = optional_offset + 64
    image[timestamp_offset:timestamp_offset + 4] = b"\0" * 4
    image[checksum_offset:checksum_offset + 4] = b"\0" * 4
    checksum = 0
    for offset in range(0, len(image), 2):
        if checksum_offset <= offset < checksum_offset + 4:
            continue
        word = image[offset]
        if offset + 1 < len(image):
            word |= image[offset + 1] << 8
        checksum = (checksum & 0xFFFF) + word + (checksum >> 16)
    checksum = (checksum & 0xFFFF) + (checksum >> 16)
    checksum = (checksum + len(image)) & 0xFFFFFFFF
    image[checksum_offset:checksum_offset + 4] = checksum.to_bytes(4, "little")

    with open(path, "wb") as handle:
        handle.write(image)


def _patch_macho_uuids(image):
    """Rewrite every LC_UUID in a Mach-O image to a deterministic value.

    ld64 derives LC_UUID from a content hash that also covers the output
    path, so identical C linked into two directories yields different
    UUIDs (CI 50182221812, B4-FULL-014/016/017). Dropping the load
    command (-Wl,-no_uuid) is not an option: dyld refuses to load an
    arm64 executable without LC_UUID (CI 50190406103). Instead derive
    the UUID from the image itself: zero the UUID field, hash the slice,
    and store the first 16 digest bytes (version/variant bits set) as
    the UUID. Same content -> same UUID, regardless of output path.
    Supports thin 32/64-bit and fat Mach-O. Returns UUID count patched.
    """
    slices = []
    if len(image) >= 8 and image[:4] == b"\xca\xfe\xba\xbe":
        count = int.from_bytes(image[4:8], "big")
        for index in range(count):
            arch = 8 + index * 20
            if arch + 20 > len(image):
                raise RuntimeError("truncated fat Mach-O header")
            offset = int.from_bytes(image[arch + 8:arch + 12], "big")
            size = int.from_bytes(image[arch + 12:arch + 16], "big")
            slices.append((offset, size))
    else:
        slices.append((0, len(image)))

    patched = 0
    for base, size in slices:
        end = base + size
        if end > len(image) or size < 28:
            raise RuntimeError("truncated Mach-O slice")
        magic = image[base:base + 4]
        if magic == b"\xcf\xfa\xed\xfe":  # MH_MAGIC_64, little-endian
            header_size, endian = 32, "little"
        elif magic == b"\xce\xfa\xed\xfe":  # MH_MAGIC, little-endian
            header_size, endian = 28, "little"
        elif magic == b"\xfe\xed\xfa\xcf":  # MH_CIGAM_64
            header_size, endian = 32, "big"
        elif magic == b"\xfe\xed\xfa\xce":  # MH_CIGAM
            header_size, endian = 28, "big"
        else:
            raise RuntimeError("compiler output is not a Mach-O executable")
        ncmds = int.from_bytes(image[base + 16:base + 20], endian)
        cursor = base + header_size
        uuid_offsets = []
        for _ in range(ncmds):
            if cursor + 8 > end:
                raise RuntimeError("truncated Mach-O load commands")
            cmd = int.from_bytes(image[cursor:cursor + 4], endian)
            cmdsize = int.from_bytes(image[cursor + 4:cursor + 8], endian)
            if cmdsize < 8 or cursor + cmdsize > end:
                raise RuntimeError("invalid Mach-O load command size")
            if cmd == 0x1B:  # LC_UUID
                if cmdsize < 24:
                    raise RuntimeError("invalid LC_UUID load command size")
                uuid_offsets.append(cursor + 8)
            cursor += cmdsize
        for uuid_offset in uuid_offsets:
            image[uuid_offset:uuid_offset + 16] = b"\0" * 16
        if uuid_offsets:
            digest = bytearray(hashlib.sha256(image[base:end]).digest()[:16])
            digest[6] = (digest[6] & 0x0F) | 0x50  # version 5
            digest[8] = (digest[8] & 0x3F) | 0x80  # RFC 4122 variant
            for uuid_offset in uuid_offsets:
                image[uuid_offset:uuid_offset + 16] = digest
            patched += len(uuid_offsets)
    return patched


def _normalize_macos_macho(path):
    """Make a Darwin executable byte-deterministic across build paths.

    Remove the linker's ad-hoc signature first (its page hashes cover
    the path-dependent LC_UUID), patch LC_UUID to a content-derived
    value, then ad-hoc re-sign with a fixed identifier and no timestamp
    so the new signature hashes are deterministic too. arm64 requires a
    signature, so signing is not optional.
    """
    codesign = shutil.which("codesign")
    if codesign is None:
        raise RuntimeError("codesign not found; cannot normalize Mach-O output")
    result = subprocess.run(
        [codesign, "--remove-signature", path],
        capture_output=True, text=True)
    if result.returncode != 0:
        raise RuntimeError(
            f"codesign --remove-signature failed: {result.stderr}")
    with open(path, "rb") as handle:
        image = bytearray(handle.read())
    if _patch_macho_uuids(image) == 0:
        raise RuntimeError(f"Mach-O output has no LC_UUID: {path}")
    with open(path, "wb") as handle:
        handle.write(image)
    result = subprocess.run(
        [codesign, "--force", "--sign", "-",
         "--identifier", "zepa.bootstrap.seed",
         "--timestamp=none", path],
        capture_output=True, text=True)
    if result.returncode != 0:
        raise RuntimeError(f"codesign re-sign failed: {result.stderr}")


def _c_needs_sqlite(c_path):
    """True when emitted C uses db_* and must link system libsqlite3."""
    try:
        with open(c_path, "r", encoding="utf-8", errors="ignore") as fh:
            # Only the bare emitted comment line counts. The seed C
            # program embeds the db header source as string data, so
            # the marker text appears there too (possibly on a line
            # with no quote, when the string table wraps) and must
            # not gain a sqlite link dep -- on Windows that turned
            # into gcc failing on -l:libsqlite3.so.0 for the seed.
            # The real header emits exactly this comment line.
            return any(
                line.strip() == (
                    "marker: ZEPA_DB_SQLITE_LINK). Semantics mirror "
                    "native stdlib_db.rs:"
                )
                for line in fh
            )
    except OSError:
        return False


def _c_needs_ws2(c_path):
    """True when emitted C uses http_* and must link ws2_32 on Windows."""
    try:
        with open(c_path, "r", encoding="utf-8", errors="ignore") as fh:
            return any(
                line.strip() == "links ws2_32 (marker: ZEPA_HTTP_WS2_LINK). */"
                for line in fh
            )
    except OSError:
        return False


def compile_c(c_path, out_path, compiler=None, extra_args=None):
    """Compile the emitted C file into a native executable."""
    cc = compiler or find_c_compiler()
    # Seed-speed fix: emitted C is one giant main() (general-purpose seed:
    # ~45k lines even after the shared return dispatch). Optimizer passes
    # are superlinear on that CFG: measured gcc -O0 13s, -O1 2m06s,
    # -O2 >4m locally and hours in CI on the old 828k-line output
    # (run 50114588153). Default to -O0 (MSVC /Od); ZEPA_C_OPT=1|2
    # re-enables optimization for small programs. Semantics unchanged;
    # the seed binary runs somewhat slower.
    _opt = _env("ZEPA_C_OPT") or "0"
    if _opt not in ("0", "1", "2"):
        _opt = "0"
    _msvc_opt = "/Od" if _opt == "0" else f"/O{_opt}"
    if cc is None:
        raise RuntimeError("no system C compiler found (tried gcc/clang/cc/cl.exe)")
    if os.path.basename(cc).lower() in {"cl", "cl.exe"}:
        vcvars = _find_vcvars(cc)
        fd, bat_path = tempfile.mkstemp(suffix=".bat", prefix="zepa_c_backend_build_")
        os.close(fd)
        object_path = os.fspath(out_path) + ".zepa-backend.obj"
        object_created = False
        try:
            fd = os.open(
                object_path,
                os.O_CREAT | os.O_EXCL | os.O_WRONLY,
                0o600,
            )
            os.close(fd)
            object_created = True
            bat_lines = ["@echo off"]
            if vcvars:
                bat_lines.append(f'call "{vcvars}" >nul')
            bat_lines.append(
                f'"{cc}" /Brepro /nologo {_msvc_opt} /Fo:"{object_path}" /Fe:"{out_path}" "{c_path}" /link /Brepro'
                + ((" " + (_env("ZEPA_SQLITE_LIB") or "winsqlite3.lib"))
                   if _c_needs_sqlite(c_path) else "")
                # http_* programs also carry a #pragma comment(lib,
                # "ws2_32.lib") in the emitted C; name it on the link
                # line too so the seed link does not depend on the
                # pragma alone (duplicate lib entries are harmless).
                + (" ws2_32.lib" if _c_needs_ws2(c_path) else ""))
            with open(bat_path, "w", newline="\r\n") as fh:
                fh.write("\n".join(bat_lines) + "\n")
            args = ["cmd", "/c", bat_path]
        except Exception:
            if object_created:
                try:
                    os.remove(object_path)
                except OSError:
                    pass
            try:
                os.remove(bat_path)
            except OSError:
                pass
            raise
    else:
        bat_path = None
        object_path = None
        args = [cc, f"-O{_opt}", "-o", out_path, c_path]
        if platform.system() == "Windows":
            # No libgcc DLL dependency on end-user machines (mirrors
            # seed_build_link in the seed subject).
            args.append("-static-libgcc")
        # db_* programs carry the ZEPA_DB_SQLITE_LINK marker and need the
        # system SQLite library; other programs stay dependency-free.
        if platform.system() == "Windows" and _c_needs_ws2(c_path):
            args.append("-lws2_32")
        if _c_needs_sqlite(c_path):
            # ZEPA_SQLITE_LIB may name an explicit library path; default
            # is the system -lsqlite3 (runtime-only installs without the
            # dev symlink are retried below via -l:libsqlite3.so.0).
            args.append(_env("ZEPA_SQLITE_LIB") or "-lsqlite3")
        # Darwin: keep LC_UUID (dyld refuses arm64 executables without
        # it -- CI 50190406103 after -Wl,-no_uuid); _normalize_macos_macho
        # below rewrites it deterministically after linking.
    if extra_args:
        args.extend(extra_args)
    clean_env = None
    if platform.system() == "Darwin":
        # Keep ld64/libtool from embedding file mtimes in archives or
        # debug maps (same reproducible-builds practice as ZERO_AR_DATE
        # in LLVM's deterministic builds guidance).
        clean_env = dict(os.environ, ZERO_AR_DATE="1")
    try:
        result = subprocess.run(args, capture_output=True, text=True, env=clean_env)
        if (result.returncode != 0 and "-lsqlite3" in args
                and "cannot find -lsqlite3" in result.stderr):
            # Windows has no libsqlite3 dev symlink and no .so, and
            # mingw ships no winsqlite3 import library either
            # (ld: cannot find -lwinsqlite3 in CI #1319): link the
            # system winsqlite3.dll directly, which GNU ld accepts.
            # Linux runtime-only installs use the versioned .so.
            if platform.system() == "Windows":
                dll = os.path.join(
                    os.environ.get("SystemRoot", r"C:\Windows"),
                    "System32", "winsqlite3.dll")
                fallback = dll if os.path.isfile(dll) else "-lwinsqlite3"
            else:
                fallback = "-l:libsqlite3.so.0"
            args = [fallback if a == "-lsqlite3" else a
                    for a in args]
            result = subprocess.run(args, capture_output=True, text=True,
                                    env=clean_env)
    finally:
        for temporary_path in (bat_path, object_path):
            if temporary_path:
                try:
                    os.remove(temporary_path)
                except FileNotFoundError:
                    pass
    if result.returncode != 0:
        raise RuntimeError(f"C compiler failed: {' '.join(args)}\n{result.stderr}")
    if platform.system() == "Windows":
        pe_path = out_path
        if not os.path.isfile(pe_path) and os.path.isfile(os.fspath(out_path) + ".exe"):
            pe_path = os.fspath(out_path) + ".exe"
        _normalize_windows_pe(pe_path)
    if platform.system() == "Darwin":
        _normalize_macos_macho(out_path)
    strip_path = shutil.which("strip")
    if strip_path and platform.system() == "Linux":
        for section in (".note.gnu.build-id", ".note.gnu.property", ".note.ABI-tag"):
            subprocess.run(
                [strip_path, "--remove-section=" + section, out_path],
                capture_output=True, text=True)
        subprocess.run(
            [strip_path, out_path], capture_output=True, text=True)
    return {
        "compiler": cc,
        "command": args,
        "returncode": result.returncode,
        "stdout": result.stdout,
        "stderr": result.stderr,
    }


def build_native_binary(source, out_path, work_dir=None, compiler=None):
    """Compile Zepa source to a native executable via the emitted C file."""
    work_dir = work_dir or os.path.dirname(os.path.abspath(out_path))
    os.makedirs(work_dir, exist_ok=True)
    c_path = os.path.join(work_dir, os.path.splitext(os.path.basename(out_path))[0] + ".c")
    emit_c(compile_program(_strip_bom(source)), c_path)
    compile_c(c_path, out_path, compiler=compiler)
    return out_path


def _strip_bom(source):
    """Remove a UTF-8 BOM so Windows-authored sources compile identically."""
    if source and source[0] == "\ufeff":
        return source[1:]
    return source


def build_native_binary_from_file(source_path, out_prefix, compiler=None):
    """Compile a Zepa source file to a native executable and report paths."""
    with open(source_path, "r", encoding="utf-8-sig") as fh:
        source = fh.read()
    exe_path = out_prefix + (".exe" if _is_windows_host() else "")
    build_native_binary(source, exe_path,
                        work_dir=os.path.dirname(os.path.abspath(out_prefix)) or ".",
                        compiler=compiler)
    return {"c_path": out_prefix + ".c", "exe_path": exe_path,
            "compiler": find_c_compiler()}


def main():
    if len(sys.argv) < 2:
        print("Usage: c_backend.py <source.zp> [output_prefix]")
        return 1
    source_path = sys.argv[1]
    prefix = sys.argv[2] if len(sys.argv) > 2 else os.path.splitext(source_path)[0]
    result = build_native_binary_from_file(source_path, prefix)
    print("C backend emitted: %s" % result["c_path"])
    print("C backend executable: %s" % result["exe_path"])
    print("C backend compiler: %s" % result["compiler"])
    return 0


if __name__ == "__main__":
    sys.exit(main())
