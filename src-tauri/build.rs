fn main() {
    // L'interface est embarquée dans le binaire avec `include_dir!`, que Cargo
    // ne surveille pas : sans ces lignes, un rebuild peut réutiliser l'ancien
    // CSS ou l'ancien WASM, et l'APK garde l'ancienne interface.
    println!("cargo:rerun-if-changed=../crates/web");
    tauri_build::build()
}
