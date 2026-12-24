pub mod feed;
pub mod merge;
pub mod session;
pub mod store;
#[cfg(test)]
mod test_server;
pub mod types;

use tauri::{AppHandle, Url};

#[tauri::command]
async fn open_login(app: AppHandle) -> Result<(), String> {
    session::open_login(app).await.map_err(|e| format!("{e:#}"))
}

#[tauri::command]
async fn who_am_i(app: AppHandle) -> Result<String, String> {
    let check = async {
        let base: Url = session::LEARN.parse()?;
        let client = session::session_client(&app, &base).await?;
        session::whoami(&client, &base).await
    };
    check.await.map_err(|e| format!("{e:#}"))
}

pub fn run() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![open_login, who_am_i])
        .run(tauri::generate_context!())
        .expect("error while running Autoplanner");
}
