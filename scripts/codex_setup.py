"""Build the app-private Codex CLI from a pinned, integrity-checked Windows package."""
import base64
import hashlib
import json
from pathlib import Path
import shutil
import subprocess
import tarfile
import tempfile

ROOT = Path(__file__).resolve().parents[1]
SPEC = ROOT / "scripts/codex"
PIN = json.loads((SPEC / "runtime.json").read_text())
VERSION = PIN["version"]
RUNTIME = ROOT / "codex-runtime" / VERSION
CACHE = ROOT / "src-tauri/target/codex-download"
NOTICES = ("LICENSE.txt", "NOTICE.txt", "RATATUI-LICENSE", "RIPGREP-UNLICENSE")


def digest(path, algorithm="sha256"):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, algorithm).digest()


def archive():
    CACHE.mkdir(parents=True, exist_ok=True)
    name = f"openai-codex-{VERSION}-win32-x64.tgz"
    path = CACHE / name
    expected = base64.b64decode(PIN["sha512"], validate=True)
    if not path.is_file() or digest(path, "sha512") != expected:
        with tempfile.TemporaryDirectory(dir=CACHE) as folder:
            subprocess.run(["npm.cmd", "pack", f"@openai/codex@{VERSION}-win32-x64",
                            "--registry=https://registry.npmjs.org", "--ignore-scripts",
                            "--prefer-offline", "--silent"], cwd=folder, check=True)
            package = Path(folder) / name
            if digest(package, "sha512") != expected:
                raise ValueError("Codex package integrity check failed")
            package.replace(path)
    return path


def verify(root):
    # This allowlist is also the installer's resource list. Never bundle user state.
    files = dict(PIN["files"])
    for notice in NOTICES:
        files[notice] = digest(SPEC / notice).hex()
    files["manifest.json"] = digest(SPEC / "runtime.json").hex()
    for name, checksum in files.items():
        path = root / name
        if not path.resolve(strict=True).is_relative_to(root.resolve()) or digest(path).hex() != checksum:
            raise ValueError(f"Invalid bundled Codex file: {name}")
    return list(files)


def setup():
    RUNTIME.parent.mkdir(exist_ok=True)
    if not RUNTIME.exists():
        with tempfile.TemporaryDirectory(dir=RUNTIME.parent) as tmp:
            stage = Path(tmp) / "runtime"
            wanted = {"package/vendor/x86_64-pc-windows-msvc/" + key: key for key in PIN["files"]}
            with tarfile.open(archive(), "r|gz") as tar:
                for member in tar:
                    if member.isfile() and member.name in wanted:
                        target = stage / wanted.pop(member.name)
                        target.parent.mkdir(parents=True, exist_ok=True)
                        with tar.extractfile(member) as source, target.open("xb") as out:
                            shutil.copyfileobj(source, out)
            for name in NOTICES:
                shutil.copyfile(SPEC / name, stage / name)
            shutil.copyfile(SPEC / "runtime.json", stage / "manifest.json")
            verify(stage)
            stage.rename(RUNTIME)
    else:
        verify(RUNTIME)
    version = subprocess.check_output([RUNTIME / "bin/codex.exe", "--version"], text=True, timeout=30)
    if version.strip() != f"codex-cli {VERSION}":
        raise RuntimeError(f"Unexpected Codex CLI: {version}")
    print(f"Bundled Codex CLI {VERSION} ready (Windows x64).")


if __name__ == "__main__":
    setup()
