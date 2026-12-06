use angeronia_core::{SanctumStatus, get_sanctum_status};

#[tauri::command]
fn sanctum_status() -> SanctumStatus {
    get_sanctum_status()
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .invoke_handler(tauri::generate_handler![sanctum_status])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
