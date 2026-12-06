use angeronia_core::dap::{
    BreakpointSpec, DapEvent, DapManager, DapStatus, StackFrameItem, VariableItem,
};
use angeronia_core::forge::{
    CargoAction, CargoWorkspaceInfo, ForgeEvent, inspect_cargo_workspace, run_cargo_action,
    stop_cargo_process,
};
use angeronia_core::forum::{
    CrateDetail, CrateSource, CrateSummary, InstalledCrate, default_sources, get_crate_detail,
    install_crate_in_manifest, list_installed_crates, remove_crate_from_manifest, search_crates,
};
use angeronia_core::fs::{
    WorkspaceNode, read_file_content, read_workspace_tree, write_file_content,
};
use angeronia_core::logging::{BoundedLogEntry, clear_logs, install_panic_hook, recent_logs};
use angeronia_core::lsp::{LspCompletionItem, LspEvent, LspLocation, LspManager, LspStatus};
use angeronia_core::oracle::{
    OracleRunResult, OracleSnippet, extract_snippets, run_oracle_snippet,
};
use angeronia_core::pantheon::{
    ConflictResolution, PantheonStateReport, evaluate_pantheon, load_all_extensions,
};
use angeronia_core::pty::PtyManager;
use angeronia_core::{SanctumStatus, get_sanctum_status};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use tauri::State;
use tauri::ipc::Channel;
use tokio::sync::Mutex;

struct AppState {
    active_cargo_pid: Arc<Mutex<Option<u32>>>,
    pty: PtyManager,
    lsp: LspManager,
    dap: DapManager,
}

#[tauri::command]
fn sanctum_status() -> SanctumStatus {
    get_sanctum_status()
}

#[tauri::command]
fn get_sanctum_logs() -> Vec<BoundedLogEntry> {
    recent_logs()
}

