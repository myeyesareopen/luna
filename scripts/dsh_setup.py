"""Build Luna's private Windows x64 runtime. End users need neither npm nor system Node."""
from pathlib import Path
import hashlib
import json
import os
import shutil
import stat
import subprocess
import tempfile
import zipfile

ROOT = Path(__file__).resolve().parents[1]
SPEC = ROOT / "scripts/dsh"
CACHE = ROOT / "src-tauri/target/dsh-download"
PIN = json.loads((SPEC / "node.json").read_text())
PACKAGE = json.loads((SPEC / "package.json").read_text())
DSH = PACKAGE["dependencies"]["@deepseek-ai/dsh"]
ENTRY = "node_modules/@deepseek-ai/dsh/lib/bin.js"
# Same hash as build.rs, independent of Git's checkout line endings.
REVISION = hashlib.sha256(b"".join((SPEC / f).read_bytes().replace(b"\r\n", b"\n")
                                   for f in ("node.json", "package.json", "package-lock.json"))).hexdigest()[:16]
RUNTIME = ROOT / "dsh-runtime" / REVISION


def digest(path):
    with path.open("rb") as f:
        return hashlib.file_digest(f, "sha256").hexdigest()


def node_archive():
    CACHE.mkdir(parents=True, exist_ok=True)
    name = f"node-v{PIN['version']}-win-x64.zip"
    path = CACHE / name
    if not path.is_file() or digest(path) != PIN["sha256"]:
        with tempfile.TemporaryDirectory(dir=CACHE) as tmp:
            archive = Path(tmp) / name
            subprocess.run(["curl.exe", "-fsSL", "--retry", "3", "--output", archive,
                            f"https://nodejs.org/dist/v{PIN['version']}/{name}"], check=True)
            if digest(archive) != PIN["sha256"]:
                raise ValueError(f"Node.js SHA256 mismatch: {name}")
            archive.replace(path)
    return path


def populate(stage):
    archive = node_archive()
    with zipfile.ZipFile(archive) as z:
        for src, dst in [("node.exe", "node.exe"), ("LICENSE", "NODE-LICENSE")]:
            with z.open(f"{archive.stem}/{src}") as f, (stage / dst).open("wb") as target:
                shutil.copyfileobj(f, target)
    for name in ("package.json", "package-lock.json"):
        shutil.copyfile(SPEC / name, stage / name)
    lock = json.loads((stage / "package-lock.json").read_text(encoding="utf-8"))
    for name, info in lock["packages"].items():
        if name and (not info.get("integrity") or
                     not info.get("resolved", "").startswith("https://registry.npmjs.org/")):
            raise ValueError(f"Missing npm integrity or non-registry package: {name}")
    # Keep npm and its configuration out of the installation. Use the pinned Node
    # to install native dependencies even when the build host uses another Node.
    npm = os.environ.get("npm_execpath")
    command = [stage / "node.exe", npm] if npm else ["npm.cmd"]
    subprocess.run([*command, "ci", "--ignore-scripts", "--no-audit", "--no-fund", "--no-bin-links",
                    "--prefer-offline", "--registry=https://registry.npmjs.org"], cwd=stage, check=True)


def inventory(root):
    # Cover all files, including optional native modules and license notices.
    h = hashlib.sha256()
    def visit(folder, prefix):
        with os.scandir(folder) as entries:
            for item in sorted(entries, key=lambda x: x.name):
                name = prefix + item.name
                if item.stat(follow_symlinks=False).st_file_attributes & stat.FILE_ATTRIBUTE_REPARSE_POINT:
                    raise ValueError(f"Unexpected link in runtime: {name}")
                if item.is_dir():
                    visit(item.path, name + "/")
                elif name != "manifest.json":
                    if item.name.lower() in {".env", ".npmrc"}:
                        raise ValueError(f"Unexpected local configuration: {name}")
                    h.update(name.encode("utf-8") + b"\0")
                    with open(item.path, "rb") as f:
                        h.update(hashlib.file_digest(f, "sha256").digest())
    visit(root, "")
    return {"revision": REVISION, "node": PIN["version"], "dsh": DSH, "sha256": h.hexdigest()}


def smoke(root):
    # Only operating system tools, no installed Node, global npm or desktop CLI.
    with tempfile.TemporaryDirectory() as tmp:
        system = Path(os.environ["SystemRoot"])
        env = {k: os.environ[k] for k in ("SystemRoot", "WINDIR", "COMSPEC", "TEMP", "TMP",
               "USERPROFILE", "APPDATA", "LOCALAPPDATA", "PATHEXT") if k in os.environ}
        env.update(DSH_HOME=tmp, DO_NOT_TRACK="1", PATH=f"{system}\\System32;{system}")
        for args, version in [([], "v" + PIN["version"]), ([root / ENTRY], DSH)]:
            out = subprocess.check_output([root / "node.exe", *args, "--version"], env=env,
                                          cwd=tmp, text=True, timeout=60)
            if out.strip() != version:
                raise RuntimeError(f"Expected {version}, received {out.strip()}")


def setup():
    RUNTIME.parent.mkdir(exist_ok=True)
    if RUNTIME.exists():
        manifest = RUNTIME / "manifest.json"
        if not manifest.is_file() or json.loads(manifest.read_text()) != inventory(RUNTIME):
            raise ValueError(f"Damaged runtime: {RUNTIME}. Move it aside and rebuild.")
        smoke(RUNTIME)
    else:
        with tempfile.TemporaryDirectory(dir=RUNTIME.parent) as tmp:
            stage = Path(tmp) / "runtime"
            stage.mkdir()
            populate(stage)
            smoke(stage)
            (stage / "manifest.json").write_text(json.dumps(inventory(stage)), encoding="utf-8")
            stage.rename(RUNTIME)
    print(f"Bundled DSH {DSH} / Node {PIN['version']} ready ({REVISION}).")


if __name__ == "__main__":
    setup()
