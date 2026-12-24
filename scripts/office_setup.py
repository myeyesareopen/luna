"""Assemble the private Windows x64 Office environment. No installers run on users' PCs."""
from concurrent.futures import ThreadPoolExecutor
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import urllib.request
from zipfile import ZipFile, ZIP_DEFLATED, ZipInfo

ROOT = Path(__file__).resolve().parents[1]
SPEC = ROOT / "scripts/office"
CACHE = Path(os.environ.get("LUNA_OFFICE_CACHE", ROOT / "src-tauri/target/office-download")).resolve()
OUT = ROOT / "office-runtime"
ARCHIVE = OUT / "runtime.zip"
MANIFEST = OUT / "manifest.json"
PYTHON = "https://www.python.org/ftp/python/3.13.12/python-3.13.12-embed-amd64.zip"
NODE = "https://nodejs.org/dist/v24.24.0/node-v24.24.0-win-x64.zip"
LO = "https://download.documentfoundation.org/libreoffice/stable/26.8.4/win/x86_64/LibreOffice_26.8.4_Win_x86-64.msi"
PINS = {
    PYTHON: "76f238f606250c87c6beac75dccd35ee99070a13490555936abb6cb64ecce3d0",
    NODE: "97cde0e6f2bfc44422cdb37ea507ca06f257b8bd70852ee532d44684e46561fc",
    LO: "ee44cbdb322e78eb730ccc4f6a3363443f71918b8ac7970dd3297a44da4588db",
}
WHEELS = json.loads((SPEC / "wheels.json").read_text())
SKILLS = ("docx", "pptx", "xlsx", "pdf")


def digest(path):
    with path.open("rb") as f:
        return hashlib.file_digest(f, "sha256").hexdigest()


def fingerprint():
    files = [Path(__file__), SPEC / "package.json", SPEC / "package-lock.json", SPEC / "wheels.json"]
    return hashlib.sha256("".join(map(digest, files)).encode()).hexdigest()


def fetch(url):
    path = CACHE / ("wheels" if url in WHEELS else "") / url.rsplit("/", 1)[1]
    expected = WHEELS.get(url) or PINS[url]
    if path.is_file() and digest(path) == expected:
        return path
    path.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=CACHE) as folder:
        tmp = Path(folder) / path.name
        try:
            response = urllib.request.urlopen(url, timeout=120)
        except OSError:
            if url != LO:
                raise
            response = urllib.request.urlopen(url.replace("download.documentfoundation.org/libreoffice/stable",
                                                         "downloadarchive.documentfoundation.org/libreoffice/old"), timeout=120)
        with response, tmp.open("wb") as stream:
            shutil.copyfileobj(response, stream)
        if digest(tmp) != expected:
            raise ValueError(f"{path.name} checksum mismatch")
        tmp.replace(path)
    return path


def libreoffice(msi):
    # Administrative extraction only. No registration, services or file associations.
    folder = CACHE / ("lo-" + PINS[LO][:12])
    if not (folder / "program/soffice.com").is_file():
        with tempfile.TemporaryDirectory(dir=CACHE) as stage:
            tree = Path(stage) / "lo"
            subprocess.run(["msiexec.exe", "/a", str(msi), "/qn", "TARGETDIR=" + str(tree)], check=True)
            tree.rename(folder)
    for name in ("license.txt", "LICENSE.html", "NOTICE", "CREDITS.fodt"):
        yield folder / name, "lo/" + name
    # Keep the conversion engine, filters, configuration and private VC runtime.
    languages = {"en", "en-US", "en-GB", "zh-CN", "zh-TW", "es", "de", "fr", "ja", "ko", "pt", "pt-BR"}
    for sub in ("program", "share", "presets", "System64"):
        for base, dirs, files in os.walk(folder / sub):
            rel = Path(base).relative_to(folder).as_posix()
            if rel == "share":
                dirs[:] = [d for d in dirs if d not in ("extensions", "gallery", "template", "wizards")]
            if rel == "program/resource":
                dirs[:] = [d for d in dirs if d.replace("_", "-") in languages]
            dirs.sort()
            for name in sorted(files):
                if rel == "share/config" and name.startswith("images_") and name != "images_colibre.zip":
                    continue
                if rel == "share/registry/res" and name.split("_")[-1][:-4] not in languages:
                    continue
                dest = "program" if sub == "System64" else rel
                yield Path(base) / name, f"lo/{dest}/{name}"


