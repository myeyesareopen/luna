"""Package only verified Codex, office and voice resources."""
import json
from codex_setup import ROOT, RUNTIME, verify
import office_setup

tauri = ROOT / "src-tauri"
target = tauri / "target"
config = json.loads((tauri / "tauri.installer.conf.json").read_text(encoding="utf-8"))
runtime = RUNTIME.relative_to(ROOT).as_posix()
resources = {f"../{runtime}/{name}": f"{runtime}/{name}" for name in verify(RUNTIME)}
for name in json.loads((target / "voice-download/resources.json").read_text(encoding="utf-8")):
    path = (ROOT / "voice-models" / name).resolve(strict=True)
    name = path.relative_to((ROOT / "voice-models").resolve()).as_posix()
    resources[f"../voice-models/{name}"] = f"voice-models/{name}"
for source, dest in office_setup.resources():
    if source.name == "office.py":
        dest = source.relative_to(ROOT).as_posix()
    resources["../" + source.resolve(strict=True).relative_to(ROOT).as_posix()] = dest
config["bundle"]["resources"] = resources
(target / "installer.json").write_text(json.dumps(config), encoding="utf-8")
