fn main() {
    // Listing the commands makes Tauri refuse them to any window that is not
    // granted them in capabilities/.
    let commands = tauri_build::AppManifest::new().commands(&["open_login", "who_am_i"]);
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(commands))
        .expect("failed to run tauri-build");
}
