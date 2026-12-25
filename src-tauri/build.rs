fn main() {
    // Listing the commands makes Tauri refuse them to any window that is not
    // granted them in capabilities/.
    let commands = tauri_build::AppManifest::new().commands(&[
        "saved",
        "change",
        "add",
        "undo",
        "category",
        "choose_section",
        "practise",
        "open_site",
        "sign_in",
        "show_sign_in",
        "cancel_sign_in",
        "known_semesters",
        "semesters",
        "choose_semester",
        "check",
        "include_crowdmark",
        "disconnect",
        "debug_outlines",
    ]);
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(commands))
        .expect("failed to run tauri-build");
}
