pub mod merge;
pub mod store;
pub mod types;

pub fn run() {
    tauri::Builder::default()
        .run(tauri::generate_context!())
        .expect("error while running Autoplanner");
}