#[tauri::command]
fn clear_sanctum_logs() {
    clear_logs();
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
    target: Option<String>,
    on_event: Channel<ForgeEvent>,
) -> Result<(), String> {
    let pid_ref = Arc::clone(&state.active_cargo_pid);
    run_cargo_action(
        &PathBuf::from(root),
        action,
        release,
        bin,
        target,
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
    state
        .pty
        .spawn(&PathBuf::from(cwd), cols, rows, move |bytes| {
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

// --- The Oracle ---

#[tauri::command]
fn oracle_extract_snippets(source: String) -> Result<Vec<OracleSnippet>, String> {
    extract_snippets(&source)
}

#[tauri::command]
async fn oracle_run_snippet(
    source: String,
    snippet_id: String,
    workspace_root: Option<String>,
) -> OracleRunResult {
    let root_buf = workspace_root.filter(|s| !s.is_empty()).map(PathBuf::from);
    run_oracle_snippet(&source, &snippet_id, root_buf.as_deref()).await
}

// --- The Forum ---

#[tauri::command]
fn forum_default_sources() -> Vec<CrateSource> {
    default_sources()
}

#[tauri::command]
async fn forum_search_crates(
    query: String,
    sources: Vec<CrateSource>,
) -> Result<Vec<CrateSummary>, String> {
    search_crates(&query, &sources).await
}

#[tauri::command]
async fn forum_crate_detail(
    name: String,
    sources: Vec<CrateSource>,
) -> Result<CrateDetail, String> {
    get_crate_detail(&name, &sources).await
}

#[tauri::command]
fn forum_installed_crates(root: String) -> Result<Vec<InstalledCrate>, String> {
    list_installed_crates(&PathBuf::from(root))
}

#[tauri::command]
fn forum_install_crate(
    root: String,
    name: String,
    version: String,
    features: Vec<String>,
    dev: bool,
) -> Result<(), String> {
    install_crate_in_manifest(&PathBuf::from(root), &name, &version, &features, dev)
}

#[tauri::command]
fn forum_remove_crate(root: String, name: String, dev: bool) -> Result<(), String> {
    remove_crate_from_manifest(&PathBuf::from(root), &name, dev)
}

// --- Deep Rust LSP (rust-analyzer) ---

#[tauri::command]
async fn lsp_start(
    state: State<'_, AppState>,
    root: String,
    on_event: Channel<LspEvent>,
) -> Result<LspStatus, String> {
    state
        .lsp
        .start(&PathBuf::from(root), move |event| {
            let _ = on_event.send(event);
        })
        .await
}

#[tauri::command]
async fn lsp_stop(state: State<'_, AppState>) -> Result<(), String> {
    state.lsp.stop().await;
    Ok(())
}

#[tauri::command]
async fn lsp_did_open(
    state: State<'_, AppState>,
    path: String,
    text: String,
    version: i32,
) -> Result<(), String> {
    state
        .lsp
        .did_open(&PathBuf::from(path), &text, version)
        .await
}

#[tauri::command]
async fn lsp_did_change(
    state: State<'_, AppState>,
    path: String,
    text: String,
    version: i32,
) -> Result<(), String> {
    state
        .lsp
        .did_change(&PathBuf::from(path), &text, version)
        .await
}

#[tauri::command]
async fn lsp_did_save(
    state: State<'_, AppState>,
    path: String,
    text: String,
) -> Result<(), String> {
    state.lsp.did_save(&PathBuf::from(path), &text).await
}

#[tauri::command]
async fn lsp_hover(
    state: State<'_, AppState>,
    path: String,
    line: u32,
    character: u32,
) -> Result<Option<String>, String> {
    state.lsp.hover(&PathBuf::from(path), line, character).await
}

#[tauri::command]
async fn lsp_completion(
    state: State<'_, AppState>,
    path: String,
    line: u32,
    character: u32,
) -> Result<Vec<LspCompletionItem>, String> {
    state
        .lsp
        .completion(&PathBuf::from(path), line, character)
        .await
}

#[tauri::command]
async fn lsp_goto_definition(
    state: State<'_, AppState>,
    path: String,
    line: u32,
    character: u32,
) -> Result<Option<LspLocation>, String> {
    state
        .lsp
        .goto_definition(&PathBuf::from(path), line, character)
        .await
}

// --- The Pantheon (Extension Manager, Conflicts & Toolchain Scanner) ---

#[tauri::command]
async fn pantheon_evaluate(
    workspace_root: Option<String>,
    enabled_overrides: HashMap<String, bool>,
    resolutions: Vec<ConflictResolution>,
) -> Result<PantheonStateReport, String> {
    tokio::task::spawn_blocking(move || {
        let root_buf = workspace_root.filter(|s| !s.is_empty()).map(PathBuf::from);
        let exts = load_all_extensions(root_buf.as_deref(), &enabled_overrides);
        evaluate_pantheon(&exts, root_buf.as_deref(), &resolutions)
    })
    .await
    .map_err(|e| format!("Pantheon evaluation failed: {e}"))
}

// --- The Tribunal (DAP Debugger) ---

#[tauri::command]
async fn dap_probe() -> DapStatus {
    DapManager::probe_adapter().await
}

#[tauri::command]
async fn dap_launch(
    state: State<'_, AppState>,
    program: String,
    cwd: String,
    breakpoints: Vec<BreakpointSpec>,
    on_event: Channel<DapEvent>,
) -> Result<DapStatus, String> {
    state
        .dap
        .launch(
            &PathBuf::from(program),
            &PathBuf::from(cwd),
            &breakpoints,
            move |ev| {
                let _ = on_event.send(ev);
            },
        )
        .await
}

#[tauri::command]
async fn dap_continue(state: State<'_, AppState>, thread_id: u64) -> Result<(), String> {
    state.dap.continue_exec(thread_id).await
}

#[tauri::command]
async fn dap_step_over(state: State<'_, AppState>, thread_id: u64) -> Result<(), String> {
    state.dap.step_over(thread_id).await
}

#[tauri::command]
async fn dap_step_into(state: State<'_, AppState>, thread_id: u64) -> Result<(), String> {
    state.dap.step_into(thread_id).await
}

#[tauri::command]
async fn dap_step_out(state: State<'_, AppState>, thread_id: u64) -> Result<(), String> {
    state.dap.step_out(thread_id).await
}

#[tauri::command]
async fn dap_stack_trace(
    state: State<'_, AppState>,
    thread_id: u64,
) -> Result<Vec<StackFrameItem>, String> {
    state.dap.stack_trace(thread_id).await
}

#[tauri::command]
async fn dap_variables(
    state: State<'_, AppState>,
    frame_id: u64,
) -> Result<Vec<VariableItem>, String> {
    state.dap.variables_for_frame(frame_id).await
}

#[tauri::command]
async fn dap_stop(state: State<'_, AppState>) -> Result<(), String> {
    state.dap.stop().await;
    Ok(())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    install_panic_hook();

    let app_state = AppState {
        active_cargo_pid: Arc::new(Mutex::new(None)),
        pty: PtyManager::new(),
        lsp: LspManager::new(),
        dap: DapManager::new(),
    };

    tauri::Builder::default()
        .manage(app_state)
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .invoke_handler(tauri::generate_handler![
            sanctum_status,
            get_sanctum_logs,
            clear_sanctum_logs,
            open_workspace_tree,
            inspect_workspace,
            read_file,
            save_file,
            run_forge,
            stop_forge,
            pty_spawn,
            pty_write,
            pty_resize,
            oracle_extract_snippets,
            oracle_run_snippet,
            forum_default_sources,
            forum_search_crates,
            forum_crate_detail,
            forum_installed_crates,
            forum_install_crate,
            forum_remove_crate,
            lsp_start,
            lsp_stop,
            lsp_did_open,
            lsp_did_change,
            lsp_did_save,
            lsp_hover,
            lsp_completion,
            lsp_goto_definition,
            pantheon_evaluate,
            dap_probe,
            dap_launch,
            dap_continue,
            dap_step_over,
            dap_step_into,
            dap_step_out,
            dap_stack_trace,
            dap_variables,
            dap_stop
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
