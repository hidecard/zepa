#!/usr/bin/env bash
# Full self-host batch 4: seed registry (add/remove/search/info/
# publish --dry-run/registry subcommands + registry: templates) in
# bootstrap/b4/seed_registry.zp, dispatched from seed_entry.zp.
# Drives a seed binary (ZEPA_BIN, else $1) as a black box against a
# local registry fixture (index.json + ustar .pkg artifacts);
# expectations mirror the Rust reference CLI (cli.rs/registry.rs/
# registry_index.rs/project.rs/new_project.rs) at the audited base.
# Local index/file sources and local package artifacts must work;
# HTTP(S) fetch/upload/serve must fail closed naming the missing
# network primitive (no HTTP/TLS/TCP primitive in the owned runtime).
# Not CI-wired yet (ci.yml is Browser-direct); wire next to the
# fixpoint + seed2 repo gates when landed, Linux+Windows.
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
import hashlib, io, json, os, pathlib, subprocess, sys, tarfile, tempfile

BIN = os.environ["ZEPA_BIN"]
fails = []
count = [0]

with tempfile.TemporaryDirectory() as tmp:
    root = pathlib.Path(tmp)
    home = root / "home"; home.mkdir()
    xdg = root / "xdg"; xdg.mkdir()
    config = root / "config" / "registry.json"

    def run(args, cwd, env_extra=None):
        env = dict(os.environ)
        for key in list(env):
            if key.startswith(("ZEPA_REGISTRY", "ZAP_REGISTRY", "ZEPA_CACHE",
                               "ZAP_CACHE", "ZEPA_TRUSTED", "ZAP_TRUSTED",
                               "ZEPA_OFFLINE", "ZAP_OFFLINE", "ZEPA_UNTRUSTED",
                               "ZAP_UNTRUSTED", "ZEPA_ALLOW", "ZAP_ALLOW")):
                del env[key]
        env["HOME"] = str(home)
        env["XDG_CACHE_HOME"] = str(xdg)
        env["ZEPA_REGISTRY_CONFIG"] = str(config)
        if env_extra:
            env.update(env_extra)
        p = subprocess.run([BIN] + args, cwd=cwd, env=env,
                           capture_output=True, text=True, timeout=180)
        return p.returncode, p.stdout, p.stderr

    def check(name, cond, detail=""):
        count[0] += 1
        if cond:
            print(f"ok {name}")
        else:
            print(f"FAIL {name} {detail}")
            fails.append(name)

    def expect(name, args, cwd, rc, needle=None, env_extra=None):
        got_rc, out, err = run(args, cwd, env_extra)
        ok = got_rc == rc and (needle is None or needle in out + err)
        check(name, ok, f"rc={got_rc} want {rc} out={out!r} err={err!r}")
        return out, err

    def make_pkg(name, version, files):
        buf = io.BytesIO()
        with tarfile.open(fileobj=buf, mode="w",
                          format=tarfile.USTAR_FORMAT) as tar:
            for rel, text in sorted(files.items()):
                data = text.encode()
                info = tarfile.TarInfo(f"{name}-{version}/{rel}")
                info.size = len(data); info.mode = 0o644; info.mtime = 0
                tar.addfile(info, io.BytesIO(data))
        return buf.getvalue()

    def lib_files(name, version, extra=None):
        files = {
            "zepa.toml": f'[package]\nname = "{name}"\nversion = "{version}"\n'
                         'main = "src/main.zp"\n',
            "src/main.zp": f'export fn {name.replace("-", "_")}_version():\n'
                           f'    return "{version}"\n',
            "LICENSE": "MIT\n",
        }
        if extra:
            files.update(extra)
        return files

    # ---- local registry fixture -------------------------------------
    registry = root / "registry"
    (registry / "packages").mkdir(parents=True)
    entries = []
    def add_entry(name, version, files=None, source=None, **meta):
        data = make_pkg(name, version, files or lib_files(name, version))
        rel = f"packages/{name}-{version}.pkg"
        (registry / rel).write_bytes(data)
        entry = {"name": name, "version": version,
                 "source": source if source is not None else rel,
                 "checksum": hashlib.sha256(data).hexdigest()}
        entry.update(meta)
        entries.append(entry)
        return entry

    add_entry("json-lib", "1.0.0", official=True, license="MIT",
              description="JSON parsing for Zepa", keywords=["json", "data"],
              repository="https://example.com/json-lib")
    add_entry("json-lib", "1.2.0", official=True, license="MIT",
              description="JSON parsing for Zepa", keywords=["json", "data"],
              repository="https://example.com/json-lib",
              dependencies={"text-util": "^0.3.0"})
    add_entry("json-lib", "2.0.0", official=True, yanked=True,
              description="JSON parsing for Zepa", keywords=["json"])
    add_entry("json-extra", "0.5.0", description="Extra JSON tools",
              keywords=["json"])
    add_entry("text-util", "0.3.0", description="Text helpers")
    add_entry("text-util", "0.3.1", description="Text helpers")
    add_entry("perm-lib", "0.1.0", description="Env reader",
              permissions=["env"])
    add_entry("old-lib", "0.1.0", yanked=True, description="Retired")
    # Template sources are cwd-relative in Rust (cache_package_source
    # gets package.source verbatim), unlike resolution which is
    # index-relative; use an absolute source for the template.
    add_entry("tmpl-lib", "1.0.0", permissions=["env"],
              source=str(registry / "packages/tmpl-lib-1.0.0.pkg"), files={
        "zepa.toml": '[package]\nname = "{{name}}"\nversion = "0.1.0"\n'
                     'main = "src/main.zp"\n',
        "src/main.zp": 'say "hello {{name}}"\n',
        "README.md": "# {{name}}\n",
    })
    remote = add_entry(
        "remote-lib", "1.0.0",
        source="https://zepalang-dev.github.io/zepa-packages/packages/"
               "remote-lib/1.0.0/remote-lib-1.0.0.pkg")
    index_path = registry / "index.json"
    index_path.write_text(json.dumps({"packages": entries}))
    index = str(index_path)
    total = len(entries)

    def project(name, deps=None):
        proj = root / name; proj.mkdir()
        (proj / "main.zp").write_text('say "hi"\n')
        text = (f'[package]\nname = "{name}"\nversion = "0.1.0"\n'
                'main = "main.zp"\n')
        if deps:
            text += "\n[dependencies]\n" + "".join(
                f'{k} = "{v}"\n' for k, v in deps.items())
        (proj / "zepa.toml").write_text(text)
        return proj

    # ---- search / info ----------------------------------------------
    out, _ = expect("search text", ["search", "json", "--registry", index],
                    root, 0, "json-lib 1.2.0 [official] - JSON parsing")
    check("search ranking official first",
          out.index("json-lib") < out.index("json-extra"), out)
    check("search yanked latest hidden", "2.0.0" not in out, out)
    expect("search no match", ["search", "zzzz", "--registry", index],
           root, 0, "no packages matched 'zzzz'")
    out, _ = expect("search json", ["search", "json", "--json",
                                    "--registry", index], root, 0)
    doc = json.loads(out)
    check("search json shape", doc["ok"] is True and doc["command"] == "search"
          and doc["results"][0]["name"] == "json-lib"
          and doc["results"][0]["version"] == "1.2.0"
          and doc["results"][0]["official"] is True
          and doc["index_signature"] == "absent", out)
    expect("search unknown option", ["search", "x", "--bogus"], root, 2,
           "unknown search option: --bogus")
    expect("search duplicate json", ["search", "x", "--json", "--json"],
           root, 2, "duplicate --json")
    expect("search missing query", ["search"], root, 2, "usage: zepa search")
    expect("search default https fail-closed", ["search", "json"], root, 1,
           "no HTTP/TLS primitive")
    expect("search insecure http refused",
           ["search", "json", "--registry", "http://example.com/index.json"],
           root, 1, "not trusted")
    expect("search untrusted https refused",
           ["search", "json", "--registry",
            "https://example.com/index.json"], root, 1, "not trusted")
    expect("search trusted insecure http refused",
           ["search", "json", "--registry", "http://example.com/index.json"],
           root, 1, "insecure HTTP",
           {"ZEPA_TRUSTED_REGISTRIES": "http://example.com"})
    expect("search insecure allowed still no network",
           ["search", "json", "--registry", "http://example.com/index.json"],
           root, 1, "no HTTP/TLS primitive",
           {"ZEPA_TRUSTED_REGISTRIES": "http://example.com",
            "ZEPA_ALLOW_INSECURE_HTTP": "1"})
    expect("search local untrusted mode refused",
           ["search", "json", "--registry", index], root, 1,
           "disabled in untrusted mode", {"ZEPA_UNTRUSTED": "1"})

    out, _ = expect("info text", ["info", "json-lib", "--registry", index],
                    root, 0, "install: zepa add json-lib ^1.2.0")
    versions_section = out[out.index("versions:"):]
    check("info versions newest first incl yanked",
          versions_section.index("2.0.0 (yanked)")
          < versions_section.index("1.2.0")
          < versions_section.index("1.0.0"), out)
    check("info dependencies listed", "text-util ^0.3.0" in out, out)
    out, _ = expect("info json", ["info", "json-lib", "--json",
                                  "--registry", index], root, 0)
    doc = json.loads(out)
    check("info json shape", doc["ok"] is True
          and doc["package"]["latest"] == "1.2.0"
          and len(doc["package"]["versions"]) == 3
          and doc["package"]["versions"][0]["yanked"] is True, out)
    expect("info all yanked", ["info", "old-lib", "--registry", index],
           root, 0, "install: unavailable (all versions yanked)")
    expect("info not found", ["info", "nope", "--registry", index], root, 1,
           "package not found in registry")

    # signature policy on the local index
    asc = pathlib.Path(index + ".asc")
    asc.write_text("not armor\n")
    expect("search malformed signature fails",
           ["search", "json", "--registry", index], root, 1,
           "signature")
    asc.write_text("-----BEGIN PGP SIGNATURE-----\n\n"
                   "iQIzBAABCAAdFiEE0123456789abcdef\n"
                   "=AbCd\n-----END PGP SIGNATURE-----\n")
    out, err = expect("search valid armor unverified warning",
                      ["search", "json", "--registry", index], root, 0,
                      "not verified")
    expect("search require-signature fails closed",
           ["search", "json", "--registry", index, "--require-signature"],
           root, 1, "no OpenPGP verifier")
    asc.unlink()
    expect("search require-signature absent fails",
           ["search", "json", "--registry", index, "--require-signature"],
           root, 1, "refusing unsigned index")

    # cached remote index fallback (fabricated cache, seed read-only)
    default_source = ("https://zepalang-dev.github.io/zepa-packages/"
                      "index.json")
    cache_dir = xdg / "zepa" / "registry-index"
    cache_dir.mkdir(parents=True)
    key = hashlib.sha256(default_source.encode()).hexdigest()
    index_bytes = index_path.read_bytes()
    (cache_dir / f"{key}.json").write_bytes(index_bytes)
    (cache_dir / f"{key}.meta.json").write_text(json.dumps({
        "source": default_source, "fetched_at": 1700000000,
        "index_sha256": hashlib.sha256(index_bytes).hexdigest(),
        "signature": "absent"}))
    out, err = expect("search https cached fallback",
                      ["search", "json"], root, 0, "json-lib 1.2.0")
    check("cached fallback warns", "using cached registry index" in out + err,
          out + err)
    expect("search offline cached", ["search", "json", "--offline"],
           root, 0, "json-lib 1.2.0")
    out, _ = expect("search offline cached json",
                    ["search", "json", "--offline", "--json"], root, 0)
    doc = json.loads(out[out.index("{"):])
    check("cached json stale declared",
          doc["index_cache"]["from_cache"] is True
          and doc["index_cache"]["stale"] is True, out)
    (cache_dir / f"{key}.meta.json").write_text("{corrupt")
    out, err = expect("search corrupt cache discarded",
                      ["search", "json"], root, 1, "no HTTP/TLS primitive")
    check("corrupt cache warning", "discarding cached registry index"
          in out + err, out + err)
    expect("search offline no cache", ["search", "json", "--offline"],
           root, 1, "no cached registry index")

    # ---- add ---------------------------------------------------------
    app = project("app")
    expect("add legacy", ["add", "json-lib", "^1.0.0", "app"], root, 0,
           'added dependency `json-lib` = "^1.0.0"')
    check("add legacy manifest",
          'json-lib = "^1.0.0"' in (app / "zepa.toml").read_text())
    expect("add legacy duplicate", ["add", "json-lib", "^1.0.0", "app"],
           root, 1, "dependency already exists")
    out, _ = expect("add legacy json", ["add", "text-util", "0.3.0", "app",
                                        "--json"], root, 0)
    doc = json.loads(out)
    check("add legacy json shape", doc["ok"] is True and doc["legacy"] is True
          and doc["installed"] is False, out)
    expect("add invalid name", ["add", "bad.name", "1.0.0", "app"], root, 1,
           "invalid dependency name")
    expect("add usage", ["add"], root, 2, "add requires a package name")
    expect("add unknown option", ["add", "x", "--bogus"], root, 2,
           "unknown add option")

    app2 = project("app2")
    out, _ = expect("add resolving transitive",
                    ["add", "json-lib", "app2", "--registry", index],
                    root, 0, "added json-lib@^1.2.0 (resolved 1.2.0")
    check("add installed message", "installed 2 locked dependencies" in out,
          out)
    lock_text = (app2 / "zepa.lock").read_text()
    check("add lockfile v2 resolved",
          "lockfile_version = 2" in lock_text
          and 'json-lib.version = "1.2.0"' in lock_text
          and 'text-util.version = "0.3.1"' in lock_text, lock_text)
    check("add cache populated",
          list((app2 / ".zepa/cache/json-lib/1.2.0").glob("*.pkg"))
          and list((app2 / ".zepa/cache/text-util/0.3.1").glob("*.pkg")))
    check("add extracted",
          (app2 / ".zepa/packages/json-lib-1.2.0/src/main.zp").exists()
          and (app2 / ".zepa/packages/text-util-0.3.1/src/main.zp").exists())
    expect("add duplicate resolving",
           ["add", "json-lib", "app2", "--registry", index], root, 1,
           "dependency already exists")

    app3 = project("app3")
    out, _ = expect("add no-install json",
                    ["add", "text-util@latest", "app3", "--no-install",
                     "--json", "--registry", index], root, 0)
    doc = json.loads(out)
    check("add no-install json shape", doc["ok"] is True
          and doc["installed"] is False and doc["version"] == "0.3.1"
          and doc["requirement"] == "^0.3.1", out)
    check("add no-install no lockfile", not (app3 / "zepa.lock").exists())

    app4 = project("app4")
    expect("add permissions need yes",
           ["add", "perm-lib", "app4", "--registry", index], root, 1,
           "declares permissions (env); re-run with --yes")
    check("add permissions refusal untouched",
          "perm-lib" not in (app4 / "zepa.toml").read_text())
    expect("add permissions yes",
           ["add", "perm-lib", "app4", "--yes", "--registry", index],
           root, 0, "permissions: env")
    expect("add unknown with suggestion",
           ["add", "json-lbi", "app4", "--registry", index], root, 1,
           "did you mean: json-lib")
    expect("add unsatisfiable",
           ["add", "json-lib@^9.0.0", "app4", "--registry", index], root, 1,
           "available versions of `json-lib`: 1.0.0, 1.2.0")
    expect("add all yanked", ["add", "old-lib", "app4", "--registry", index],
           root, 1, "all registry releases of `old-lib` are yanked")
    expect("add remote artifact fail-closed",
           ["add", "remote-lib", "app4", "--registry", index], root, 1,
           "no HTTP/TLS primitive")
    check("add failure restores manifest",
          "remote-lib" not in (app4 / "zepa.toml").read_text()
          and 'perm-lib = "^0.1.0"' in (app4 / "zepa.toml").read_text())

    # lock / update / install / lock-migrate with local index env
    app5 = project("app5", {"json-lib": "^1.0.0"})
    expect("lock local index", ["lock", "app5"], root, 0,
           "wrote zepa.lock with 1 dependencies",
           {"ZEPA_REGISTRY_INDEX": index})
    check("lock local index resolved",
          'text-util.version = "0.3.1"' in (app5 / "zepa.lock").read_text())
    expect("install offline locked cache", ["install", "app5"], root, 0,
           "installed 2 locked dependencies",
           {"ZEPA_OFFLINE": "1"})
    expect("update local index", ["update", "app5"], root, 0,
           "updated zepa.lock", {"ZEPA_REGISTRY_INDEX": index})
    app6 = project("app6", {"json-lib": "^1.0.0"})
    (app6 / "zepa.lock").write_text(
        "# This file is generated by Zepa. Do not edit manually.\n"
        "lockfile_version = 1\n\n[package]\n"
        'name = "app6"\nversion = "0.1.0"\n\n[dependencies]\n'
        'json-lib = "^1.0.0"\n')
    expect("lock-migrate local index", ["lock-migrate", "app6"], root, 0,
           "migrated zepa.lock from version 1 to version 2 with 2 resolved",
           {"ZEPA_REGISTRY_INDEX": index})
    check("lock-migrate v2", "lockfile_version = 2"
          in (app6 / "zepa.lock").read_text())
    app7 = project("app7", {"remote-lib": "^1.0.0"})
    expect("lock remote artifact fail-closed", ["lock", "app7"], root, 1,
           "no HTTP/TLS primitive", {"ZEPA_REGISTRY_INDEX": index})

    # ---- remove ------------------------------------------------------
    out, _ = expect("remove json", ["remove", "json-lib", "app2", "--json",
                                    "--registry", index], root, 0)
    doc = json.loads(out)
    check("remove json shape", doc["ok"] is True and doc["name"] == "json-lib"
          and doc["removed_extracted"] is True
          and doc["pruned_cache"] >= 1, out)
    check("remove manifest", "json-lib" not in (app2 / "zepa.toml").read_text())
    check("remove extracted gone",
          not (app2 / ".zepa/packages/json-lib-1.2.0").exists())
    check("remove cache pruned",
          not list((app2 / ".zepa/cache").rglob("*.pkg")))
    expect("remove not found", ["remove", "json-lib", "app2"], root, 1,
           "dependency not found in manifest")
    app8 = project("app8", {"json-lib": "^1.2.0", "perm-lib": "^0.1.0"})
    expect("lock before remove", ["lock", "app8"], root, 0, None,
           {"ZEPA_REGISTRY_INDEX": index})
    expect("install before remove", ["install", "app8"], root, 0, None,
           {"ZEPA_REGISTRY_INDEX": index})
    expect("remove keeps remaining relock",
           ["remove", "perm-lib", "app8", "--registry", index], root, 0,
           "removed dependency `perm-lib`")
    check("remove remaining locked",
          'json-lib.version = "1.2.0"' in (app8 / "zepa.lock").read_text()
          and "perm-lib" not in (app8 / "zepa.lock").read_text())
    expect("remove usage", ["remove"], root, 2, "remove usage")

    # ---- publish --dry-run ------------------------------------------
    pub = root / "pub-lib"; (pub / "src").mkdir(parents=True)
    (pub / "src/main.zp").write_text(
        "export fn answer():\n    return 42\n")
    (pub / "LICENSE").write_text("MIT\n")
    (pub / "README.md").write_text("# pub-lib\n")
    pub_manifest = (
        '[package]\nname = "pub-lib"\nversion = "0.1.0"\n'
        'description = "Publish fixture"\nlicense = "MIT"\n'
        'repository = "https://example.com/pub-lib"\n'
        'main = "src/main.zp"\nkeywords = ["fixture"]\n\n[permissions]\n')
    (pub / "zepa.toml").write_text(pub_manifest)
    out, _ = expect("publish dry-run json",
                    ["publish", "--dry-run", "pub-lib", "--json",
                     "--registry", index], root, 0)
    doc = json.loads(out)
    artifact = pub / "pub-lib-0.1.0.pkg"
    check("publish json shape", doc["ok"] is True and doc["dry_run"] is True
          and doc["index_checked"] is True
          and doc["metadata"]["name"] == "pub-lib"
          and doc["metadata"]["format"] == "ustar-tar-v1", out)
    check("publish artifact checksum",
          artifact.exists()
          and hashlib.sha256(artifact.read_bytes()).hexdigest()
          == doc["sha256"])
    check("publish metadata files",
          [f["path"] for f in doc["metadata"]["files"]]
          == ["LICENSE", "README.md", "src/main.zp", "zepa.toml"], out)
    with tarfile.open(artifact) as tar:
        names = tar.getnames()
    check("publish tar entries sorted prefixed",
          names == sorted(names)
          and all(n.startswith("pub-lib-0.1.0/") for n in names), str(names))
    out, _ = expect("publish dry-run text default index warns",
                    ["publish", "--dry-run", "pub-lib"], root, 0,
                    "packed pub-lib 0.1.0")
    check("publish unreachable index warning",
          "was not reachable" in out, out)
    expect("publish without dry-run", ["publish", "pub-lib"], root, 1,
           "direct publish upload is not available in Phase 1")
    (pub / "zepa.toml").write_text(pub_manifest.replace(
        'name = "pub-lib"', 'name = "json-lib"').replace(
        'version = "0.1.0"', 'version = "1.2.0"'))
    expect("publish already published",
           ["publish", "--dry-run", "pub-lib", "--registry", index], root, 1,
           "version already in registry index: json-lib 1.2.0")
    (pub / "zepa.toml").write_text(pub_manifest.replace(
        "\n[permissions]\n", "\n"))
    expect("publish missing permissions",
           ["publish", "--dry-run", "pub-lib", "--registry", index], root, 1,
           "missing [permissions] section")
    (pub / "zepa.toml").write_text(pub_manifest)
    (pub / "src/main.zp").write_text(
        'export fn leak():\n    return env("HOME")\n')
    expect("publish capability scan",
           ["publish", "--dry-run", "pub-lib", "--registry", index], root, 1,
           "needs permission `env`")
    (pub / "src/main.zp").write_text("export fn answer():\n    return 42\n")
    (pub / "zepa.toml").write_text(pub_manifest.replace(
        'license = "MIT"', 'license = "NotARealLicense"'))
    expect("publish invalid license",
           ["publish", "--dry-run", "pub-lib", "--registry", index], root, 1,
           "license")
    (pub / "zepa.toml").write_text(
        pub_manifest + '\n[dependencies]\nlocal-lib = { path = "../x" }\n')
    expect("publish path dependency refused",
           ["publish", "--dry-run", "pub-lib", "--registry", index], root, 1,
           "local path dependency")
    (pub / "zepa.toml").write_text(pub_manifest)

    # ---- registry subcommands ---------------------------------------
    expect("registry check", ["registry", "check", index], root, 0,
           f"valid registry index: {total} packages")
    bad_index = root / "bad-index.json"
    bad_index.write_text('{"packages": [{"name": "x"}]}')
    expect("registry check invalid", ["registry", "check", str(bad_index)],
           root, 1, "Zepa registry error")
    expect("registry check missing",
           ["registry", "check", str(root / "nope.json")], root, 1,
           "registry index read failed")
    expect("registry fetch local", ["registry", "fetch", index], root, 0,
           f"valid remote registry index: {total} packages")
    expect("registry fetch https fail-closed",
           ["registry", "fetch", default_source], root, 1,
           "no HTTP/TLS primitive")
    expect("registry fetch untrusted",
           ["registry", "fetch", "https://example.com/index.json"], root, 1,
           "not trusted")
    expect("registry unknown form", ["registry", "bogus"], root, 2,
           "Zepa registry usage")

    cache_root = root / "manual-cache"
    out, _ = expect("registry cache local artifact",
                    ["registry", "cache", index,
                     str(registry / "packages/text-util-0.3.1.pkg"),
                     "text-util", "0.3.1", str(cache_root)], root, 0,
                    "cached package:")
    expect("registry cache yanked refused",
           ["registry", "cache", index,
            str(registry / "packages/old-lib-0.1.0.pkg"),
            "old-lib", "0.1.0", str(cache_root)], root, 1, "yanked")
    expect("registry cache checksum mismatch",
           ["registry", "cache", index,
            str(registry / "packages/text-util-0.3.0.pkg"),
            "text-util", "0.3.1", str(cache_root)], root, 1,
           "checksum mismatch")
    expect("registry cache remote fail-closed",
           ["registry", "cache", index, remote["source"],
            "remote-lib", "1.0.0", str(cache_root)], root, 1,
           "no HTTP/TLS primitive")

    # cache list / verify / gc against app8 (json-lib + text-util locked)
    out, _ = expect("registry cache list", ["registry", "cache", "list",
                                            "app8"], root, 0,
                    "registry cache: 2 package(s)")
    out, _ = expect("registry cache list json",
                    ["registry", "cache", "list", "--json", "app8"], root, 0)
    doc = json.loads(out)
    check("cache list json shape", doc["ok"] is True
          and len(doc["entries"]) == 2 and doc["total_bytes"] > 0, out)
    expect("registry cache verify", ["registry", "cache", "verify", "app8"],
           root, 0, "registry cache verify: 2 ok, 0 failed")
    empty_proj = project("empty-proj")
    expect("registry cache list empty",
           ["registry", "cache", "list", "empty-proj"], root, 0,
           "registry cache is empty")
    stray = app8 / ".zepa/cache/stray-lib/9.9.9"
    stray.mkdir(parents=True)
    stray_file = stray / ("a" * 64 + ".pkg")
    stray_file.write_bytes(b"stray")
    tmp_file = app8 / ".zepa/cache/json-lib/1.2.0/deadbeef.pkg.tmp"
    tmp_file.write_bytes(b"tmp")
    out, _ = expect("registry gc dry-run json",
                    ["registry", "gc", "--dry-run", "--json", "app8"],
                    root, 0)
    doc = json.loads(out)
    check("gc dry-run candidates", doc["ok"] is True
          and doc["dry_run"] is True and len(doc["candidates"]) == 2
          and stray_file.exists() and tmp_file.exists(), out)
    expect("registry gc removes", ["registry", "gc", "app8"], root, 0,
           "registry cache gc: 2 candidate(s)")
    check("gc removed stray+tmp, kept referenced",
          not stray_file.exists() and not tmp_file.exists()
          and list((app8 / ".zepa/cache/json-lib/1.2.0").glob("*.pkg")))
    victim = next((app8 / ".zepa/cache/text-util/0.3.1").glob("*.pkg"))
    victim.write_bytes(b"corrupted")
    expect("registry cache verify corrupt",
           ["registry", "cache", "verify", "app8"], root, 1, "FAIL text-util")
    expect("registry gc duplicate flag",
           ["registry", "gc", "--json", "--json", "app8"], root, 2,
           "duplicate --json")

    # trust / credential
    out, _ = expect("trust list default", ["registry", "trust", "list"],
                    root, 0, "(default)")
    expect("trust add", ["registry", "trust", "add",
                         "https://example.com/reg"], root, 0,
           "trusted registry origin: https://example.com/reg")
    expect("trust add unchanged", ["registry", "trust", "add",
                                   "https://example.com/reg"], root, 0,
           "(unchanged)")
    out, _ = expect("trust list added", ["registry", "trust", "list"],
                    root, 0, "https://example.com/reg")
    expect("search now-trusted https fail-closed",
           ["search", "json", "--registry",
            "https://example.com/reg/index.json"], root, 1,
           "no HTTP/TLS primitive")
    expect("trust remove", ["registry", "trust", "remove",
                            "https://example.com/reg"], root, 0,
           "removed registry origin: https://example.com/reg")
    expect("trust remove default refused",
           ["registry", "trust", "remove",
            "https://zepalang-dev.github.io/zepa-packages"], root, 1,
           "always trusted and cannot be removed")
    expect("trust add invalid", ["registry", "trust", "add", "not a url"],
           root, 2, "Zepa registry trust error")
    expect("trust usage", ["registry", "trust", "bogus"], root, 2,
           "Zepa registry trust usage")

    expect("credential list empty", ["registry", "credential", "list"],
           root, 0)
    expect("credential set missing env",
           ["registry", "credential", "set", "https://example.com",
            "--token-env", "ZEPA_TEST_TOKEN_MISSING"], root, 2,
           "environment variable is missing or invalid")
    out, err = expect("credential set",
                      ["registry", "credential", "set",
                       "https://example.com", "--token-env",
                       "ZEPA_TEST_TOKEN"], root, 0,
                      "configured registry credential: https://example.com",
                      {"ZEPA_TEST_TOKEN": "dummy-token-value"})
    check("credential token never printed",
          "dummy-token-value" not in out + err)
    out, err = expect("credential list", ["registry", "credential", "list"],
                      root, 0, "https://example.com")
    check("credential list hides token", "dummy-token-value" not in out + err)
    expect("credential http refused",
           ["registry", "credential", "set", "http://example.com",
            "--token-env", "ZEPA_TEST_TOKEN"], root, 2,
           "Zepa registry credential error",
           {"ZEPA_TEST_TOKEN": "dummy-token-value"})
    expect("credential remove",
           ["registry", "credential", "remove", "https://example.com"],
           root, 0, "removed registry credential: https://example.com")
    expect("credential usage", ["registry", "credential", "bogus"], root, 2,
           "Zepa registry credential usage")

    # serve / registry publish fail-closed paths
    expect("registry serve missing token",
           ["registry", "serve", str(root / "srv")], root, 2,
           "ZEPA_REGISTRY_TOKEN is required")
    expect("registry serve missing secret",
           ["registry", "serve", str(root / "srv")], root, 2,
           "ZEPA_REGISTRY_SIGNING_SECRET is required",
           {"ZEPA_REGISTRY_TOKEN": "dummy"})
    expect("registry serve fail-closed",
           ["registry", "serve", str(root / "srv")], root, 1,
           "no TCP listener primitive",
           {"ZEPA_REGISTRY_TOKEN": "dummy",
            "ZEPA_REGISTRY_SIGNING_SECRET": "dummy-secret"})
    archive = registry / "packages/text-util-0.3.1.pkg"
    good_sha = hashlib.sha256(archive.read_bytes()).hexdigest()
    expect("registry publish checksum mismatch",
           ["registry", "publish", default_source.replace(
               "index.json", "publish"), str(archive),
            "text-util", "0.3.1", "0" * 64], root, 1,
           "publish checksum mismatch")
    expect("registry publish https fail-closed",
           ["registry", "publish", default_source.replace(
               "index.json", "publish"), str(archive),
            "text-util", "0.3.1", good_sha], root, 1,
           "no HTTP/TLS primitive")
    expect("registry publish untrusted",
           ["registry", "publish", "https://example.com/publish",
            str(archive), "text-util", "0.3.1", good_sha], root, 1,
           "not trusted")

    # ---- new registry: templates ------------------------------------
    out, _ = expect("new registry template",
                    ["new", "my-app", "--template", "registry:tmpl-lib",
                     "--registry", index], root, 0,
                    "Created my-app from registry template tmpl-lib 1.0.0")
    check("template name substituted",
          'name = "my-app"' in (root / "my-app/zepa.toml").read_text()
          and "hello my-app" in (root / "my-app/src/main.zp").read_text()
          and "{{name}}" not in (root / "my-app/README.md").read_text())
    check("template permissions reported not granted",
          "Template declares permissions: env (not granted" in out, out)
    out, _ = expect("new registry template json shorthand",
                    ["new", "registry:tmpl-lib@1.0.0", "--json",
                     "--registry", index, "--path", "tmpl-app"], root, 0)
    doc = json.loads(out[out.index("{"):])
    check("template json shape", doc["ok"] is True
          and doc["template"] == "registry:tmpl-lib"
          and doc["template_package"] == "tmpl-lib 1.0.0"
          and doc["permissions"] == ["env"], out)
    expect("new registry template yanked exact",
           ["new", "y-app", "--template", "registry:old-lib@0.1.0",
            "--registry", index], root, 1, "yanked")
    expect("new registry template not found",
           ["new", "n-app", "--template", "registry:nope-lib",
            "--registry", index], root, 1, "registry template not found")
    expect("new registry template invalid spec",
           ["new", "i-app", "--template", "registry:Bad Name",
            "--registry", index, "--json"], root, 1, "INVALID_TEMPLATE")
    expect("new registry template https fail-closed",
           ["new", "h-app", "--template", "registry:tmpl-lib"], root, 1,
           "no HTTP/TLS primitive")
    expect("new registry template target not empty",
           ["new", "my-app", "--template", "registry:tmpl-lib",
            "--registry", index, "--json"], root, 1, "TARGET_NOT_EMPTY")

    # ---- doctor / usage / smoke -------------------------------------
    out, _ = expect("doctor", ["doctor"], root, 0, "self_hosted: false")
    check("doctor registry scope", "+registry" in out, out)
    out, _ = expect("help lists registry", ["--help"], root, 0,
                    "zepa registry")
    check("help lists add/search/publish",
          "zepa add" in out and "zepa search" in out
          and "zepa publish" in out, out)
    hello = root / "hello.zp"
    hello.write_text('say "hi"\n')
    expect("run smoke", ["run", "hello.zp"], root, 0, "hi")
    expect("check smoke", ["check", "hello.zp"], root, 0)
    expect("unknown command still unknown", ["bogus-command"], root, 2,
           "unknown_command:bogus-command")

print(f"registry gate: {count[0] - len(fails)}/{count[0]} checks passed")
if fails:
    print("FAILURES:", ", ".join(fails))
    sys.exit(1)
PYEOF