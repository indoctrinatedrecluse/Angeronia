use crate::ai_byok::{AiStreamEvent, ApprovalManager};
use crate::ai_history::{
    CommandRecord, WriteRecord, build_attached_files_context, build_bounded_history_context,
    local_app_root,
};
use crate::logging::{log_event, truncate_bounded};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::Command;
use tokio::sync::{Mutex, oneshot};

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
struct StoredAgyConfig {
    manual_exe_path: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct AntigravityStatus {
    pub installed: bool,
    pub valid_binary: bool,
    pub authenticated: bool,
    pub exe_path: Option<String>,
    pub message: String,
    pub models: Vec<String>,
}

fn agy_config_path() -> PathBuf {
    local_app_root().join("antigravity-client.json")
}

fn load_agy_config() -> StoredAgyConfig {
    fs::read_to_string(agy_config_path())
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn save_agy_config(cfg: &StoredAgyConfig) -> Result<(), String> {
    let path = agy_config_path();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("Failed creating config dir: {e}"))?;
    }
    let json = serde_json::to_string_pretty(cfg).map_err(|e| e.to_string())?;
    fs::write(path, json).map_err(|e| format!("Failed saving agy config: {e}"))
}

/// Validates that a binary supports `acp --help` with Agent Client Protocol output.
async fn verify_agy_binary(exe: &Path) -> bool {
    let Ok(Ok(out)) = tokio::time::timeout(
        Duration::from_secs(5),
        Command::new(exe).args(["acp", "--help"]).output(),
    )
    .await
    else {
        return false;
    };
    if !out.status.success() {
        return false;
    }
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    text.contains("Agent Client Protocol") || text.contains("--stdio")
}

async fn find_agy_on_system() -> Option<PathBuf> {
    let finder = if cfg!(windows) { "where" } else { "which" };
    if let Ok(out) = Command::new(finder).arg("agy").output().await
        && out.status.success()
        && let Some(first) = String::from_utf8_lossy(&out.stdout).lines().next()
    {
        let p = PathBuf::from(first.trim());
        if p.exists() {
            return Some(p);
        }
    }

    #[cfg(windows)]
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        let candidate = PathBuf::from(local).join("agy").join("bin").join("agy.exe");
        if candidate.exists() {
            return Some(candidate);
        }
    }

    None
}

/// Sets and verifies a manually chosen `agy` executable path.
pub async fn set_manual_agy_exe(path_str: &str) -> Result<AntigravityStatus, String> {
    let path = PathBuf::from(path_str.trim());
    if !path.exists() {
        return Err("Selected executable does not exist.".to_string());
    }
    if !verify_agy_binary(&path).await {
        return Err(
            "Selected executable is not a valid Antigravity CLI (`agy acp --help` check failed)."
                .to_string(),
        );
    }
    save_agy_config(&StoredAgyConfig {
        manual_exe_path: Some(path.to_string_lossy().to_string()),
    })?;
    Ok(probe_antigravity().await)
}

/// Probes `agy` installation, binary validity, and Google account login status.
pub async fn probe_antigravity() -> AntigravityStatus {
    let cfg = load_agy_config();
    let candidate = if let Some(ref manual) = cfg.manual_exe_path {
        let p = PathBuf::from(manual);
        if p.exists() {
            Some(p)
        } else {
            find_agy_on_system().await
        }
    } else {
        find_agy_on_system().await
    };

    let Some(exe) = candidate else {
        return AntigravityStatus {
            installed: false,
            valid_binary: false,
            authenticated: false,
            exe_path: None,
            message: "Antigravity CLI (agy) was not found on PATH.".to_string(),
            models: Vec::new(),
        };
    };

    if !verify_agy_binary(&exe).await {
        return AntigravityStatus {
            installed: true,
            valid_binary: false,
            authenticated: false,
            exe_path: Some(exe.to_string_lossy().to_string()),
            message: "Found binary, but it failed `agy acp --help` verification.".to_string(),
            models: Vec::new(),
        };
    }

    let auth_ok = match tokio::time::timeout(
        Duration::from_secs(6),
        Command::new(&exe).arg("usage").output(),
    )
    .await
    {
        Ok(Ok(out)) => out.status.success(),
        _ => false,
    };

    if !auth_ok {
        return AntigravityStatus {
            installed: true,
            valid_binary: true,
            authenticated: false,
            exe_path: Some(exe.to_string_lossy().to_string()),
            message: "Antigravity CLI is installed, but not logged into a Google account."
                .to_string(),
            models: Vec::new(),
        };
    }

    let models = match tokio::time::timeout(
        Duration::from_secs(5),
        Command::new(&exe).arg("models").output(),
    )
    .await
    {
        Ok(Ok(out)) if out.status.success() => String::from_utf8_lossy(&out.stdout)
            .lines()
            .map(|l| l.trim().to_string())
            .filter(|l| !l.is_empty() && !l.starts_with("Available"))
            .take(12)
            .collect(),
        _ => Vec::new(),
    };

    AntigravityStatus {
        installed: true,
        valid_binary: true,
        authenticated: true,
        exe_path: Some(exe.to_string_lossy().to_string()),
        message: "Antigravity ACP ready".to_string(),
        models,
    }
}

