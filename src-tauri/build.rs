fn main() {
    let runtime: serde_json::Value =
        serde_json::from_str(include_str!("../scripts/codex/runtime.json")).unwrap();
    println!(
        "cargo:rustc-env=LUNA_CODEX_DIR=codex-runtime/{}",
        runtime["version"].as_str().unwrap()
    );
    println!(
        "cargo:rustc-env=LUNA_CODEX_VERSION={}",
        runtime["version"].as_str().unwrap()
    );

    // Text-only startup and update signals must also work without speech assets.
    println!("cargo:rustc-link-lib=delayimp");
    println!("cargo:rustc-link-arg=/DELAYLOAD:sherpa-onnx-c-api.dll");
    tauri_build::build()
}
