use angeronia_core::ai_antigravity::{
    AntigravityStatus, install_antigravity_cli, launch_agy_login, probe_antigravity,
    run_antigravity_acp_turn, set_manual_agy_exe,
};
use angeronia_core::ai_byok::{
    AiStreamEvent, ApprovalManager, ConnectionTestResult, ProviderConfigView,
    list_provider_configs, reveal_provider_key, run_byok_chat, save_provider_config,
    test_provider_connection,
};
use angeronia_core::ai_history::{
    ChatMessage, ChatSession, ChatSessionMeta, archive_and_new_chat, delete_chat_session,
    list_chat_sessions, load_chat_session, load_latest_chat, save_chat_session,
};
use angeronia_core::dap::{
    BreakpointSpec, DapEvent, DapManager, DapStatus, StackFrameItem, VariableItem,
};
use angeronia_core::forge::{
    CargoAction, CargoWorkspaceInfo, ForgeEvent, inspect_cargo_workspace, stop_cargo_process,
};
use angeronia_core::forum::{
    CrateDetail, CrateSource, CrateSummary, DepGraphData, InstalledCrate, default_sources,
    get_crate_detail, install_crate_in_manifest, list_installed_crates, remove_crate_from_manifest,
    search_crates, workspace_dependency_graph,
};
use angeronia_core::fs::{
    PersistedSession, QuickFileItem, WorkspaceNode, WorkspaceWatcher, create_dir_at,
    create_file_at, delete_path, list_quick_files, load_session_state, read_file_content,
    read_workspace_tree, rename_path, save_session_state, write_file_content,
};
use angeronia_core::git_studio::{
    GhWorkflowDef, GhWorkflowRun, GitCommitNode, GitDiffPair, GitOverview, gh_dispatch_workflow,
    gh_list_workflow_defs, gh_list_workflows, gh_rerun_workflow, gh_view_run_logs, git_checkout,
    git_commit, git_diff, git_diff_pair, git_discard, git_graph, git_overview, git_pull, git_push,
    git_stage, git_unstage,
};
use angeronia_core::logging::{BoundedLogEntry, clear_logs, install_panic_hook, recent_logs};
use angeronia_core::lsp::{
    LspCompletionItem, LspEvent, LspInlayHint, LspLocation, LspManager, LspStatus,
};
use angeronia_core::oracle::{
    OracleRunResult, OracleSnippet, extract_snippets, run_oracle_snippet,
};
use angeronia_core::pantheon::{
    ConflictResolution, FrameworkInsight, FrameworkSnippet, PantheonStateReport,
    analyze_framework_patterns, evaluate_pantheon, framework_snippets, load_all_extensions,
};
use angeronia_core::pty::PtyManager;
use angeronia_core::rust_tools::{
    RustStructureReport, ToolCommandReport, analyze_rust_structure, run_cargo_audit,
    run_cargo_bench, run_cargo_expand,
};
use angeronia_core::search::{ReplaceReport, SearchMatch, replace_in_workspace, search_workspace};
use angeronia_core::studio::{
    CourierRequest, CourierResponse, format_structured_text, send_courier_request,
};
use angeronia_core::{SanctumStatus, get_sanctum_status};
use std::collections::HashMap;
use std::path::Path;
use std::path::PathBuf;
use std::sync::Arc;
use tauri::ipc::Channel;
use tauri::{Emitter, Manager, RunEvent, State};
use tokio::sync::Mutex;

