"""Bind only this release's DSH revision and the voice assets verified at build time."""
import json
from dsh_setup import ROOT, RUNTIME

tauri = ROOT / "src-tauri"
target = tauri / "target"
config = json.loads((tauri / "tauri.installer.conf.json").read_text(encoding="utf-8"))
if not (RUNTIME / "manifest.json").is_file():
    raise RuntimeError("Run npm run runtime:setup before bundling.")
runtime = RUNTIME.relative_to(ROOT).as_posix()
resources = {f"../{runtime}/": runtime + "/"}
for name in json.loads((target / "voice-download/resources.json").read_text(encoding="utf-8")):
    path = (ROOT / "voice-models" / name).resolve(strict=True)
    name = path.relative_to((ROOT / "voice-models").resolve()).as_posix()
    resources[f"../voice-models/{name}"] = f"voice-models/{name}"
config["bundle"]["resources"] = resources
(target / "installer.json").write_text(json.dumps(config), encoding="utf-8")
