#!/usr/bin/env bash
# Batch2 primitives (full self-host plan): env/has_env/env_get,
# stderr_write, platform/exe_suffix, read_bytes/write_bytes,
# sha256_bytes/sha256_file, make_dir/remove_file/remove_dir/
# rename_path in the Rust host, the seed VM, and BOTH C backends
# (Python reference host/zepa-bootstrap/c_backend.py and Zepa-owned
# bootstrap/b4/c_backend.zp). Manifest parity 86 (63 + 14 + 5 batch5 + 4 batch6 http_*).
#
# Contract: env() is "" when unset (has_env distinguishes, env_get
# takes a fallback); stderr_write returns bytes written; bytes are
# a list of ints 0-255 (no bytes type in the value model) capped
# at 8 MiB; read_bytes/sha256_file failures are error values
# (guest checks is_error, like read_file/list_dir); dir ops return
# bool, make_dir is true when the directory exists afterwards,
# remove_dir is empty-only, rename_path is rename(2) semantics.
# Rust host: filesystem/stdio/environment capability gates +
# workspace confinement; both C seeds have neither (declared
# divergence, same as read_file/list_dir/process_run). Owned-C
# bools print 1/0 (bare-long representation, pre-existing).
# sha256_file streams in Rust, reads whole-file in both C
# backends; same digest.
#
# Sections: manifest parity always; Python-C fixture compile+run
# always; seed-VM + owned-C fixture when ZEPA_BIN points at a seed
# binary built from this tree (seed2), else SKIP loudly.
set -euo pipefail
ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$ROOT_DIR"
PYTHON_BIN="${PYTHON_BIN:-python3}"
command -v "$PYTHON_BIN" >/dev/null 2>&1 || PYTHON_BIN=python
"$PYTHON_BIN" - <<'PYEOF'
import hashlib, os, re, subprocess, sys, tempfile
from pathlib import Path
ROOT = Path.cwd()
sys.path.insert(0, str(ROOT / "host" / "zepa-bootstrap"))
import c_backend

# Manifest parity: owned list == Python _BUILTIN_SPECS keys (86).
zp_src = (ROOT / "bootstrap/b4/c_backend.zp").read_text(encoding="utf-8")
manifest = re.search(r"c_backend_builtin_manifest\(\):\s+return \[(.*?)\]",
                     zp_src, re.S).group(1)
owned = set(re.findall(r'"([a-z0-9_]+)"', manifest))
assert owned == set(c_backend._BUILTIN_SPECS), (
    f"manifest drift owned-only={sorted(owned - set(c_backend._BUILTIN_SPECS))} "
    f"python-only={sorted(set(c_backend._BUILTIN_SPECS) - owned)}")
NEW = {"env", "has_env", "env_get", "stderr_write", "platform",
       "exe_suffix", "read_bytes", "write_bytes", "sha256_bytes",
       "sha256_file", "make_dir", "remove_file", "remove_dir",
       "rename_path"}
assert NEW <= owned and len(owned) == 86, len(owned)
print(f"PASS manifest parity ({len(owned)} builtins, batch2 primitives included)")

FIXTURE = '''
say "env=" + env("ZEPA_BATCH2_FIXTURE")
say "has_env=" + str(has_env("ZEPA_BATCH2_FIXTURE"))
say "has_env_missing=" + str(has_env("ZEPA_BATCH2_MISSING_XYZ"))
say "env_get=" + env_get("ZEPA_BATCH2_MISSING_XYZ", "fallback")
say "env_missing=[" + env("ZEPA_BATCH2_MISSING_XYZ") + "]"
say "platform=" + platform()
say "exe_suffix=[" + exe_suffix() + "]"
let written = stderr_write("stderr-line\\n")
say "stderr_written=" + str(written)
say "make_dir=" + str(make_dir("sub"))
say "make_dir_again=" + str(make_dir("sub"))
say "write_bytes=" + str(write_bytes("sub/data.bin", [0, 1, 65, 255, 10]))
let data = read_bytes("sub/data.bin")
say "read_bytes=" + json(data)
say "sha256_bytes=" + sha256_bytes([0, 1, 65, 255, 10])
say "sha256_file=" + sha256_file("sub/data.bin")
say "sha256_empty=" + sha256_bytes([])
say "read_missing_error=" + str(is_error(read_bytes("nope.bin")))
say "sha_missing_error=" + str(is_error(sha256_file("nope.bin")))
say "rename=" + str(rename_path("sub/data.bin", "sub/data2.bin"))
say "remove_dir_nonempty=" + str(remove_dir("sub"))
say "remove_file=" + str(remove_file("sub/data2.bin"))
say "remove_file_missing=" + str(remove_file("sub/data2.bin"))
say "write_text_ok=" + str(write_bytes("sub/keep.bin", [7]))
say "remove_dir_blocked=" + str(remove_dir("sub"))
say "remove_keep=" + str(remove_file("sub/keep.bin"))
say "remove_dir=" + str(remove_dir("sub"))
say "done"
'''
digest = hashlib.sha256(bytes([0, 1, 65, 255, 10])).hexdigest()
empty = hashlib.sha256(b"").hexdigest()
platform_name = {"win32": "windows", "darwin": "macos"}.get(
    sys.platform, "linux" if sys.platform.startswith("linux") else "unknown")