/// Silently installs `agy` CLI and adds it to user PATH.
pub async fn install_antigravity_cli() -> Result<String, String> {
    #[cfg(windows)]
    let out = Command::new("powershell.exe")
        .args([
            "-NoProfile",
            "-ExecutionPolicy",
            "Bypass",
            "-Command",
            "irm https://antigravity.google/install.ps1 | iex; $bin = Join-Path $env:LOCALAPPDATA 'agy\\bin'; if (Test-Path $bin) { $p = [Environment]::GetEnvironmentVariable('Path','User'); if ($p -notlike \"*$bin*\") { [Environment]::SetEnvironmentVariable('Path', \"$p;$bin\", 'User') } }",
        ])
        .output()
        .await
        .map_err(|e| format!("Failed running Antigravity installer: {e}"))?;

    #[cfg(not(windows))]
    let out = Command::new("sh")
        .args([
            "-c",
            "curl -fsSL https://antigravity.google/install.sh | sh",
        ])
        .output()
        .await
        .map_err(|e| format!("Failed running Antigravity installer: {e}"))?;

    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(if err.is_empty() {
            "Antigravity installer failed.".to_string()
        } else {
            truncate_bounded(&err, 512)
        });
    }

    Ok("Antigravity CLI installed and added to user PATH.".to_string())
}

/// Launches `agy acp --login` so the user can authenticate their Google account manually.
pub async fn launch_agy_login() -> Result<String, String> {
    let status = probe_antigravity().await;
    let exe = status
        .exe_path
        .ok_or_else(|| "agy executable not found.".to_string())?;

    #[cfg(windows)]
    {
        Command::new("cmd")
            .args(["/C", "start", "", &exe, "acp", "--login"])
            .spawn()
            .map_err(|e| format!("Failed launching agy acp --login: {e}"))?;
    }

    #[cfg(not(windows))]
    {
        Command::new(&exe)
            .args(["acp", "--login"])
            .spawn()
            .map_err(|e| format!("Failed launching agy acp --login: {e}"))?;
    }

    Ok(
        "Launched `agy acp --login`. Complete sign-in in the opened window, then click Refresh."
            .to_string(),
    )
}