def assemble(out):
    with ThreadPoolExecutor(max_workers=5) as pool:
        sources = dict(zip([*PINS, *WHEELS], pool.map(fetch, [*PINS, *WHEELS])))
    subprocess.run(["npm.cmd", "ci", "--prefer-offline", "--no-audit", "--no-fund", "--ignore-scripts"],
                   cwd=SPEC, check=True)
    with ZipFile(out, "w", ZIP_DEFLATED) as bundle:
        def add(name, data):
            if name in bundle.NameToInfo or ".." in name.split("/") or name.startswith("/") or "\\" in name:
                raise ValueError(name)
            bundle.writestr(ZipInfo(name), data, ZIP_DEFLATED, compresslevel=4)

        with ZipFile(sources[PYTHON]) as z:
            for name in z.namelist():
                if name != "python313._pth":
                    add("python/" + name, z.read(name))
            add("python/python313._pth", b"python313.zip\n.\nLib/site-packages\n")
        for url in WHEELS:
            with ZipFile(sources[url]) as z:
                for name in z.namelist():
                    if name.endswith("/") or ".data/scripts/" in name:
                        continue
                    if name.startswith(("pandas/tests/", "numpy/")) and "/tests/" in name:
                        continue
                    add("python/Lib/site-packages/" + name, z.read(name))
        with ZipFile(sources[NODE]) as z:
            for name in ("node.exe", "LICENSE"):
                add("node/" + name, z.read(sources[NODE].stem + "/" + name))
        for path in sorted((SPEC / "node_modules").rglob("*")):
            if path.is_file() and ".bin" not in path.parts:
                add("node/" + path.relative_to(SPEC).as_posix(), path.read_bytes())
        for path, name in libreoffice(sources[LO]):
            add(name, path.read_bytes())
            if path.parent.name == "System64":
                # CPython already contains its own vcruntime140 DLLs.
                for folder in ("node", "python"):
                    if folder + "/" + path.name not in bundle.NameToInfo:
                        add(folder + "/" + path.name, path.read_bytes())


def verified():
    if not (MANIFEST.is_file() and ARCHIVE.is_file()):
        return False
    manifest = json.loads(MANIFEST.read_text())
    return manifest["inputs"] == fingerprint() and manifest["sha256"] == digest(ARCHIVE)


def resources():
    if not verified():
        raise ValueError("Run npm run office:setup to refresh Luna Office")
    yield ARCHIVE, "office-runtime/runtime.zip"
    yield SPEC / "office.py", "office-runtime/office.py"
    yield SPEC / "NOTICE.txt", "office-runtime/NOTICE.txt"
    for kind in SKILLS:
        for name in ("SKILL.md", "LICENSE.txt", "references/guide.md"):
            path = f"skills/luna-{kind}/{name}"
            yield ROOT / path, path


if __name__ == "__main__":
    if not verified():
        OUT.mkdir(exist_ok=True)
        CACHE.mkdir(parents=True, exist_ok=True)
        with tempfile.TemporaryDirectory(dir=OUT) as stage:
            archive = Path(stage) / "runtime.zip"
            assemble(archive)
            info = {"inputs": fingerprint(), "sha256": digest(archive)}
            archive.replace(ARCHIVE)
            manifest = Path(stage) / MANIFEST.name
            manifest.write_text(json.dumps(info), encoding="utf-8")
            manifest.replace(MANIFEST)
    print(f"Luna Office verified ({ARCHIVE.stat().st_size / 2**20:.1f} MiB)")