struct AppState {
    active_cargo_pid: Arc<Mutex<Option<u32>>>,
    pty: PtyManager,
    lsp: LspManager,
    dap: DapManager,
    watcher: WorkspaceWatcher,
    approvals: Arc<ApprovalManager>,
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
#[allow(clippy::too_many_arguments)]
async fn run_forge(
    state: State<'_, AppState>,
    root: String,
    action: CargoAction,
    release: bool,
    bin: Option<String>,
    target: Option<String>,
    all_features: Option<bool>,
    no_default_features: Option<bool>,
    features: Option<String>,
    on_event: Channel<ForgeEvent>,
) -> Result<(), String> {
    let pid_ref = Arc::clone(&state.active_cargo_pid);
    angeronia_core::forge::run_cargo_action_with_features(
        &PathBuf::from(root),
        action,
        release,
        bin,
        target,
        all_features.unwrap_or(false),
        no_default_features.unwrap_or(false),
        features,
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
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    cwd: String,
    cols: u16,
    rows: u16,
    on_data: Channel<Vec<u8>>,
) -> Result<(), String> {
    state.pty.spawn(
        &PathBuf::from(cwd),
        cols,
        rows,
        move |bytes| {
            let _ = on_data.send(bytes);
        },
        move || {
            let _ = app.emit("pty:exited", ());
        },
    )
}

#[tauri::command]
fn pty_kill(state: State<'_, AppState>) {
    state.pty.kill();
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

#[tauri::command]
async fn forum_dep_graph(root: String) -> Result<DepGraphData, String> {
    tokio::task::spawn_blocking(move || workspace_dependency_graph(&PathBuf::from(root)))
        .await
        .map_err(|e| format!("Dependency graph task failed: {e}"))?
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

#[tauri::command]
async fn lsp_inlay_hints(
    state: State<'_, AppState>,
    path: String,
    start_line: u32,
    end_line: u32,
) -> Result<Vec<LspInlayHint>, String> {
    state
        .lsp
        .inlay_hints(&PathBuf::from(path), start_line, end_line)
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

// --- Phase 7: Core Ergonomics (FS CRUD, Watcher, Quick Open, Search, Session) ---

#[tauri::command]
fn fs_create_file(path: String) -> Result<(), String> {
    create_file_at(&PathBuf::from(path))
}

#[tauri::command]
fn fs_create_dir(path: String) -> Result<(), String> {
    create_dir_at(&PathBuf::from(path))
}

#[tauri::command]
fn fs_rename(old_path: String, new_path: String) -> Result<(), String> {
    rename_path(&PathBuf::from(old_path), &PathBuf::from(new_path))
}

#[tauri::command]
fn fs_delete(path: String) -> Result<(), String> {
    delete_path(&PathBuf::from(path))
}

#[tauri::command]
async fn fs_list_quick_files(root: String) -> Result<Vec<QuickFileItem>, String> {
    tokio::task::spawn_blocking(move || list_quick_files(&PathBuf::from(root)))
        .await
        .map_err(|e| format!("Quick file list failed: {e}"))
}

#[tauri::command]
fn fs_watch_workspace(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    root: String,
) -> Result<(), String> {
    state.watcher.watch(&PathBuf::from(root), move || {
        let _ = app.emit("codex:fs-changed", ());
    })
}

#[tauri::command]
async fn workspace_search(
    root: String,
    query: String,
    use_regex: bool,
    case_sensitive: bool,
) -> Result<Vec<SearchMatch>, String> {
    tokio::task::spawn_blocking(move || {
        search_workspace(&PathBuf::from(root), &query, use_regex, case_sensitive)
    })
    .await
    .map_err(|e| format!("Search task failed: {e}"))?
}

#[tauri::command]
async fn workspace_replace(
    root: String,
    query: String,
    replacement: String,
    use_regex: bool,
    case_sensitive: bool,
) -> Result<ReplaceReport, String> {
    tokio::task::spawn_blocking(move || {
        replace_in_workspace(
            &PathBuf::from(root),
            &query,
            &replacement,
            use_regex,
            case_sensitive,
        )
    })
    .await
    .map_err(|e| format!("Replace task failed: {e}"))?
}

#[tauri::command]
fn session_load() -> PersistedSession {
    load_session_state()
}

#[tauri::command]
fn session_save(session: PersistedSession) -> Result<(), String> {
    save_session_state(&session)
}

// --- Phase 8: Visual Git Studio & GitHub Actions ---

#[tauri::command]
async fn annals_overview(root: String) -> GitOverview {
    git_overview(&PathBuf::from(root)).await
}

#[tauri::command]
async fn annals_graph(root: String, limit: Option<usize>) -> Result<Vec<GitCommitNode>, String> {
    git_graph(&PathBuf::from(root), limit.unwrap_or(35)).await
}

#[tauri::command]
async fn annals_diff(root: String, file: String, staged: bool) -> Result<String, String> {
    git_diff(&PathBuf::from(root), &file, staged).await
}

#[tauri::command]
async fn annals_diff_pair(root: String, file: String) -> Result<GitDiffPair, String> {
    git_diff_pair(&PathBuf::from(root), &file).await
}

#[tauri::command]
async fn annals_stage(root: String, file: String) -> Result<(), String> {
    git_stage(&PathBuf::from(root), &file).await
}

#[tauri::command]
async fn annals_unstage(root: String, file: String) -> Result<(), String> {
    git_unstage(&PathBuf::from(root), &file).await
}

#[tauri::command]
async fn annals_discard(root: String, file: String) -> Result<(), String> {
    git_discard(&PathBuf::from(root), &file).await
}

#[tauri::command]
async fn annals_commit(root: String, message: String) -> Result<String, String> {
    git_commit(&PathBuf::from(root), &message).await
}

#[tauri::command]
async fn annals_pull(root: String) -> Result<String, String> {
    git_pull(&PathBuf::from(root)).await
}

#[tauri::command]
async fn annals_push(root: String) -> Result<String, String> {
    git_push(&PathBuf::from(root)).await
}

#[tauri::command]
async fn annals_checkout(root: String, branch: String, create: bool) -> Result<String, String> {
    git_checkout(&PathBuf::from(root), &branch, create).await
}

#[tauri::command]
async fn annals_gh_workflows(root: String) -> Result<Vec<GhWorkflowRun>, String> {
    gh_list_workflows(&PathBuf::from(root)).await
}

#[tauri::command]
async fn annals_gh_rerun(root: String, run_id: u64) -> Result<String, String> {
    gh_rerun_workflow(&PathBuf::from(root), run_id).await
}

#[tauri::command]
async fn annals_gh_workflow_defs(root: String) -> Result<Vec<GhWorkflowDef>, String> {
    gh_list_workflow_defs(&PathBuf::from(root)).await
}

#[tauri::command]
async fn annals_gh_dispatch(
    root: String,
    workflow_id: u64,
    branch: String,
) -> Result<String, String> {
    gh_dispatch_workflow(&PathBuf::from(root), workflow_id, &branch).await
}

#[tauri::command]
async fn annals_gh_run_logs(root: String, run_id: u64) -> Result<String, String> {
    gh_view_run_logs(&PathBuf::from(root), run_id).await
}

// --- Phase 9 & 10: Active Framework Extensions & Deep Rust Tooling ---

#[tauri::command]
fn pantheon_snippets() -> Vec<FrameworkSnippet> {
    framework_snippets()
}

#[tauri::command]
fn pantheon_analyze_source(source: String) -> Vec<FrameworkInsight> {
    analyze_framework_patterns(&source)
}

#[tauri::command]
fn rust_analyze_structure(source: String) -> Result<RustStructureReport, String> {
    analyze_rust_structure(&source)
}

#[tauri::command]
async fn rust_cargo_expand(root: String, item_path: Option<String>) -> ToolCommandReport {
    run_cargo_expand(&PathBuf::from(root), item_path).await
}

#[tauri::command]
async fn rust_cargo_audit(root: String) -> ToolCommandReport {
    run_cargo_audit(&PathBuf::from(root)).await
}

#[tauri::command]
async fn rust_cargo_bench(root: String) -> ToolCommandReport {
    run_cargo_bench(&PathBuf::from(root)).await
}

// --- Studio Extensions (Courier HTTP, Alchemist JSON/TOML) ---

#[tauri::command]
async fn studio_courier_send(req: CourierRequest) -> Result<CourierResponse, String> {
    send_courier_request(req).await
}

#[tauri::command]
fn studio_format_text(kind: String, input: String, minify: bool) -> Result<String, String> {
    format_structured_text(&kind, &input, minify)
}

// --- AI History (Workspace-Scoped .AIChat & .Antigravity) ---

#[tauri::command]
fn ai_history_list(namespace: String, workspace_root: Option<String>) -> Vec<ChatSessionMeta> {
    let root = workspace_root.filter(|s| !s.is_empty()).map(PathBuf::from);
    list_chat_sessions(&namespace, root.as_deref())
}

#[tauri::command]
fn ai_history_load(
    namespace: String,
    workspace_root: Option<String>,
    chat_id: String,
) -> Result<ChatSession, String> {
    let root = workspace_root.filter(|s| !s.is_empty()).map(PathBuf::from);
    load_chat_session(&namespace, root.as_deref(), &chat_id)
}

#[tauri::command]
fn ai_history_save(
    namespace: String,
    workspace_root: Option<String>,
    session: ChatSession,
) -> Result<ChatSession, String> {
    let root = workspace_root.filter(|s| !s.is_empty()).map(PathBuf::from);
    save_chat_session(&namespace, root.as_deref(), session)
}

#[tauri::command]
fn ai_history_archive_new(
    namespace: String,
    workspace_root: Option<String>,
    current_id: Option<String>,
) -> Result<ChatSession, String> {
    let root = workspace_root.filter(|s| !s.is_empty()).map(PathBuf::from);
    archive_and_new_chat(&namespace, root.as_deref(), current_id.as_deref())
}

#[tauri::command]
fn ai_history_delete(
    namespace: String,
    workspace_root: Option<String>,
    chat_id: String,
) -> Result<(), String> {
    let root = workspace_root.filter(|s| !s.is_empty()).map(PathBuf::from);
    delete_chat_session(&namespace, root.as_deref(), &chat_id)
}

#[tauri::command]
fn ai_history_latest(namespace: String, workspace_root: Option<String>) -> Option<ChatSession> {
    let root = workspace_root.filter(|s| !s.is_empty()).map(PathBuf::from);
    load_latest_chat(&namespace, root.as_deref())
}

// --- BYOK AI Chat & Keyring ---

#[tauri::command]
fn ai_list_providers() -> Vec<ProviderConfigView> {
    list_provider_configs()
}

#[tauri::command]
fn ai_save_provider(
    provider: String,
    api_key: Option<String>,
    custom_endpoint: Option<String>,
) -> Result<(), String> {
    save_provider_config(&provider, api_key, custom_endpoint)
}

#[tauri::command]
fn ai_reveal_key(provider: String) -> Result<String, String> {
    reveal_provider_key(&provider)
}

#[tauri::command]
async fn ai_test_provider(provider: String) -> ConnectionTestResult {
    test_provider_connection(&provider).await
}

#[tauri::command]
async fn ai_resolve_approval(
    state: State<'_, AppState>,
    approval_id: String,
    approved: bool,
) -> Result<bool, String> {
    Ok(state.approvals.resolve(&approval_id, approved).await)
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
async fn ai_byok_send(
    state: State<'_, AppState>,
    provider: String,
    model: String,
    prompt: String,
    attached_files: Vec<String>,
    history: Vec<(String, String)>,
    workspace_root: Option<String>,
    yolo_mode: bool,
    on_event: Channel<AiStreamEvent>,
) -> Result<(), String> {
    let root = workspace_root.filter(|s| !s.is_empty()).map(PathBuf::from);
    let approvals = Arc::clone(&state.approvals);
    run_byok_chat(
        &provider,
        &model,
        &prompt,
        &attached_files,
        &history,
        root.as_deref(),
        yolo_mode,
        approvals,
        move |ev| {
            let _ = on_event.send(ev);
        },
    )
    .await;
    Ok(())
}

// --- Antigravity (agy acp) Client ---

#[tauri::command]
async fn agy_probe() -> AntigravityStatus {
    probe_antigravity().await
}

#[tauri::command]
async fn agy_set_manual_exe(path: String) -> Result<AntigravityStatus, String> {
    set_manual_agy_exe(&path).await
}

#[tauri::command]
async fn agy_install_cli() -> Result<String, String> {
    install_antigravity_cli().await
}

#[tauri::command]
async fn agy_launch_login() -> Result<String, String> {
    launch_agy_login().await
}

#[tauri::command]
async fn agy_acp_send(
    state: State<'_, AppState>,
    prompt: String,
    attached_files: Vec<String>,
    history: Vec<ChatMessage>,
    workspace_root: Option<String>,
    turbo_mode: bool,
    on_event: Channel<AiStreamEvent>,
) -> Result<(), String> {
    let root = workspace_root.filter(|s| !s.is_empty()).map(PathBuf::from);
    let approvals = Arc::clone(&state.approvals);
    run_antigravity_acp_turn(
        &prompt,
        &attached_files,
        &history,
        root.as_deref(),
        turbo_mode,
        approvals,
        move |ev| {
            let _ = on_event.send(ev);
        },
    )
    .await;
    Ok(())
}

#[tauri::command]
async fn lsp_code_actions(
    state: State<'_, AppState>,
    path: String,
    start_line: u32,
    start_character: u32,
    end_line: u32,
    end_character: u32,
) -> Result<Vec<angeronia_core::lsp::LspCodeAction>, String> {
    state
        .lsp
        .code_actions(
            Path::new(&path),
            start_line,
            start_character,
            end_line,
            end_character,
        )
        .await
}

#[tauri::command]
async fn rust_explain_error(code: String) -> angeronia_core::rust_tools::ToolCommandReport {
    angeronia_core::rust_tools::explain_error_code(&code).await
}

#[tauri::command]
async fn rust_analyze_borrow(message: String) -> angeronia_core::rust_tools::BorrowExplanation {
    angeronia_core::rust_tools::analyze_borrow_diagnostic(&message).await
}

#[tauri::command]
async fn rust_emit_ir(
    root: Option<String>,
    source: String,
    symbol: Option<String>,
    kind: String,
) -> angeronia_core::rust_tools::ToolCommandReport {
    let root_pb = root.filter(|s| !s.is_empty()).map(PathBuf::from);
    angeronia_core::rust_tools::emit_rust_ir(root_pb.as_deref(), &source, symbol.as_deref(), &kind)
        .await
}

#[tauri::command]
async fn rust_cargo_bloat(root: String) -> angeronia_core::rust_tools::ToolCommandReport {
    angeronia_core::rust_tools::run_cargo_bloat(Path::new(&root)).await
}

#[tauri::command]
async fn rust_scan_unused_deps(root: String) -> angeronia_core::rust_tools::UnusedDepsReport {
    angeronia_core::rust_tools::scan_unused_deps(Path::new(&root)).await
}

#[tauri::command]
async fn rust_cargo_semver_checks(root: String) -> angeronia_core::rust_tools::ToolCommandReport {
    angeronia_core::rust_tools::run_cargo_semver_checks(Path::new(&root)).await
}

#[tauri::command]
async fn rust_cargo_llvm_cov(root: String) -> angeronia_core::rust_tools::CoverageReport {
    angeronia_core::rust_tools::run_cargo_llvm_cov(Path::new(&root)).await
}

#[tauri::command]
async fn rust_insta_or_fuzz(
    root: String,
    mode: String,
    target: Option<String>,
) -> angeronia_core::rust_tools::ToolCommandReport {
    angeronia_core::rust_tools::run_insta_or_fuzz(Path::new(&root), &mode, target.as_deref()).await
}

#[tauri::command]
async fn rust_flamegraph(
    root: String,
    bin_target: Option<String>,
) -> angeronia_core::rust_tools::FlamegraphReport {
    angeronia_core::rust_tools::run_flamegraph(Path::new(&root), bin_target.as_deref()).await
}

#[tauri::command]
async fn domain_probe_list() -> angeronia_core::rust_tools::ToolCommandReport {
    angeronia_core::domains::probe_list_probes().await
}

#[tauri::command]
async fn domain_probe_flash(
    root: String,
    chip: String,
) -> angeronia_core::rust_tools::ToolCommandReport {
    angeronia_core::domains::probe_flash(Path::new(&root), &chip).await
}

#[tauri::command]
async fn domain_sqlx_migrate(
    root: String,
    action: String,
) -> angeronia_core::rust_tools::ToolCommandReport {
    angeronia_core::domains::db_sqlx_migrate(Path::new(&root), &action).await
}

#[tauri::command]
async fn domain_sqlite_query(
    db_path: String,
    sql: String,
) -> angeronia_core::domains::DbQueryReport {
    angeronia_core::domains::db_query_sqlite(Path::new(&db_path), &sql).await
}

#[tauri::command]
fn domain_render_rustdoc(
    source: String,
    is_markdown: bool,
) -> angeronia_core::domains::RustdocPreviewReport {
    angeronia_core::domains::render_rustdoc_preview(&source, is_markdown)
}

#[tauri::command]
fn domain_decode_bits(
    input: String,
) -> Result<angeronia_core::domains::BitfieldDecodeReport, String> {
    angeronia_core::domains::decode_number_bits(&input)
}

#[tauri::command]
fn domain_repr_c_layout(
    source: String,
) -> Result<Vec<angeronia_core::domains::StructLayoutReport>, String> {
    angeronia_core::domains::calculate_repr_c_layout(&source)
}

#[tauri::command]
async fn domain_clipboard_read() -> Result<String, String> {
    angeronia_core::domains::clipboard_read_os().await
}

#[tauri::command]
async fn domain_clipboard_write(text: String) -> Result<(), String> {
    angeronia_core::domains::clipboard_write_os(&text).await
}

#[tauri::command]
async fn domain_wsl_distros() -> angeronia_core::domains::WslDistrosReport {
    angeronia_core::domains::list_wsl_distros().await
}

#[tauri::command]
async fn domain_remote_cargo(
    mode: String,
    target: String,
    remote_path: String,
    cargo_args: String,
) -> angeronia_core::rust_tools::ToolCommandReport {
    angeronia_core::domains::run_remote_cargo(&mode, &target, &remote_path, &cargo_args).await
}

#[tauri::command]
fn license_get_state() -> angeronia_core::licensing::LicenseView {
    angeronia_core::licensing::get_license_state()
}

#[tauri::command]
fn license_reveal_key() -> Result<String, String> {
    angeronia_core::licensing::reveal_license_key()
}

#[tauri::command]
async fn license_activate(
    license_key: String,
    username: String,
    password: String,
) -> Result<angeronia_core::licensing::LicenseView, String> {
    angeronia_core::licensing::activate_license(&license_key, &username, &password).await
}

#[tauri::command]
async fn license_validate_heartbeat() -> angeronia_core::licensing::LicenseView {
    angeronia_core::licensing::validate_license_heartbeat().await
}

#[tauri::command]
async fn license_remove(
    password: Option<String>,
) -> Result<angeronia_core::licensing::LicenseView, String> {
    angeronia_core::licensing::remove_license(password.as_deref()).await
}

#[tauri::command]
async fn updater_check() -> Result<angeronia_core::updater::UpdateCheckResult, String> {
    angeronia_core::updater::check_for_updates().await
}

#[tauri::command]
async fn updater_download_and_install(
    download_url: String,
    asset_name: String,
    on_progress: Channel<angeronia_core::updater::UpdateProgress>,
) -> Result<(), String> {
    angeronia_core::updater::download_and_install_update(&download_url, &asset_name, move |p| {
        let _ = on_progress.send(p);
    })
    .await
}

#[tauri::command]
async fn lsp_start_for_file(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    root: String,
    file_path: String,
) -> Result<LspStatus, String> {
    let Some(spec) = angeronia_core::polyglot::detect_lsp_for_file(Path::new(&file_path)) else {
        return Ok(LspStatus {
            available: false,
            running: false,
            message: "No external LSP configured for this file type.".to_string(),
        });
    };
    let arg_refs: Vec<&str> = spec.args.iter().map(|s| s.as_str()).collect();
    state
        .lsp
        .start_with_command(Path::new(&root), &spec.command, &arg_refs, move |ev| {
            let _ = app.emit("lsp:event", ev);
        })
        .await
}

#[tauri::command]
async fn lsp_find_references(
    state: State<'_, AppState>,
    path: String,
    line: u32,
    character: u32,
) -> Result<Vec<angeronia_core::lsp::LspReferenceItem>, String> {
    state
        .lsp
        .find_references(Path::new(&path), line, character)
        .await
}

#[tauri::command]
async fn lsp_rename_symbol(
    state: State<'_, AppState>,
    path: String,
    line: u32,
    character: u32,
    new_name: String,
) -> Result<Vec<angeronia_core::lsp::LspTextEdit>, String> {
    state
        .lsp
        .rename_symbol(Path::new(&path), line, character, &new_name)
        .await
}

#[tauri::command]
fn lsp_apply_edits(edits: Vec<angeronia_core::lsp::LspTextEdit>) -> Result<Vec<String>, String> {
    angeronia_core::lsp::apply_workspace_edits(&edits)
}

#[tauri::command]
fn rust_breadcrumbs(source: String, line: u32) -> Vec<angeronia_core::rust_tools::BreadcrumbItem> {
    angeronia_core::rust_tools::extract_rust_breadcrumbs(&source, line)
}

#[tauri::command]
async fn polyglot_run_file(
    file_path: String,
    workspace_root: Option<String>,
) -> angeronia_core::polyglot::PolyglotRunReport {
    let ws = workspace_root.filter(|s| !s.is_empty()).map(PathBuf::from);
    angeronia_core::polyglot::run_polyglot_file(Path::new(&file_path), ws.as_deref()).await
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
fn pty_spawn_session(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    session_id: String,
    cwd: String,
    profile: Option<String>,
    cols: u16,
    rows: u16,
    on_data: Channel<Vec<u8>>,
) -> Result<(), String> {
    let sid = session_id.clone();
    state.pty.spawn_session(
        &session_id,
        &PathBuf::from(cwd),
        profile.as_deref(),
        cols,
        rows,
        move |bytes| {
            let _ = on_data.send(bytes);
        },
        move || {
            let _ = app.emit("pty:exited", &sid);
        },
    )
}

#[tauri::command]
fn pty_write_session(
    state: State<'_, AppState>,
    session_id: String,
    data: String,
) -> Result<(), String> {
    state.pty.write_session(&session_id, data.as_bytes())
}

#[tauri::command]
fn pty_resize_session(
    state: State<'_, AppState>,
    session_id: String,
    cols: u16,
    rows: u16,
) -> Result<(), String> {
    state.pty.resize_session(&session_id, cols, rows)
}

#[tauri::command]
fn pty_kill_session(state: State<'_, AppState>, session_id: String) {
    state.pty.kill_session(&session_id);
}

#[tauri::command]
async fn forum_check_outdated(root: String) -> Result<String, String> {
    angeronia_core::forum::check_outdated_crates(Path::new(&root)).await
}

#[tauri::command]
fn workspace_scan_todos(root: String) -> Result<Vec<angeronia_core::search::TodoItem>, String> {
    angeronia_core::search::scan_workspace_todos(Path::new(&root))
}

#[tauri::command]
async fn domain_docker_status(root: String) -> angeronia_core::domains::DockerStatusReport {
    angeronia_core::domains::docker_status(Path::new(&root)).await
}

#[tauri::command]
async fn domain_docker_action(
    root: String,
    action: String,
    target: Option<String>,
) -> angeronia_core::rust_tools::ToolCommandReport {
    angeronia_core::domains::docker_action(Path::new(&root), &action, target.as_deref()).await
}

#[tauri::command]
async fn rust_format_source(source: String) -> Result<String, String> {
    angeronia_core::rust_tools::format_rust_source(&source).await
}

#[tauri::command]
fn rust_outline(source: String) -> Vec<angeronia_core::rust_tools::OutlineSymbol> {
    angeronia_core::rust_tools::extract_rust_outline(&source)
}

#[tauri::command]
fn rust_call_graph(source: String) -> angeronia_core::rust_tools::CallOwnershipGraph {
    angeronia_core::rust_tools::extract_call_ownership_graph(&source)
}

#[tauri::command]
fn rust_module_graph(root: String) -> angeronia_core::rust_tools::ModuleGraph {
    angeronia_core::rust_tools::extract_module_import_graph(Path::new(&root))
}

#[tauri::command]
async fn git_file_hunks(
    root: String,
    file_path: String,
) -> angeronia_core::git_studio::FileDiffHunks {
    angeronia_core::git_studio::git_file_hunks(Path::new(&root), Path::new(&file_path)).await
}

#[tauri::command]
async fn git_line_blame(root: String, file_path: String, line: u32) -> Option<String> {
    angeronia_core::git_studio::git_line_blame(Path::new(&root), Path::new(&file_path), line).await
}

#[tauri::command]
async fn annals_stash_action(
    root: String,
    action: String,
    message: Option<String>,
) -> Result<String, String> {
    angeronia_core::git_studio::git_stash_action(Path::new(&root), &action, message.as_deref())
        .await
}

#[tauri::command]
async fn annals_worktree_list(root: String) -> Result<String, String> {
    angeronia_core::git_studio::git_worktree_list(Path::new(&root)).await
}

#[tauri::command]
async fn annals_gh_pr_list(root: String) -> Result<String, String> {
    angeronia_core::git_studio::gh_pr_list(Path::new(&root)).await
}

#[tauri::command]
fn deep_generate_structs(
    input: String,
    format: String,
    root_name: String,
) -> Result<String, String> {
    angeronia_core::deep_rust::generate_rust_structs(&input, &format, &root_name)
}

#[tauri::command]
fn deep_criterion_benches(root: String) -> Vec<angeronia_core::deep_rust::CriterionBenchItem> {
    angeronia_core::deep_rust::scan_criterion_benchmarks(Path::new(&root))
}

#[tauri::command]
async fn deep_cargo_tree_dups(root: String) -> angeronia_core::rust_tools::ToolCommandReport {
    angeronia_core::deep_rust::run_cargo_tree_duplicates(Path::new(&root)).await
}

#[tauri::command]
fn deep_parse_backtrace(
    root: Option<String>,
    trace: String,
) -> Vec<angeronia_core::deep_rust::BacktraceFrame> {
    let ws = root.filter(|s| !s.is_empty()).map(PathBuf::from);
    angeronia_core::deep_rust::parse_rust_backtrace(ws.as_deref(), &trace)
}

#[tauri::command]
fn deep_test_regex(pattern: String, text: String) -> angeronia_core::deep_rust::RegexTestReport {
    angeronia_core::deep_rust::test_rust_regex(&pattern, &text)
}

#[tauri::command]
fn deep_parse_tracing(ndjson: String) -> Vec<angeronia_core::deep_rust::TracingLogEvent> {
    angeronia_core::deep_rust::parse_tracing_ndjson(&ndjson)
}

#[tauri::command]
async fn deep_inspect_binary(
    path: String,
) -> Result<angeronia_core::deep_rust::BinaryInspectReport, String> {
    angeronia_core::deep_rust::inspect_binary_file(Path::new(&path)).await
}

#[tauri::command]
async fn deep_build_cargo_doc(root: String) -> angeronia_core::deep_rust::CargoDocReport {
    angeronia_core::deep_rust::build_cargo_doc(Path::new(&root)).await
}

#[tauri::command]
fn deep_scaffold_project(
    parent_dir: String,
    project_name: String,
    template: String,
) -> Result<String, String> {
    angeronia_core::deep_rust::scaffold_rust_project(
        Path::new(&parent_dir),
        &project_name,
        &template,
    )
}

#[tauri::command]
async fn deep_graphql_query(
    url: String,
    query: String,
    variables_json: Option<String>,
) -> Result<String, String> {
    angeronia_core::deep_rust::run_graphql_query(&url, &query, variables_json.as_deref()).await
}

#[tauri::command]
async fn deep_grpcurl(
    endpoint: String,
    method: Option<String>,
    payload_json: Option<String>,
) -> angeronia_core::rust_tools::ToolCommandReport {
    angeronia_core::deep_rust::run_grpcurl(&endpoint, method.as_deref(), payload_json.as_deref())
        .await
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    install_panic_hook();
    angeronia_core::updater::cleanup_update_artifacts();

    let app_state = AppState {
        active_cargo_pid: Arc::new(Mutex::new(None)),
        pty: PtyManager::new(),
        lsp: LspManager::new(),
        dap: DapManager::new(),
        watcher: WorkspaceWatcher::new(),
        approvals: Arc::new(ApprovalManager::new()),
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
            pty_kill,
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
            forum_dep_graph,
            lsp_start,
            lsp_stop,
            lsp_did_open,
            lsp_did_change,
            lsp_did_save,
            lsp_hover,
            lsp_completion,
            lsp_goto_definition,
            lsp_inlay_hints,
            pantheon_evaluate,
            dap_probe,
            dap_launch,
            dap_continue,
            dap_step_over,
            dap_step_into,
            dap_step_out,
            dap_stack_trace,
            dap_variables,
            dap_stop,
            fs_create_file,
            fs_create_dir,
            fs_rename,
            fs_delete,
            fs_list_quick_files,
            fs_watch_workspace,
            workspace_search,
            workspace_replace,
            session_load,
            session_save,
            annals_overview,
            annals_graph,
            annals_diff,
            annals_diff_pair,
            annals_stage,
            annals_unstage,
            annals_discard,
            annals_commit,
            annals_pull,
            annals_push,
            annals_checkout,
            annals_gh_workflows,
            annals_gh_rerun,
            annals_gh_workflow_defs,
            annals_gh_dispatch,
            annals_gh_run_logs,
            pantheon_snippets,
            pantheon_analyze_source,
            rust_analyze_structure,
            rust_cargo_expand,
            rust_cargo_audit,
            rust_cargo_bench,
            studio_courier_send,
            studio_format_text,
            ai_history_list,
            ai_history_load,
            ai_history_save,
            ai_history_archive_new,
            ai_history_delete,
            ai_history_latest,
            ai_list_providers,
            ai_save_provider,
            ai_reveal_key,
            ai_test_provider,
            ai_resolve_approval,
            ai_byok_send,
            agy_probe,
            agy_set_manual_exe,
            agy_install_cli,
            agy_launch_login,
            agy_acp_send,
            lsp_code_actions,
            rust_explain_error,
            rust_analyze_borrow,
            rust_emit_ir,
            rust_cargo_bloat,
            rust_scan_unused_deps,
            rust_cargo_semver_checks,
            rust_cargo_llvm_cov,
            rust_insta_or_fuzz,
            rust_flamegraph,
            domain_probe_list,
            domain_probe_flash,
            domain_sqlx_migrate,
            domain_sqlite_query,
            domain_render_rustdoc,
            domain_decode_bits,
            domain_repr_c_layout,
            domain_clipboard_read,
            domain_clipboard_write,
            domain_wsl_distros,
            domain_remote_cargo,
            license_get_state,
            license_reveal_key,
            license_activate,
            license_validate_heartbeat,
            license_remove,
            updater_check,
            updater_download_and_install,
            lsp_start_for_file,
            lsp_find_references,
            lsp_rename_symbol,
            lsp_apply_edits,
            rust_breadcrumbs,
            polyglot_run_file,
            pty_spawn_session,
            pty_write_session,
            pty_resize_session,
            pty_kill_session,
            forum_check_outdated,
            workspace_scan_todos,
            domain_docker_status,
            domain_docker_action,
            rust_format_source,
            rust_outline,
            rust_call_graph,
            rust_module_graph,
            git_file_hunks,
            git_line_blame,
            annals_stash_action,
            annals_worktree_list,
            annals_gh_pr_list,
            deep_generate_structs,
            deep_criterion_benches,
            deep_cargo_tree_dups,
            deep_parse_backtrace,
            deep_test_regex,
            deep_parse_tracing,
            deep_inspect_binary,
            deep_build_cargo_doc,
            deep_scaffold_project,
            deep_graphql_query,
            deep_grpcurl
        ])
        .build(tauri::generate_context!())
        .expect("error while building tauri application")
        .run(|app_handle, event| {
            if matches!(event, RunEvent::ExitRequested { .. } | RunEvent::Exit) {
                let state = app_handle.state::<AppState>();
                state.pty.kill();
                tauri::async_runtime::block_on(async {
                    let _ = stop_cargo_process(&state.active_cargo_pid).await;
                    state.lsp.stop().await;
                    state.dap.stop().await;
                });
            }
        });
}