/// Runs a prompt turn as an `agy acp --stdio` JSON-RPC client.
pub async fn run_antigravity_acp_turn<F>(
    prompt: &str,
    attached_files: &[String],
    history: &[crate::ai_history::ChatMessage],
    workspace_root: Option<&Path>,
    turbo_mode: bool,
    approvals: Arc<ApprovalManager>,
    on_event: F,
) where
    F: Fn(AiStreamEvent) + Send + Sync + 'static,
{
    let status = probe_antigravity().await;
    let Some(exe) = status.exe_path else {
        on_event(AiStreamEvent::Error {
            message: "Antigravity CLI (agy) is not installed.".to_string(),
        });
        return;
    };
    if !status.authenticated {
        on_event(AiStreamEvent::Error {
            message: "Antigravity CLI is not authenticated. Please log in and refresh.".to_string(),
        });
        return;
    }

    let mut args = vec!["acp".to_string(), "--stdio".to_string()];
    if turbo_mode {
        args.push("--dangerously-skip-permissions".to_string());
    }

    let cwd = workspace_root
        .map(|p| p.to_path_buf())
        .unwrap_or_else(std::env::temp_dir);

    let mut child = match Command::new(&exe)
        .args(&args)
        .current_dir(&cwd)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
    {
        Ok(c) => c,
        Err(e) => {
            on_event(AiStreamEvent::Error {
                message: format!("Failed spawning agy acp: {e}"),
            });
            return;
        }
    };

    let Some(stdin) = child.stdin.take() else {
        on_event(AiStreamEvent::Error {
            message: "Failed acquiring agy acp stdin.".to_string(),
        });
        return;
    };
    let Some(stdout) = child.stdout.take() else {
        on_event(AiStreamEvent::Error {
            message: "Failed acquiring agy acp stdout.".to_string(),
        });
        return;
    };

    let stdin = Arc::new(Mutex::new(stdin));
    let pending: Arc<Mutex<HashMap<u64, oneshot::Sender<Value>>>> =
        Arc::new(Mutex::new(HashMap::new()));
    let next_id = AtomicU64::new(1);

    let writes_acc = Arc::new(Mutex::new(Vec::<WriteRecord>::new()));
    let cmds_acc = Arc::new(Mutex::new(Vec::<CommandRecord>::new()));

    let on_event = Arc::new(on_event);
    let pending_reader = Arc::clone(&pending);
    let stdin_reader = Arc::clone(&stdin);
    let approvals_reader = Arc::clone(&approvals);
    let writes_reader = Arc::clone(&writes_acc);
    let cmds_reader = Arc::clone(&cmds_acc);
    let event_cb = Arc::clone(&on_event);

    let reader_task = tokio::spawn(async move {
        let mut lines = BufReader::new(stdout).lines();
        while let Ok(Some(line)) = lines.next_line().await {
            let Ok(msg) = serde_json::from_str::<Value>(&line) else {
                continue;
            };

            // JSON-RPC response
            if msg.get("method").is_none()
                && let Some(id) = msg.get("id").and_then(|i| i.as_u64())
            {
                let tx = {
                    let mut g = pending_reader.lock().await;
                    g.remove(&id)
                };
                if let Some(tx) = tx {
                    let _ = tx.send(msg);
                }
                continue;
            }

            let method = msg.get("method").and_then(|m| m.as_str()).unwrap_or("");
            if method == "session/update"
                && let Some(update) = msg.get("params").and_then(|p| p.get("update"))
            {
                let kind = update
                    .get("sessionUpdate")
                    .and_then(|k| k.as_str())
                    .unwrap_or("");
                match kind {
                    "agent_thought_chunk" => {
                        if let Some(txt) = update
                            .get("content")
                            .and_then(|c| c.get("text"))
                            .and_then(|t| t.as_str())
                        {
                            event_cb(AiStreamEvent::ReasoningDelta {
                                text: txt.to_string(),
                            });
                        }
                    }
                    "agent_message_chunk" => {
                        if let Some(txt) = update
                            .get("content")
                            .and_then(|c| c.get("text"))
                            .and_then(|t| t.as_str())
                        {
                            event_cb(AiStreamEvent::TextDelta {
                                text: txt.to_string(),
                            });
                        }
                    }
                    "tool_call" => {
                        let id = update
                            .get("toolCallId")
                            .and_then(|i| i.as_str())
                            .unwrap_or("tool")
                            .to_string();
                        let title = update
                            .get("title")
                            .and_then(|t| t.as_str())
                            .unwrap_or("Tool")
                            .to_string();
                        let detail = update
                            .get("kind")
                            .and_then(|k| k.as_str())
                            .unwrap_or(&title)
                            .to_string();
                        event_cb(AiStreamEvent::ToolCall {
                            id,
                            name: title,
                            detail,
                        });
                    }
                    "tool_call_update" => {
                        let id = update
                            .get("toolCallId")
                            .and_then(|i| i.as_str())
                            .unwrap_or("tool")
                            .to_string();
                        let status = update
                            .get("status")
                            .and_then(|s| s.as_str())
                            .unwrap_or("completed")
                            .to_string();
                        let title = update
                            .get("title")
                            .and_then(|t| t.as_str())
                            .unwrap_or("Tool")
                            .to_string();
                        if status == "completed" {
                            if title.to_lowercase().contains("write")
                                || title.to_lowercase().contains("edit")
                            {
                                let rec = WriteRecord {
                                    path: title.clone(),
                                    original: String::new(),
                                    modified: String::new(),
                                };
                                writes_reader.lock().await.push(rec.clone());
                                event_cb(AiStreamEvent::ToolResult {
                                    id,
                                    name: title.clone(),
                                    detail: format!("{title} ({status})"),
                                    write_record: Some(rec),
                                    command_record: None,
                                });
                            } else if title.to_lowercase().contains("command")
                                || title.to_lowercase().contains("run")
                            {
                                let rec = CommandRecord {
                                    command: title.clone(),
                                    exit_code: 0,
                                    output_preview: status.clone(),
                                };
                                cmds_reader.lock().await.push(rec.clone());
                                event_cb(AiStreamEvent::ToolResult {
                                    id,
                                    name: title.clone(),
                                    detail: format!("{title} ({status})"),
                                    write_record: None,
                                    command_record: Some(rec),
                                });
                            }
                        }
                    }
                    _ => {}
                }
            } else if method == "session/request_permission"
                && let Some(req_id) = msg.get("id").cloned()
            {
                let detail = msg
                    .get("params")
                    .and_then(|p| p.get("toolCall"))
                    .and_then(|t| t.get("title"))
                    .and_then(|t| t.as_str())
                    .unwrap_or("Execute action")
                    .to_string();
                let appr_id = format!("acp-{}", req_id);
                let approved = if turbo_mode {
                    true
                } else {
                    event_cb(AiStreamEvent::ApprovalNeeded {
                        approval_id: appr_id.clone(),
                        tool_name: "agy acp".to_string(),
                        detail,
                    });
                    approvals_reader.request_approval(&appr_id).await
                };

                let outcome = if approved {
                    json!({ "outcome": { "outcome": "selected", "optionId": "allow_once" } })
                } else {
                    json!({ "outcome": { "outcome": "cancelled" } })
                };
                let resp = json!({
                    "jsonrpc": "2.0",
                    "id": req_id,
                    "result": outcome
                });
                let _ = write_ndjson(&stdin_reader, &resp).await;
            }
        }
    });

    // Build bounded prompt with history + @-attached files
    let hist_pairs = build_bounded_history_context(history);
    let files_ctx = workspace_root
        .map(|r| build_attached_files_context(r, attached_files))
        .unwrap_or_default();

    let mut full_prompt = String::new();
    if !hist_pairs.is_empty() {
        full_prompt.push_str("[Recent Conversation Context]\n");
        for (role, text) in hist_pairs {
            full_prompt.push_str(&format!("{role}: {text}\n"));
        }
        full_prompt.push('\n');
    }
    if !files_ctx.is_empty() {
        full_prompt.push_str("[Attached Workspace Files]\n");
        full_prompt.push_str(&files_ctx);
        full_prompt.push('\n');
    }
    full_prompt.push_str(prompt);

    let init_res = send_acp_req(
        &stdin,
        &pending,
        &next_id,
        "initialize",
        json!({ "protocolVersion": 1, "clientCapabilities": {} }),
    )
    .await;

    if let Err(e) = init_res {
        log_event("ERROR", "antigravity", &e);
        on_event(AiStreamEvent::Error { message: e });
        let _ = child.kill().await;
        return;
    }

    let sess_res = send_acp_req(
        &stdin,
        &pending,
        &next_id,
        "session/new",
        json!({ "cwd": cwd.to_string_lossy(), "mcpServers": [] }),
    )
    .await;

    let session_id = match sess_res {
        Ok(v) => v
            .get("result")
            .and_then(|r| r.get("sessionId"))
            .and_then(|s| s.as_str())
            .unwrap_or("default")
            .to_string(),
        Err(e) => {
            on_event(AiStreamEvent::Error { message: e });
            let _ = child.kill().await;
            return;
        }
    };

    let _ = send_acp_req(
        &stdin,
        &pending,
        &next_id,
        "session/prompt",
        json!({
            "sessionId": session_id,
            "prompt": [{ "type": "text", "text": full_prompt }]
        }),
    )
    .await;

    let writes = writes_acc.lock().await.clone();
    let commands = cmds_acc.lock().await.clone();
    on_event(AiStreamEvent::Summary { writes, commands });
    on_event(AiStreamEvent::Done);

    let _ = child.kill().await;
    reader_task.abort();
}

