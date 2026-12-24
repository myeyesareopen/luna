fn main() {
    let office = "../office-runtime/manifest.json";
    println!("cargo:rerun-if-changed={office}");
    if let Ok(data) = std::fs::read_to_string(office) {
        let manifest: serde_json::Value = serde_json::from_str(&data).unwrap();
        println!(
            "cargo:rustc-env=LUNA_OFFICE_SHA256={}",
            manifest["sha256"].as_str().unwrap()
        );
    }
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
