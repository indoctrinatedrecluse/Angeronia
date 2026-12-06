use angeronia_core::forge::{
    CargoAction, CargoWorkspaceInfo, ForgeEvent, inspect_cargo_workspace, run_cargo_action,
    stop_cargo_process,
};
use angeronia_core::fs::{
    WorkspaceNode, read_file_content, read_workspace_tree, write_file_content,
};
use angeronia_core::pty::PtyManager;
use angeronia_core::{SanctumStatus, get_sanctum_status};
use std::path::PathBuf;
use std::sync::Arc;
use tauri::State;
use tauri::ipc::Channel;
use tokio::sync::Mutex;

struct AppState {
    active_cargo_pid: Arc<Mutex<Option<u32>>>,
    pty: PtyManager,
}

#[tauri::command]
fn sanctum_status() -> SanctumStatus {
    get_sanctum_status()
}

#[tauri::command]
fn open_workspace_tree(root: String) -> Result<Vec<WorkspaceNode>, String> {
    read_workspace_tree(&PathBuf::from(root))
}

#[tauri::command]
async fn inspect_workspace(root: String) -> Result<CargoWorkspaceInfo, String> {
    tokio::task::spawn_blocking(move || inspect_cargo_workspace(&PathBuf::from(root)))
        .await
        .map_err(|e| format!("Workspace inspection task failed: {e}"))?
}

#[tauri::command]
fn read_file(path: String) -> Result<String, String> {
    read_file_content(&PathBuf::from(path))
}

#[tauri::command]
fn save_file(path: String, content: String) -> Result<(), String> {
    write_file_content(&PathBuf::from(path), &content)
}

#[tauri::command]
async fn run_forge(
    state: State<'_, AppState>,
    root: String,
    action: CargoAction,
    release: bool,
    bin: Option<String>,
    on_event: Channel<ForgeEvent>,
) -> Result<(), String> {
    let pid_ref = Arc::clone(&state.active_cargo_pid);
    run_cargo_action(
        &PathBuf::from(root),
        action,
        release,
        bin,
        pid_ref,
        move |event| {
            let _ = on_event.send(event);
        },
    )
    .await
}

#[tauri::command]
async fn stop_forge(state: State<'_, AppState>) -> Result<bool, String> {
    stop_cargo_process(&state.active_cargo_pid).await
}

#[tauri::command]
fn pty_spawn(
    state: State<'_, AppState>,
    cwd: String,
    cols: u16,
    rows: u16,
    on_data: Channel<Vec<u8>>,
) -> Result<(), String> {
    state.pty.spawn(&PathBuf::from(cwd), cols, rows, move |bytes| {
        let _ = on_data.send(bytes);
    })
}

#[tauri::command]
fn pty_write(state: State<'_, AppState>, data: String) -> Result<(), String> {
    state.pty.write(data.as_bytes())
}

#[tauri::command]
fn pty_resize(state: State<'_, AppState>, cols: u16, rows: u16) -> Result<(), String> {
    state.pty.resize(cols, rows)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let app_state = AppState {
        active_cargo_pid: Arc::new(Mutex::new(None)),
        pty: PtyManager::new(),
    };

    tauri::Builder::default()
        .manage(app_state)
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .invoke_handler(tauri::generate_handler![
            sanctum_status,
            open_workspace_tree,
            inspect_workspace,
            read_file,
            save_file,
            run_forge,
            stop_forge,
            pty_spawn,
            pty_write,
            pty_resize
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