suffix = ".exe" if sys.platform == "win32" else ""
EXPECTED = f"""env=hello
has_env=true
has_env_missing=false
env_get=fallback
env_missing=[]
platform={platform_name}
exe_suffix=[{suffix}]
stderr_written=12
make_dir=true
make_dir_again=true
write_bytes=true
read_bytes=[0,1,65,255,10]
sha256_bytes={digest}
sha256_file={digest}
sha256_empty={empty}
read_missing_error=true
sha_missing_error=true
rename=true
remove_dir_nonempty=false
remove_file=true
remove_file_missing=false
write_text_ok=true
remove_dir_blocked=false
remove_keep=true
remove_dir=true
done
"""
ENV = dict(os.environ, ZEPA_BATCH2_FIXTURE="hello")
ENV.pop("ZEPA_BATCH2_MISSING_XYZ", None)

def check(label, stdout, stderr, bool_style):
    want = EXPECTED
    if bool_style == "int":
        want = want.replace("=true", "=1").replace("=false", "=0")
    got = stdout.replace("\r\n", "\n")
    assert got == want, f"{label} stdout mismatch:\n{got}\n--- want:\n{want}"
    assert stderr.replace("\r\n", "\n") == "stderr-line\n", \
        f"{label} stderr mismatch: {stderr!r}"
    print(f"PASS {label}")

with tempfile.TemporaryDirectory(prefix="zepa-primitives-gate-") as td:
    td = Path(td)
    src = td / "primitives_fixture.zp"
    src.write_text(FIXTURE, encoding="utf-8")

    # Python C backend: compile + run.
    result = c_backend.build_native_binary_from_file(
        str(src), str(td / "fixture_py"))
    run_dir = td / "run_py"; run_dir.mkdir()
    r = subprocess.run([result["exe_path"]], cwd=run_dir, env=ENV,
                       capture_output=True, text=True, timeout=120)
    assert r.returncode == 0, r.stderr
    check("python-c fixture", r.stdout, r.stderr, "bool")

    seed = os.environ.get("ZEPA_BIN") or os.environ.get("ZEPA_BOOTSTRAP_BIN")
    if not seed or not Path(seed).is_file():
        print("SKIP seed-vm + owned-c fixture (set ZEPA_BIN to a seed2 "
              "binary built from this tree)")
    else:
        # Seed VM: guest dispatch delegating to the seed host runtime.
        run_dir = td / "run_vm"; run_dir.mkdir()
        (run_dir / "primitives_fixture.zp").write_text(FIXTURE, encoding="utf-8")
        r = subprocess.run([seed, "run", "primitives_fixture.zp"],
                           cwd=run_dir, env=ENV, capture_output=True,
                           text=True, timeout=300)
        assert r.returncode == 0, r.stderr
        check("seed-vm fixture", r.stdout, r.stderr, "bool")

        # Owned C backend: seed build + run (bools print 1/0).
        run_dir = td / "run_owned"; run_dir.mkdir()
        (run_dir / "primitives_fixture.zp").write_text(FIXTURE, encoding="utf-8")
        r = subprocess.run([seed, "build", "primitives_fixture.zp"],
                           cwd=run_dir, env=ENV, capture_output=True,
                           text=True, timeout=300)
        assert r.returncode == 0, r.stdout + r.stderr
        exe = run_dir / ("primitives_fixture" + suffix)
        r = subprocess.run([str(exe)], cwd=run_dir, env=ENV,
                           capture_output=True, text=True, timeout=120)
        assert r.returncode == 0, r.stderr
        check("owned-c fixture", r.stdout, r.stderr, "int")

        # seed_main routes error lines to stderr, usage to stdout.
        r = subprocess.run([seed, "definitely-not-a-command"],
                           capture_output=True, text=True, timeout=120)
        assert r.returncode == 2, r.returncode
        assert "unknown_command:definitely-not-a-command" in r.stderr, r.stderr
        assert "usage: zepa" in r.stdout, r.stdout
        print("PASS seed_main error-to-stderr routing")

print("PASS verify_b4_c_backend_primitives")
PYEOF
