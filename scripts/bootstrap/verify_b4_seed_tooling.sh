#!/usr/bin/env bash
# Full self-host batch 5: seed tooling (inspect/async-check/
# bootstrap/driver/conformance/explain route/lsp) in
# bootstrap/b4/seed_tooling.zp, dispatched from seed_entry.zp, on
# the batch5 primitives (codepoints + stdio in the owned C
# backend, the Python host backend and the seed VM).
# Drives a seed binary (ZEPA_BIN, else $1) as a black box;
# expectations mirror the Rust reference CLI (cli.rs/bootstrap.rs/
# lsp.rs/project.rs run_conformance) at the audited base, with the
# declared divergences pinned where they exist (bootstrap typed-ir
# candidate schema 4, LSP capability trim/symbols). Bootstrap
# ast/typed-ir/diagnostics and driver check/build/run/test run the
# native b1 parser / b2 typecheck / compiler_driver cores inside
# the seed (no seed_frontend scope label); LSP diagnostics carry
# parser + typecheck items. Not CI-wired yet (ci.yml is
# Browser-direct); wire next to the fixpoint + seed2 repo gates
# when landed, Linux+Windows.
set -euo pipefail
ROOT_DIR=$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)
ZEPA_BIN="${ZEPA_BIN:-${1:-}}"
if [ -z "$ZEPA_BIN" ] || [ ! -x "$ZEPA_BIN" ]; then
    echo "SKIP: no seed binary (set ZEPA_BIN to a seed1/seed2 binary)"
    exit 0
