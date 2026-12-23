fn main() {
    // Text-only startup and update signals must also work without speech assets.
    println!("cargo:rustc-link-lib=delayimp");
    println!("cargo:rustc-link-arg=/DELAYLOAD:sherpa-onnx-c-api.dll");
    tauri_build::build()
}