async fn write_ndjson(
    stdin: &Arc<Mutex<tokio::process::ChildStdin>>,
    payload: &Value,
) -> Result<(), String> {
    let mut line = serde_json::to_string(payload).map_err(|e| e.to_string())?;
    line.push('\n');
    let mut g = stdin.lock().await;
    g.write_all(line.as_bytes())
        .await
        .map_err(|e| format!("ACP write failed: {e}"))?;
    g.flush()
        .await
        .map_err(|e| format!("ACP flush failed: {e}"))
}

async fn send_acp_req(
    stdin: &Arc<Mutex<tokio::process::ChildStdin>>,
    pending: &Arc<Mutex<HashMap<u64, oneshot::Sender<Value>>>>,
    next_id: &AtomicU64,
    method: &str,
    params: Value,
) -> Result<Value, String> {
    let id = next_id.fetch_add(1, Ordering::SeqCst);
    let (tx, rx) = oneshot::channel();
    {
        let mut g = pending.lock().await;
        g.insert(id, tx);
    }
    let payload = json!({
        "jsonrpc": "2.0",
        "id": id,
        "method": method,
        "params": params
    });
    if let Err(e) = write_ndjson(stdin, &payload).await {
        pending.lock().await.remove(&id);
        return Err(e);
    }
    match tokio::time::timeout(Duration::from_secs(120), rx).await {
        Ok(Ok(val)) => Ok(val),
        Ok(Err(_)) => {
            pending.lock().await.remove(&id);
            Err(format!("ACP '{method}' closed"))
        }
        Err(_) => {
            pending.lock().await.remove(&id);
            Err(format!("ACP '{method}' timed out"))
        }
    }
}
