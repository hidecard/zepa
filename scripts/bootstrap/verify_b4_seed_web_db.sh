#!/usr/bin/env bash
# Full self-host batch 6: seed dev/web/db in
# bootstrap/b4/seed_web.zp + seed_db.zp, dispatched from
# seed_entry.zp, on the batch6 http_* primitives (owned C + Python
# host, manifest parity 86) and the VM web_serve/web_static/
# web_validate_request/result surface in bootstrap/b3/vm.zp.
# Drives a seed binary (ZEPA_BIN, else $1) as a black box;
# expectations mirror the Rust reference CLI (cli.rs dev/web/db +
# database.rs + evaluator.rs web_serve) at the audited base, with
# declared seed divergences pinned where they exist (relative db
# paths only, bool/none/0 conflation in JSON). Not CI-wired yet
# (ci.yml is Browser-direct); wire next to the fixpoint + seed2
# repo gates when landed, Linux+Windows.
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
import http.client, json, os, pathlib, socket, subprocess, sys, tempfile, threading, time

BIN = os.environ["ZEPA_BIN"]
fails = []
count = [0]

with tempfile.TemporaryDirectory() as tmp:
    root = pathlib.Path(tmp)

    def run(args, cwd=root, env_extra=None, timeout=180):
        env = dict(os.environ)
        env.pop("ZEPA_BOOTSTRAP_BIN", None)
        env.pop("ZEPA_DATABASE_URL", None)
        env.pop("ZAP_DATABASE_URL", None)
        if env_extra:
            env.update(env_extra)
        p = subprocess.run([BIN] + args, cwd=cwd, env=env,
                           capture_output=True, text=True, timeout=timeout)
        return p.returncode, p.stdout, p.stderr

    def check(name, cond, detail=""):
        count[0] += 1
        if cond:
            print(f"ok {name}")
        else:
            print(f"FAIL {name} {detail}")
            fails.append(name)

    def expect(name, args, rc, needle=None, cwd=root, env_extra=None):
        got_rc, out, err = run(args, cwd, env_extra)
        ok = got_rc == rc and (needle is None or needle in out + err)
        check(name, ok, f"rc={got_rc} want {rc} out={out!r} err={err!r}")
        return out, err

    # Scaffold a Web project with the seed itself.
    expect("new web project", ["new", "app"], 0, "Created Zepa Web project: app")
    app = root / "app"

    # ---- web check / routes ---------------------------------------
    expect("web check dir", ["web", "check", "app"], 0,
           "valid Zepa Web project: app 0.1.0 (main: main.zp)")
    expect("web check cwd", ["web", "check"], 0,
           "valid Zepa Web project: app 0.1.0", cwd=app)
    expect("web check non-web", ["web", "check", "."], 1,
           "Zepa Web check error:")
    expect("web check arity", ["web", "check", "app", "extra"], 2,
           "unknown_command:web")
    expect("web unknown", ["web", "bogus"], 2, "unknown_command:web")
    out, _ = expect("web routes", ["web", "routes", "app"], 0, "routes: 7")
    check("web routes lines",
          " 1. GET / -> home" in out
          and " 4. GET /api/tasks -> frontend_tasks_api scope=tasks:read" in out
          and " 6. POST /users -> create_user scope=users:write" in out
          and " 7. GET /*path -> frontend_spa" in out, out)
    out, _ = expect("web routes json", ["web", "routes", "--json", "app"], 0)
    try:
        payload = json.loads(out)
        routes_ok = (payload["project"].startswith("valid Zepa Web project: app")
                     and len(payload["routes"]) == 7
                     and payload["routes"][3]["path"] == "/api/tasks"
                     and payload["routes"][5]["scope"] == "users:write")
    except Exception as exc:
        routes_ok = False
        out = f"{out!r} {exc}"
    check("web routes json shape", routes_ok, out)
    expect("web routes bad option", ["web", "routes", "--bogus"], 2,
           "Zepa Web routes usage error: unknown Web routes option: --bogus")
    expect("web routes two dirs", ["web", "routes", "app", "app"], 2,
           "Web routes accepts only one directory")
    expect("explain still works", ["explain", "route", "/users/42", "app"], 0,
           "path matches: 2")

    # ---- db check / plan / inspect (before migrate) ---------------
    expect("db check", ["db", "check", "app"], 0,
           "valid Zepa DB migration layout: SQLite adapter `data/zepa.sqlite3`; "
           "1 migration file(s); 1 pending plan step(s)")
    expect("db check arity", ["db", "check", "app", "extra"], 2,
           "unknown_command:db")
    out, _ = expect("db plan", ["db", "plan", "app"], 0,
                    "SQLite migration plan: 1 pending migration(s), 0 applied, "
                    "database=app/data/zepa.sqlite3")
    check("db plan sql",
          '- 0001_initial\n  CREATE TABLE "users" ("email" TEXT NOT NULL UNIQUE, '
          '"id" INTEGER PRIMARY KEY, "name" TEXT NOT NULL);' in out, out)
    check("db plan creates no file", not (app / "data").exists())
    out, _ = expect("db plan json", ["db", "plan", "app", "--json"], 0)
    try:
        plan = json.loads(out)
        plan_ok = (plan["driver"] == "sqlite"
                   and plan["url"] == "data/zepa.sqlite3"
                   and plan["database"] == "app/data/zepa.sqlite3"
                   and plan["applied"] == 0
                   and len(plan["pending"]) == 1
                   and plan["pending"][0]["id"] == "0001_initial"
                   and len(plan["pending"][0]["checksum"]) == 64)
        checksum = plan["pending"][0]["checksum"]
    except Exception as exc:
        plan_ok = False
        checksum = ""
        out = f"{out!r} {exc}"
    check("db plan json shape", plan_ok, out)
    expect("db inspect", ["db", "inspect", "app"], 0,
           "SQLite database inspection: driver=sqlite, url=data/zepa.sqlite3, "
           "database=app/data/zepa.sqlite3, applied=0, pending=1, "
           "ledger=__zepa_migrations")
    out, _ = expect("db inspect json", ["db", "inspect", "--json", "app"], 0)
    try:
        inspected = json.loads(out)
        inspect_ok = (inspected["mode"] == "inspect"
                      and inspected["read_only"] is True
                      and inspected["ledger"] == "__zepa_migrations")
    except Exception:
        inspect_ok = False
    check("db inspect json shape", inspect_ok, out)
    expect("db plan rejects dry-run", ["db", "plan", "app", "--dry-run"], 2,
           "`db plan` accepts only `--json`")
    expect("db inspect rejects check", ["db", "inspect", "app", "--check"], 2,
           "`db inspect` accepts only `--json`")
    expect("db unknown option", ["db", "plan", "app", "--bogus"], 2,
           "unknown database option: --bogus")
    expect("db dry-run+check", ["db", "migrate", "app", "--dry-run", "--check"], 2,
           "--dry-run and --check cannot be combined")
    expect("db migrate dry-run", ["db", "migrate", "app", "--dry-run"], 0,
           "1 pending migration(s)")
    check("db dry-run creates no file", not (app / "data").exists())
    rc, out, err = run(["db", "migrate", "app", "--check"])
    check("db migrate check pending fails", rc == 1
          and "pending migration(s)" in out
          and "Zepa DB migrate check failed: pending migrations exist" in err,
          f"rc={rc} out={out!r} err={err!r}")

    # ---- db migrate ------------------------------------------------
    expect("db migrate", ["db", "migrate", "app"], 0,
           "SQLite migrations applied: 1 applied migration(s) at "
           "app/data/zepa.sqlite3")
    check("db file created", (app / "data" / "zepa.sqlite3").is_file())
    expect("db plan up to date", ["db", "plan", "app"], 0,
           "SQLite migration plan is up to date: 1 applied migration(s) at "
           "app/data/zepa.sqlite3")
    expect("db migrate check ok", ["db", "migrate", "app", "--check"], 0,
           "SQLite migration check passed: 1 applied migration(s)")
    expect("db migrate again idempotent", ["db", "migrate", "app"], 0,
           "SQLite migrations applied: 1 applied migration(s)")
    out, _ = expect("db migrate json", ["db", "migrate", "app", "--json"], 0)
    try:
        migrated = json.loads(out)
        migrate_ok = migrated["applied"] == 1 and migrated["pending"] == []
    except Exception:
        migrate_ok = False
    check("db migrate json shape", migrate_ok, out)

    # Second migration with dependency + add_column.
    (app / "migrations" / "0002_age.zp").write_text(
        'export fn migration():\n'
        '    return {"id": "0002_age", "depends_on": ["0001_initial"], '
        '"operations": [{"kind": "add_column", "table": "users", '
        '"column": "age", "definition": "integer"}]}\n')
    out, _ = expect("db plan second", ["db", "plan", "app"], 0,
                    "- 0002_age depends_on=0001_initial")
    check("db plan add_column sql",
          'ALTER TABLE "users" ADD COLUMN "age" INTEGER;' in out, out)
    expect("db migrate second", ["db", "migrate", "app"], 0,
           "SQLite migrations applied: 2 applied migration(s)")

    # Drift: editing an applied migration is rejected.
    migration_path = app / "migrations" / "0001_initial.zp"
    original = migration_path.read_text()
    migration_path.write_text(original.replace('"name": "text not null"',
                                               '"name": "text"'))
    expect("db drift rejected", ["db", "plan", "app"], 1,
           "migration `0001_initial` changed after it was applied")
    migration_path.write_text(original)

    # Unsafe identifier / non-literal migration rejected at check.
    bad = app / "migrations" / "0003_bad.zp"
    bad.write_text(
        'export fn migration():\n'
        '    return {"id": "0003_bad", "depends_on": ["0002_age"], '
        '"operations": [{"kind": "create_table", "table": "users;drop", '
        '"columns": {"id": "integer primary key"}}]}\n')
    expect("db unsafe identifier", ["db", "check", "app"], 1,
           "create_table table is not a safe SQL identifier")
    bad.write_text(
        'export fn migration():\n'
        '    return build_migration()\n')
    expect("db non-literal rejected", ["db", "check", "app"], 1,
           "migration() must return only literal maps and lists")
    bad.unlink()

    # Env override (relative path) wins over manifest url.
    expect("db env url plan", ["db", "plan", "app"], 0,
           "database=app/data/env.sqlite3",
           env_extra={"ZEPA_DATABASE_URL": "data/env.sqlite3"})
    expect("db env url bad scheme", ["db", "plan", "app"], 1,
           "database URL must use `sqlite://`",
           env_extra={"ZEPA_DATABASE_URL": "postgres://example/db"})

    # ---- guest web builtins via run --------------------------------
    guest = root / "guest.zp"
    guest.write_text(
        'let valid = web_validate_request("{\\"name\\":\\"Ada\\",\\"email\\":\\"ada@example.com\\"}", '
        '{"name": {"type": "text", "max_len": 120}, "email": {"type": "text", "max_len": 254}})\n'
        'say is_ok(valid)\n'
        'say unwrap(valid)["name"]\n'
        'let invalid = web_validate_request("{\\"name\\":7}", {"name": "text"})\n'
        'say is_err(invalid)\n'
        'say unwrap_err_code(invalid)\n'
        'fn unwrap_err_code(result):\n'
        '    return "skip"\n')
    # unwrap_err_code is not a builtin; keep the guest to real surface.
    guest.write_text(
        'let valid = web_validate_request("{\\"name\\":\\"Ada\\",\\"email\\":\\"ada@example.com\\"}", '
        '{"name": {"type": "text", "max_len": 120}, "email": {"type": "text", "max_len": 254}})\n'
        'say is_ok(valid)\n'
        'say unwrap(valid)["name"]\n'
        'let invalid = web_validate_request("{\\"name\\":7}", {"name": "text"})\n'
        'say is_err(invalid)\n'
        'let missing = web_validate_request("{}", {"name": "text"})\n'
        'say is_err(missing)\n'
        'say is_ok(ok(7))\n'
        'say unwrap(ok(7))\n'
        'say is_err(err("nope"))\n')
    rc, out, err = run(["run", "guest.zp"])
    check("guest web_validate_request + result",
          rc == 0 and out.splitlines() == ["true", "Ada", "true", "true",
                                           "true", "7", "true"],
          f"rc={rc} out={out!r} err={err!r}")

    # ---- dev server over real HTTP ---------------------------------
    # Pick a free port, serve exactly N requests via a custom server
    # entrypoint copy so the process exits on its own.
    sock = socket.socket()
    sock.bind(("127.0.0.1", 0))
    port = sock.getsockname()[1]
    sock.close()
    server = app / "server.zp"
    server_original = server.read_text()
    requests = 8
    server.write_text(server_original.replace(
        "web_serve(routes(), port, 0)",
        f"web_serve(routes(), port, {requests})"))
    env = dict(os.environ)
    env.pop("ZEPA_BOOTSTRAP_BIN", None)
    env["ZEPA_WEB_PORT"] = str(port)
    proc = subprocess.Popen([BIN, "dev", "app"], cwd=root, env=env,
                            stdout=subprocess.PIPE, stderr=subprocess.PIPE,
                            text=True)
    try:
        deadline = time.time() + 60
        while True:
            try:
                probe = socket.create_connection(("127.0.0.1", port), timeout=2)
                probe.close()
                break
            except OSError:
                if time.time() > deadline or proc.poll() is not None:
                    raise RuntimeError("dev server did not start")
                time.sleep(0.2)
        # The probe connection counts as one served request (400).
        def http_req(method, path, body=None, headers=None):
            conn = http.client.HTTPConnection("127.0.0.1", port, timeout=10)
            conn.request(method, path, body=body, headers=headers or {})
            response = conn.getresponse()
            data = response.read().decode()
            result = (response.status, dict(response.getheaders()), data)
            conn.close()
            return result

        status, headers, body = http_req("GET", "/health")
        check("dev health", status == 200 and json.loads(body)["status"] == "ok"
              and headers.get("X-Request-Id", "").startswith("zepa-"),
              f"{status} {headers} {body!r}")
        status, headers, body = http_req("GET", "/api/tasks")
        check("dev tasks api", status == 200
              and json.loads(body)["tasks"][0]["title"] == "Try the Zepa API",
              f"{status} {body!r}")
        status, headers, body = http_req("GET", "/users/42")
        check("dev param route", status == 200
              and json.loads(body)["id"] == "42", f"{status} {body!r}")
        status, headers, body = http_req(
            "POST", "/users",
            body=json.dumps({"name": "Ada", "email": "ada@example.com"}),
            headers={"Content-Type": "application/json",
                     "X-Request-Id": "test-create-1"})
        check("dev create user", status == 201
              and json.loads(body)["created"] == 1  # bool/none/0 conflation, pinned
              and headers.get("X-Request-Id") == "test-create-1",
              f"{status} {headers} {body!r}")
        status, headers, body = http_req(
            "POST", "/users", body=json.dumps({"name": 7, "email": "bad"}),
            headers={"Content-Type": "application/json"})
        check("dev invalid user 400", status == 400
              and json.loads(body)["error"] == "invalid_type",
              f"{status} {body!r}")
        status, headers, body = http_req("GET", "/")
        check("dev static index", status == 200 and "Zepa Web" in body
              and headers.get("Content-Type", "").startswith("text/html"),
              f"{status} {headers} {body[:80]!r}")
        status, headers, body = http_req("DELETE", "/health")
        check("dev method not allowed", status == 405
              and json.loads(body)["error"] == "method_not_allowed",
              f"{status} {body!r}")
        out, err = proc.communicate(timeout=60)
        check("dev exits after max_requests", proc.returncode == 0
              and '"served":8' in out.replace(" ", ""),
              f"rc={proc.returncode} out={out!r} err={err!r}")
    finally:
        if proc.poll() is None:
            proc.kill()
            proc.communicate()
        server.write_text(server_original)

    expect("dev non-web", ["dev", "."], 1, "Zepa dev error:")
    expect("dev arity", ["dev", "app", "extra"], 2, "unknown_command:dev")
    expect("doctor scope", ["doctor"], 0, "web+db")
    expect("unknown command still unknown", ["bogus-command"], 2,
           "unknown_command:bogus-command")

print(f"{count[0] - len(fails)}/{count[0]} PASS")
if fails:
    print("FAILURES:", ", ".join(fails))
    sys.exit(1)
PYEOF
