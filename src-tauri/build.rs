use sha2::{Digest, Sha256};

fn main() {
    // Keep an installed version and its updater's replacement independent.
    let mut revision = Sha256::new();
    for file in ["node.json", "package.json", "package-lock.json"] {
        let path = format!("../scripts/dsh/{file}");
        println!("cargo:rerun-if-changed={path}");
        let text = std::fs::read_to_string(path).expect("missing DSH runtime lock");
        revision.update(text.replace("\r\n", "\n"));
    }
    let hash = u64::from_be_bytes(revision.finalize()[..8].try_into().unwrap());
    println!("cargo:rustc-env=LUNA_DSH_DIR=dsh-runtime/{hash:016x}");

    // Text-only startup and update signals must also work without speech assets.
    println!("cargo:rustc-link-lib=delayimp");
    println!("cargo:rustc-link-arg=/DELAYLOAD:sherpa-onnx-c-api.dll");
    tauri_build::build()
}
