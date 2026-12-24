pub mod feed;
pub mod merge;
pub mod store;
#[cfg(test)]
mod test_server;
pub mod types;

pub fn run() {
    tauri::Builder::default()
        .run(tauri::generate_context!())
        .expect("error while running Autoplanner");
}
