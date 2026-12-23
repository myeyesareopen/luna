"""Install the pinned x64 MSVC libraries and local Luna speech models. Build time only."""
from pathlib import Path
import hashlib
import json
import shutil
import subprocess
import tarfile

ROOT = Path(__file__).resolve().parents[1]
CACHE = ROOT / "src-tauri/target/voice-download"
MODELS = ROOT / "voice-models"
resources = []
ORIGIN = "https://github.com/k2-fsa/sherpa-onnx/releases/download/"
LIB = "sherpa-onnx-v2.0.4-win-x64-shared-MT-Release-lib"
KWS = "sherpa-onnx-kws-zipformer-zh-en-3M-2025-12-20"
ASR = "sherpa-onnx-sense-voice-zh-en-ja-ko-yue-int8-2024-07-17"
TTS = "kokoro-multi-lang-v1_1"
VAD = "silero_vad.onnx"


def digest(file):
    if file.is_file():
        with file.open("rb") as stream:
            return hashlib.file_digest(stream, "sha256").hexdigest()
    return None


def fetch(url, sha):
    path = CACHE / url.split("/")[-1]
    if digest(path) != sha:
        print("Downloading", path.name, flush=True)
        tmp = path.with_suffix(".part")
        subprocess.run(["curl.exe", "--fail", "--location", "--silent", "--show-error",
                        "--retry", "3", "--output", tmp, ORIGIN + url], check=True)
        if digest(tmp) != sha:
            raise ValueError(f"SHA256 mismatch: {path.name}")
        tmp.replace(path)
    return path


def extract(archive, files):
    # Only install known regular files. Never extract paths or links from the archive.
    with tarfile.open(archive, "r|bz2") as tar:
        for member in tar:
            if member.isfile() and member.name in files:
                dest = files.pop(member.name)
                tmp = dest.with_suffix(".part")
                with tar.extractfile(member) as source, tmp.open("wb") as target:
                    shutil.copyfileobj(source, target)
                tmp.replace(dest)
    if files:
        raise ValueError(f"Missing files in {archive.name}: {list(files)}")


def install_models(tag, model, sha, prefix, files):
    resources.extend(files)
    def valid():
        return all(digest(MODELS / name) == checksum for name, checksum in files.items())
    if not valid():
        archive = fetch(f"{tag}/{model}.tar.bz2", sha)
        extract(archive, {model + "/" + name.removeprefix(prefix): MODELS / name for name in files})
        if not valid():
            raise ValueError(f"Incomplete models: {model}")


CACHE.mkdir(parents=True, exist_ok=True)
MODELS.mkdir(exist_ok=True)
libdir = CACHE / LIB / "lib"
runtime = MODELS / "v2.0.4"
runtime.mkdir(exist_ok=True)
names = ["sherpa-onnx-c-api.lib", "onnxruntime.lib", "sherpa-onnx-c-api.dll",
         "onnxruntime.dll", "onnxruntime_providers_shared.dll"]
libs = {f"{LIB}/lib/{name}": libdir / name for name in names}
if not all(p.is_file() for p in libs.values()):
    libdir.mkdir(exist_ok=True, parents=True)
    extract(fetch(f"v2.0.4/{LIB}.tar.bz2", "895a0160132486804490370626028fc97eac9c2fa3fcf6284b838ebbe4d15050"), libs)
for name in names:
    if name.endswith(".dll"):
        resources.append(f"v2.0.4/{name}")
    if name.endswith(".dll") and digest(runtime / name) != digest(libdir / name):
        shutil.copyfile(libdir / name, runtime / name)

install_models("kws-models", KWS, "68447f4fbc67e70eee3a93961f36e81e98f47aef73ce7e7ca00885c6cd3616a6", "kws-", {
    "kws-decoder-epoch-13-avg-2-chunk-8-left-64.onnx": "63a22dd60f40fff082ac3e09afa507f6787da36df76ded2fbe145fa233e22c21",
    "kws-encoder-epoch-13-avg-2-chunk-8-left-64.int8.onnx": "2ca84d6bfe73e1ea3c9c49f600f7cad1c9ddd423c53c906b8bfe802444dd78d5",
    "kws-joiner-epoch-13-avg-2-chunk-8-left-64.int8.onnx": "190d4067b4cc20b72a42a1916e69d92052000fb7051a427ebb1bc72a69207dc1",
    "kws-tokens.txt": "2d3f32311f9b692b964da3c90e830258d3e78e013cb0c992dbfb15cd5a1a71b0",
})
install_models("asr-models", ASR, "7d1efa2138a65b0b488df37f8b89e3d91a60676e416f515b952358d83dfd347e", "asr-", {
    "asr-model.int8.onnx": "c71f0ce00bec95b07744e116345e33d8cbbe08cef896382cf907bf4b51a2cd51",
    "asr-tokens.txt": "f449eb28dc567533d7fa59be34e2abca8784f771850c78a47fb731a31429a1dc",
    "asr-LICENSE": "221c6df10b0931a5629adad671ea48fb7747e034c414b6d2bfa275bc3dd4ea17",
})
(MODELS / "kokoro").mkdir(exist_ok=True)
install_models("tts-models", TTS, "b78e1ac42b852e839cceaafbe88f66806bf5860992d1d7b9a3f2ad1198427aed", "kokoro/", {
    "kokoro/model.onnx": "99db0bc8fd0c5033d249fe922db16768b71b4a6b26cfd93d206fbf66c76efb5f",
    "kokoro/voices.bin": "e64a5a581d8c2a350d848f51c3121657cd83aa07ed6109172177345874a7244c",
    "kokoro/tokens.txt": "931ab2df2400cd65d580a22402024c2347ced8ae9ea300e545144b1aacc48e14",
    "kokoro/lexicon-zh.txt": "fea060803db3e59193987f1a3436f56917bda09f3b3595b6588e46ae60cebf93",
    "kokoro/lexicon-us-en.txt": "7daaab53a181be9885b853a8582bf1838186317e5dadacbcef9c426d6fa0da14",
    "kokoro/date-zh.fst": "eb8aa079ae3cb81d8f4404992f39d61a0cb990947512b5b8d1e54d1f6980e718",
    "kokoro/phone-zh.fst": "1ac2b6fa56b1442320c4de7db08353bab8963a2b57f365eebcdd3a2d3562f8d7",
    "kokoro/number-zh.fst": "743f402181fcfebf76cc2f0546b71fa26476e626fbe4e460fb7b4c3a7a8bd5bd",
    "kokoro/LICENSE": "cfc7749b96f63bd31c3c42b5c471bf756814053e847c10f3eb003417bc523d30",
})
vad_sha = "9e2449e1087496d8d4caba907f23e0bd3f78d91fa552479bb9c23ac09cbb1fd6"
if digest(MODELS / VAD) != vad_sha:
    shutil.copyfile(fetch("asr-models/" + VAD, vad_sha), MODELS / VAD)
resources.append(VAD)
# Only include known model files, never unrelated local files under voice-models.
(CACHE / "resources.json").write_text(json.dumps(resources), encoding="utf-8")
print("Local voice models ready.")