fi
case "$ZEPA_BIN" in /*) ;; *) ZEPA_BIN="$ROOT_DIR/$ZEPA_BIN" ;; esac
export ZEPA_BIN
python3 - <<'PYEOF'
import json, os, pathlib, shutil, subprocess, sys, tempfile

BIN = os.environ["ZEPA_BIN"]
fails = []
count = [0]

with tempfile.TemporaryDirectory() as tmp:
    root = pathlib.Path(tmp)

    def run(args, cwd=root, stdin=None, env_extra=None):
        env = dict(os.environ)
        env.pop("ZEPA_BOOTSTRAP_BIN", None)
        if env_extra:
            env.update(env_extra)
        p = subprocess.run([BIN] + args, cwd=cwd, env=env, input=stdin,
                           capture_output=True, text=True, timeout=180)
        return p.returncode, p.stdout, p.stderr

    def check(name, cond, detail=""):
        count[0] += 1
        if cond:
            print(f"ok {name}")
        else:
            print(f"FAIL {name} {detail}")
            fails.append(name)

    def expect(name, args, rc, needle=None, cwd=root, stdin=None,
               env_extra=None):
        got_rc, out, err = run(args, cwd, stdin, env_extra)
        ok = got_rc == rc and (needle is None or needle in out + err)
        check(name, ok, f"rc={got_rc} want {rc} out={out!r} err={err!r}")
        return out, err

    # ---- inspect --bytecode -------------------------------------
    valid = root / "valid.json"
    valid.write_text(json.dumps({"kind": "zepa.bytecode",
                                 "schema_version": 1,
                                 "instructions": [
                                     {"op": "const", "value": 2},
                                     {"op": "const", "value": True},
                                     {"op": "const", "value": None},
                                     {"op": "halt"}]}))
    out, _ = expect("inspect valid", ["inspect", "--bytecode",
                                       str(valid)], 0,
                    "instruction_count=4")
    check("inspect bool/null rendering",
          '0001 {"op":"const","value":true}' in out
          and '0002 {"op":"const","value":null}' in out, out)
    legacy = root / "legacy.json"
    legacy.write_text('{"kind":"zap.bytecode","schema_version":1,'
                      '"instructions":[]}')
    expect("inspect legacy kind", ["inspect", "--bytecode",
                                   str(legacy)], 0, "kind=zepa.bytecode")
    bad_kind = root / "bad.json"
    bad_kind.write_text('{"kind":"nope","schema_version":1,'
                        '"instructions":[]}')
    expect("inspect bad kind", ["inspect", "--bytecode",
                                str(bad_kind)], 1,
           "bytecode artifact kind must be zepa.bytecode")
    bad_schema = root / "schema.json"
    bad_schema.write_text('{"kind":"zepa.bytecode",'
                          '"schema_version":99,"instructions":[]}')
    expect("inspect bad schema", ["inspect", "--bytecode",
                                  str(bad_schema)], 1,
           "unsupported bytecode schema 99; expected 1")
    expect("inspect missing file", ["inspect", "--bytecode",
                                    str(root / "nope.json")], 1,
           "Zepa inspect error:")
    expect("inspect usage", ["inspect"], 2, "inspect requires")

    # ---- async-check ---------------------------------------------
    out, _ = expect("async-check", ["async-check"], 0,
                    "async runtime foundation ready")
    expect("async-check extra arg", ["async-check", "x"], 2)

    # ---- bootstrap ------------------------------------------------
    out, _ = expect("bootstrap status", ["bootstrap", "status"], 0)
    status = json.loads(out)
    check("bootstrap status shape",
          status["bootstrap_stage"] == "B0"
          and status["self_hosted"] is False
          and status["schemas"]["token"] == 1, out)
    out, _ = expect("bootstrap vm-demo", ["bootstrap", "vm-demo"], 0)
    check("bootstrap vm-demo value",
          json.loads(out) == {"kind": "zepa.bytecode_result",
                              "schema_version": 1, "value": 6}, out)
    source = root / "sample.zp"
    source.write_text('let answer = 42\n\nfn greet(name):\n'
                      '    return "hi " + name\n\nsay greet("bo")\n')
    out, _ = expect("bootstrap tokens",
                    ["bootstrap", "tokens", str(source)], 0)
    tokens = json.loads(out)
    check("bootstrap tokens shape",
          tokens["kind"] == "zepa.token_stream"
          and tokens["schema_version"] == 1
          and tokens["tokens"][0]["value"] == "let"
          and tokens["tokens"][-1]["kind"] == "end", out[:200])
    bad_source = root / "bad.zp"
    bad_source.write_text("say @\n")
    expect("bootstrap tokens invalid char",
           ["bootstrap", "tokens", str(bad_source)], 1,
           "Zepa bootstrap token error:")
    out, _ = expect("bootstrap ast", ["bootstrap", "ast",
                                      str(source)], 0)
    ast = json.loads(out)
    names = [s.get("name") for s in ast["ast"]["statements"]]
    check("bootstrap ast native parser",
          ast["kind"] == "zepa.ast" and "scope" not in ast
          and ast["schema_version"] == 1
          and "answer" in names and "greet" in names
          and ast["ast"]["statements"][0]["value"]["value"] == 42
          and ast["ast"]["statements"][1]["kind"] == "function",
          out[:300])
    syntax_bad = root / "syntax_bad.zp"
    syntax_bad.write_text("fn broken(:\n")
    expect("bootstrap ast syntax error",
           ["bootstrap", "ast", str(syntax_bad)], 1,
           "Zepa bootstrap AST error:")
    out, _ = expect("bootstrap typed-ir",
                    ["bootstrap", "typed-ir", str(source)], 0)
    typed = json.loads(out)
    check("bootstrap typed-ir candidate",
          typed["kind"] == "zepa.typed_ir"
          and typed["schema_version"] == 4
          and typed["candidate_only"] is True
          and typed["coverage"]
          == "owned_ast_with_checker_inferred_types"
          and typed["diagnostics"] == [] and "scope" not in typed
          and any(n.get("name") == "answer"
                  and n["inferred_type"] == "number"
                  for n in typed["ir"]["nodes"]), out[:300])
    type_bad = root / "type_bad.zp"
    type_bad.write_text('let x: number = "text"\nsay x\n')
    out, _ = expect("bootstrap typed-ir type diagnostic",
                    ["bootstrap", "typed-ir", str(type_bad)], 0)
    typed_bad = json.loads(out)
    check("bootstrap typed-ir carries type diagnostic",
          typed_bad["diagnostics"]
          and typed_bad["diagnostics"][0]["code"] == "ZEPA-TYPE-001",
          out[:300])
    expect("bootstrap ast type error still parses",
           ["bootstrap", "ast", str(type_bad)], 0, '"zepa.ast"')
    out, _ = expect("bootstrap diagnostics valid",
                    ["bootstrap", "diagnostics", str(source)], 0)
    check("bootstrap diagnostics empty",
          json.loads(out)["diagnostics"] == [], out)
    broken = root / "broken.zp"
    broken.write_text("fn broken(:\n")
    out, _ = expect("bootstrap diagnostics invalid",
                    ["bootstrap", "diagnostics", str(broken)], 0)
    diag_items = json.loads(out)["diagnostics"]
    check("bootstrap diagnostics item",
          len(diag_items) == 1
          and diag_items[0]["code"] == "ZEPA-SYNTAX-001"
          and "expected" in diag_items[0]["message"], out)
    out, _ = expect("bootstrap diagnostics missing file",
                    ["bootstrap", "diagnostics",
                     str(root / "nope.zp")], 0)
    check("bootstrap diagnostics missing is diagnostic",
          len(json.loads(out)["diagnostics"]) == 1, out)
    expect("bootstrap usage", ["bootstrap", "bogus"], 2,
           "Zepa bootstrap usage error:")

    # ---- driver ----------------------------------------------------
    out, _ = expect("driver status", ["driver", "status"], 0)
    driver_status = json.loads(out)
    check("driver status shape",
          driver_status["contract_id"] == "ZEPA-COMPILER-DRIVER"
          and driver_status["self_hosted"] is False
          and driver_status["seed"] is None
          and driver_status["supported_commands"]
          == ["check", "build", "run", "test"], out)
    out, _ = expect("driver status seed env", ["driver", "status"], 0,
                    env_extra={"ZEPA_BOOTSTRAP_BIN": BIN})
    check("driver status seed path",
          json.loads(out)["seed"] == BIN.replace("\\", "/"), out)
    out, _ = expect("driver check ok", ["driver", "check",
                                        str(source)], 0)
    envelope = json.loads(out)
    check("driver check envelope",
          envelope["command"] == "check"
          and envelope["status"] == "ok"
          and envelope["native_independent"] is False
          and "scope" not in envelope
          and [a["kind"] for a in envelope["artifacts"]]
          == ["typed_ir"], out[:300])
    out, err = expect("driver check type error",
                      ["driver", "check", str(type_bad)], 1,
                      "ZEPA-DRIVER-004")
    check("driver check type diagnostic",
          json.loads(out)["status"] == "error"
          and "ZEPA-TYPE-001" in out, out[:300])
    expect("driver build type error",
           ["driver", "build", str(type_bad)], 1, "ZEPA-DRIVER-004")
    out, err = expect("driver check error",
                      ["driver", "check", str(broken)], 1,
                      "ZEPA-DRIVER-004")
    check("driver check error envelope",
          json.loads(out)["status"] == "error"
          and "ZEPA-DRIVER-004" in err, out[:200] + err)
    out, _ = expect("driver build", ["driver", "build",
                                     str(source)], 0)
    envelope = json.loads(out)
    check("driver build artifacts",
          envelope["status"] == "ok"
          and [a["kind"] for a in envelope["artifacts"]]
          == ["typed_ir", "bytecode"]
          and all(len(a["bytes"]) > 10
                  for a in envelope["artifacts"]), out[:200])
    hello = root / "hello.zp"
    hello.write_text('say "hello driver"\n')
    out, _ = expect("driver run", ["driver", "run", str(hello)], 0)
    check("driver run output",
          json.loads(out)["execution"]["output"] == ["hello driver"],
          out[:300])
    test_file = root / "sample_test.zp"
    test_file.write_text("assert(1 == 1)\n")
    out, _ = expect("driver test", ["driver", "test",
                                    str(test_file)], 0)
    check("driver test passed",
          json.loads(out)["passed"] == 1, out[:200])
    expect("driver missing file",
           ["driver", "check", str(root / "nope.zp")], 1,
           "ZEPA-DRIVER-003")
    expect("driver blocked form", ["driver", "bogus"], 2,
           "ZEPA-DRIVER-002")
    expect("driver no subcommand", ["driver"], 2, "ZEPA-DRIVER-002")

    # ---- conformance ------------------------------------------------
    conf = root / "conf"
    (conf / "conformance" / "p0-01" / "common").mkdir(parents=True)
    (conf / "conformance" / "p0-01" / "native-only").mkdir()
    (conf / "conformance" / "p0-01" / "rejected").mkdir()
    (conf / "conformance" / "p0-01" / "common" / "hello.zp").write_text(
        'say "hello"\n')
    (conf / "conformance" / "p0-01" / "native-only"
     / "arith.zp").write_text("say 40 + 2\n")
    (conf / "conformance" / "p0-01" / "rejected"
     / "bad.zp").write_text("fn broken(:\n")
    (conf / "conformance" / "p0-01" / "matrix.tsv").write_text(
        "# id\tpolicy\tfixture\n"
        "T-COMMON\tcommon\tcommon/hello.zp\n"
        "T-NATIVE\tnative-only\tnative-only/arith.zp\n"
        "T-REJECT\trejected\trejected/bad.zp\n")
    (conf / "bin").mkdir()
    shutil.copy(BIN, conf / "bin" / "zepa")
    (conf / "legacy").mkdir()
    (conf / "legacy" / "zap.py").write_text(
        "import sys\n"
        "if sys.argv[1] == 'run' and 'hello' in sys.argv[2]:\n"
        "    print('hello')\n"
        "else:\n"
        "    sys.exit(1)\n")
    out, _ = expect("conformance pass", ["conformance", str(conf)], 0,
                    "p0-01 conformance passed")
    check("conformance decisions",
          out.count("decision=PASS") == 3, out)
    expect("conformance missing manifest",
           ["conformance", str(root / "empty")], 1,
           "conformance manifest not found")
    bare = root / "bare"
    (bare / "conformance" / "p0-01").mkdir(parents=True)
    (bare / "conformance" / "p0-01" / "matrix.tsv").write_text("")
    expect("conformance missing native binary",
           ["conformance", str(bare)], 1, "native binary not found")

    # ---- explain route ----------------------------------------------
    web = root / "web"
    (web / "routes").mkdir(parents=True)
    (web / "models").mkdir()
    (web / "middleware").mkdir()
    (web / "migrations").mkdir()
    (web / "admin").mkdir()
    (web / "assets").mkdir()
    (web / "zepa.toml").write_text(
        '[package]\nname = "shop"\nversion = "0.1.0"\n'
        'main = "main.zp"\n\n[web]\nroutes = "routes/routes.zp"\n'
        'models = "models"\nmiddleware = "middleware/middleware.zp"\n'
        'migrations = "migrations"\nadmin = "admin/admin.zp"\n'
        'server = "server.zp"\nassets = "assets"\n'
        'serialization = "json-by-default"\n')
    (web / "main.zp").write_text('say "shop"\n')
    (web / "server.zp").write_text('say "serve"\n')
    (web / "middleware" / "middleware.zp").write_text('say "mw"\n')
    (web / "admin" / "admin.zp").write_text('say "admin"\n')
    (web / "routes" / "routes.zp").write_text(
        'export fn routes():\n'
        '    return [{"method": "GET", "path": "/", '
        '"handler": "home"}, '
        '{"method": "GET", "path": "/users/:id", '
        '"handler": "show_user"}, '
        '{"method": "GET", "path": "/assets/*path", '
        '"handler": "assets"}]\n')
    out, _ = expect("explain route param",
                    ["explain", "route", "/users/42", str(web)], 0,
                    "path matches: 1")
    check("explain route param value",
          'GET /users/:id -> show_user params={"id":"42"}' in out, out)
    out, _ = expect("explain route wildcard json",
                    ["explain", "route", "/assets/css/app.css",
                     str(web), "--json"], 0)
    explained = json.loads(out)
    check("explain route wildcard params",
          explained["matches"][0]["params"]
          == {"path": "css/app.css"}, out)
    expect("explain route no match",
           ["explain", "route", "/nope", str(web)], 0,
           "path matches: 0")
    expect("explain route bad path",
           ["explain", "route", "users/42", str(web)], 2,
           "safe absolute path")
    expect("explain route non-web project",
           ["explain", "route", "/", str(root)], 1,
           "Zepa Web route explanation error:")

    # ---- lsp ----------------------------------------------------------
    def frame(message):
        body = json.dumps(message)
        return f"Content-Length: {len(body.encode())}\r\n\r\n{body}"

    def parse_frames(data):
        # Bytes, not text: universal-newline translation would
        # rewrite the CRLF frame separators.
        messages = []
        rest = data
        while rest:
            header, _, rest = rest.partition(b"\r\n\r\n")
            length = int(header.split(b":")[1].strip())
            body = rest[:length]
            rest = rest[length:]
            messages.append(json.loads(body))
        return messages

    def run_lsp(stdin_text):
        p = subprocess.run([BIN, "lsp"], cwd=root,
                           input=stdin_text.encode(),
                           capture_output=True, timeout=180)
        return p.returncode, p.stdout, p.stderr.decode()

    uri = "file:///sample.zp"
    session = "".join([
        frame({"jsonrpc": "2.0", "id": 1, "method": "initialize",
               "params": {"capabilities": {"general": {
                   "positionEncodings": ["utf-8"]}}}}),
        frame({"jsonrpc": "2.0", "method": "initialized",
               "params": {}}),
        frame({"jsonrpc": "2.0", "method": "textDocument/didOpen",
               "params": {"textDocument": {
                   "uri": uri, "version": 1,
                   "text": "fn broken(:\n"}}}),
        frame({"jsonrpc": "2.0", "method": "textDocument/didChange",
               "params": {"textDocument": {"uri": uri, "version": 2},
                          "contentChanges": [
                              {"text": "fn greet(name):\n"
                                       "    return name\n"}]}}),
        frame({"jsonrpc": "2.0", "id": 2,
               "method": "textDocument/diagnostic",
               "params": {"textDocument": {"uri": uri}}}),
        frame({"jsonrpc": "2.0", "id": 3,
               "method": "textDocument/documentSymbol",
               "params": {"textDocument": {"uri": uri}}}),
        frame({"jsonrpc": "2.0", "id": 4, "method": "workspace/symbol",
               "params": {"query": "greet"}}),
        frame({"jsonrpc": "2.0", "id": 5,
               "method": "textDocument/hover",
               "params": {"textDocument": {"uri": uri},
                          "position": {"line": 0, "character": 3}}}),
        frame({"jsonrpc": "2.0", "id": 6, "method": "shutdown"}),
        frame({"jsonrpc": "2.0", "method": "exit"}),
    ])
    rc, out, err = run_lsp(session)
    check("lsp clean shutdown exit", rc == 0, f"rc={rc} err={err!r}")
    messages = parse_frames(out)
    by_id = {m.get("id"): m for m in messages if "id" in m}
    caps = by_id[1]["result"]["capabilities"]
    check("lsp capabilities trimmed",
          "hoverProvider" not in caps
          and caps["documentSymbolProvider"] is True
          and caps["textDocumentSync"]["openClose"] is True
          and by_id[1]["result"]["positionEncoding"] == "utf-8",
          json.dumps(caps))
    published = [m for m in messages
                 if m.get("method")
                 == "textDocument/publishDiagnostics"]
    check("lsp publish diagnostics real",
          len(published) == 2
          and len(published[0]["params"]["diagnostics"]) >= 1
          and published[1]["params"]["diagnostics"] == [],
          json.dumps(published)[:300])
    check("lsp pull diagnostics",
          by_id[2]["result"]["kind"] == "full"
          and by_id[2]["result"]["items"] == [], json.dumps(by_id[2]))
    check("lsp document symbols",
          by_id[3]["result"][0]["name"] == "greet"
          and by_id[3]["result"][0]["kind"] == 12,
          json.dumps(by_id[3])[:200])
    check("lsp workspace symbols",
          by_id[4]["result"][0]["name"] == "greet",
          json.dumps(by_id[4])[:200])
    check("lsp hover unimplemented",
          by_id[5]["error"]["code"] == -32601, json.dumps(by_id[5]))
    check("lsp shutdown result null",
          by_id[6]["result"] is None, json.dumps(by_id[6]))
    rc, out, err = run_lsp(frame(
        {"jsonrpc": "2.0", "method": "exit"}))
    check("lsp exit without shutdown rc1", rc == 1, f"rc={rc}")
    rc, out, err = run_lsp("Content-Length: nope\r\n\r\n{}")
    check("lsp malformed frame rc1", rc == 1, f"rc={rc}")
    rc, out, err = run_lsp("")
    check("lsp clean eof rc0", rc == 0, f"rc={rc}")
    expect("lsp extra arg", ["lsp", "x"], 2)

    type_session = "".join([
        frame({"jsonrpc": "2.0", "id": 1, "method": "initialize",
               "params": {"capabilities": {}}}),
        frame({"jsonrpc": "2.0", "method": "initialized",
               "params": {}}),
        frame({"jsonrpc": "2.0", "method": "textDocument/didOpen",
               "params": {"textDocument": {
                   "uri": "file:///type.zp", "version": 1,
                   "text": 'let x: number = "text"\nsay x\n'}}}),
        frame({"jsonrpc": "2.0", "id": 2, "method": "shutdown"}),
        frame({"jsonrpc": "2.0", "method": "exit"}),
    ])
    rc, out, err = run_lsp(type_session)
    type_messages = parse_frames(out)
    type_published = [m for m in type_messages
                      if m.get("method")
                      == "textDocument/publishDiagnostics"]
    check("lsp type diagnostics native",
          rc == 0 and len(type_published) == 1
          and any(d["code"] == "ZEPA-TYPE-001"
                  and d["data"]["kind"] == "TypeError"
                  for d in type_published[0]["params"]
                  ["diagnostics"]),
          json.dumps(type_published)[:300])

    # ---- primitives through the guest VM ------------------------------
    guest = root / "guest.zp"
    guest.write_text('say json(codepoints("aé"))\n'
                     'let line = stdin_read_line()\n'
                     'say "line=[" + line + "]"\n')
    rc, out, err = run(["run", str(guest)], stdin="hello\n")
    check("guest codepoints + stdin_read_line",
          rc == 0 and "[97,233]" in out and "line=[hello]" in out,
          f"rc={rc} out={out!r} err={err!r}")

    # ---- doctor / help / remaining gaps --------------------------------
    out, _ = expect("doctor tooling scope", ["doctor"], 0,
                    "self_hosted: false")
    check("doctor mentions tooling", "tooling" in out, out)
    out, _ = expect("help lists tooling", ["--help"], 0)
    check("help has lsp/inspect/conformance",
          "zepa lsp" in out and "zepa inspect" in out
          and "zepa conformance" in out, out[:200])
    # Batch6 landed dev/web/db: bare dev is a known command (fails
    # on the non-Web cwd), bare web/db are usage errors naming the
    # command, never unknown_command for a real subcommand.
    expect("dev known command", ["dev"], 1, "Zepa dev error:")
    expect("web bare usage", ["web"], 2, "unknown_command:web")
    expect("db bare usage", ["db"], 2, "unknown_command:db")

print(f"tooling gate: {count[0] - len(fails)}/{count[0]} passed")
if fails:
    print("FAILURES:", ", ".join(fails))
    sys.exit(1)
PYEOF