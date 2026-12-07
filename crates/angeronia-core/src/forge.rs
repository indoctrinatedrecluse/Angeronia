use cargo_metadata::MetadataCommand;
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::process::Stdio;
use std::sync::Arc;
use std::time::Instant;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;
use tokio::sync::Mutex;

/// Supported Cargo actions in The Forge.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CargoAction {
    Check,
    Build,
    Run,
    Test,
    Clippy,
}

impl CargoAction {
    fn as_subcommand(&self) -> &'static str {
        match self {
            CargoAction::Check => "check",
            CargoAction::Build => "build",
            CargoAction::Run => "run",
            CargoAction::Test => "test",
            CargoAction::Clippy => "clippy",
        }
    }
}

/// Metadata summary of an opened Cargo workspace.
#[derive(Debug, Clone, Serialize)]
pub struct CargoWorkspaceInfo {
    pub workspace_root: String,
    pub packages: Vec<String>,
    pub binaries: Vec<String>,
    pub has_cargo_toml: bool,
}

/// Real-time events streamed from The Forge to the UI.
#[derive(Debug, Clone, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ForgeEvent {
    Started {
        command: String,
    },
    Diagnostic {
        level: String,
        message: String,
        file: Option<String>,
        line: Option<u32>,
        column: Option<u32>,
        rendered: Option<String>,
    },
    Stdout {
        line: String,
    },
    Stderr {
        line: String,
    },
    Finished {
        success: bool,
        code: i32,
        duration_ms: u128,
    },
}

/// Inspects a directory using `cargo_metadata` to discover packages and binary targets.
pub fn inspect_cargo_workspace(root: &Path) -> Result<CargoWorkspaceInfo, String> {
    let manifest = root.join("Cargo.toml");
    if !manifest.exists() {
        return Ok(CargoWorkspaceInfo {
            workspace_root: root.to_string_lossy().to_string(),
            packages: Vec::new(),
            binaries: Vec::new(),
            has_cargo_toml: false,
        });
    }

    let metadata = MetadataCommand::new()
        .manifest_path(&manifest)
        .no_deps()
        .exec()
        .map_err(|e| format!("cargo metadata failed: {e}"))?;

    let mut packages = Vec::new();
    let mut binaries = Vec::new();

    for pkg in &metadata.packages {
        packages.push(pkg.name.to_string());
        for target in &pkg.targets {
            if target.kind.contains(&cargo_metadata::TargetKind::Bin) {
                binaries.push(target.name.clone());
            }
        }
    }

    Ok(CargoWorkspaceInfo {
        workspace_root: metadata.workspace_root.to_string(),
        packages,
        binaries,
        has_cargo_toml: true,
    })
}

/// Runs a Cargo command in `root`, streaming structured diagnostics and output.
pub async fn run_cargo_action<F>(
    root: &Path,
    action: CargoAction,
    release: bool,
    bin: Option<String>,
    target: Option<String>,
    active_pid: Arc<Mutex<Option<u32>>>,
    on_event: F,
) -> Result<(), String>
where
    F: Fn(ForgeEvent) + Send + Sync + 'static,
{
    run_cargo_action_with_features(
        root, action, release, bin, target, false, false, None, active_pid, on_event,
    )
    .await
}

#[allow(clippy::too_many_arguments)]
pub async fn run_cargo_action_with_features<F>(
    root: &Path,
    action: CargoAction,
    release: bool,
    bin: Option<String>,
    target: Option<String>,
    all_features: bool,
    no_default_features: bool,
    features: Option<String>,
    active_pid: Arc<Mutex<Option<u32>>>,
    on_event: F,
) -> Result<(), String>
where
    F: Fn(ForgeEvent) + Send + Sync + 'static,
{
    let start = Instant::now();
    let subcmd = action.as_subcommand();

    let mut args = vec![subcmd.to_string()];
    let uses_json = matches!(
        action,
        CargoAction::Check | CargoAction::Build | CargoAction::Clippy | CargoAction::Run
    );
    if uses_json {
        args.push("--message-format=json".to_string());
    }
    if release {
        args.push("--release".to_string());
    }
    if all_features {
        args.push("--all-features".to_string());
    } else {
        if no_default_features {
            args.push("--no-default-features".to_string());
        }
        if let Some(ref f) = features
            && !f.trim().is_empty()
        {
            args.push("--features".to_string());
            args.push(f.trim().to_string());
        }
    }
    if let Some(ref tgt) = target
        && !tgt.is_empty()
        && tgt != "native"
    {
        args.push("--target".to_string());
        args.push(tgt.clone());
    }
    if let Some(ref b) = bin
        && !b.is_empty()
        && matches!(action, CargoAction::Run | CargoAction::Build)
    {
        args.push("--bin".to_string());
        args.push(b.clone());
    }

    let cmd_display = format!("cargo {}", args.join(" "));
    on_event(ForgeEvent::Started {
        command: cmd_display,
    });

    let mut child = Command::new("cargo")
        .args(&args)
        .current_dir(root)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("Failed to spawn cargo: {e}"))?;

    {
        let mut pid_guard = active_pid.lock().await;
        *pid_guard = child.id();
    }

    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    let on_event = Arc::new(on_event);

    let stdout_cb = Arc::clone(&on_event);
    let root_owned = root.to_path_buf();
    let stdout_task = tokio::spawn(async move {
        if let Some(out) = stdout {
            let mut lines = BufReader::new(out).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                if uses_json && let Some(diag) = parse_cargo_json_line(&line, &root_owned) {
                    stdout_cb(diag);
                    continue;
                }
                stdout_cb(ForgeEvent::Stdout { line });
            }
        }
    });

    let stderr_cb = Arc::clone(&on_event);
    let stderr_task = tokio::spawn(async move {
        if let Some(err) = stderr {
            let mut lines = BufReader::new(err).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                stderr_cb(ForgeEvent::Stderr { line });
            }
        }
    });

    let status = child
        .wait()
        .await
        .map_err(|e| format!("Failed waiting for cargo: {e}"))?;

    let _ = stdout_task.await;
    let _ = stderr_task.await;

    {
        let mut pid_guard = active_pid.lock().await;
        *pid_guard = None;
    }

    on_event(ForgeEvent::Finished {
        success: status.success(),
        code: status.code().unwrap_or(-1),
        duration_ms: start.elapsed().as_millis(),
    });

    Ok(())
}

/// Attempts to terminate an active Cargo child process by PID.
pub async fn stop_cargo_process(active_pid: &Arc<Mutex<Option<u32>>>) -> Result<bool, String> {
    let pid = {
        let guard = active_pid.lock().await;
        *guard
    };

    let Some(pid) = pid else {
        return Ok(false);
    };

    #[cfg(windows)]
    {
        let _ = Command::new("taskkill")
            .args(["/PID", &pid.to_string(), "/T", "/F"])
            .output()
            .await;
    }

    #[cfg(not(windows))]
    {
        let _ = Command::new("kill")
            .args(["-TERM", &pid.to_string()])
            .output()
            .await;
    }

    Ok(true)
}

fn parse_cargo_json_line(line: &str, root: &Path) -> Option<ForgeEvent> {
    let val: serde_json::Value = serde_json::from_str(line).ok()?;
    if val.get("reason")?.as_str()? != "compiler-message" {
        return None;
    }

    let msg = val.get("message")?;
    let level = msg.get("level")?.as_str()?.to_string();
    let text = msg.get("message")?.as_str()?.to_string();
    let rendered = msg
        .get("rendered")
        .and_then(|r| r.as_str())
        .map(|s| s.to_string());

    let primary_span = msg.get("spans").and_then(|s| s.as_array()).and_then(|arr| {
        arr.iter()
            .find(|sp| sp.get("is_primary").and_then(|v| v.as_bool()) == Some(true))
            .or_else(|| arr.first())
    });

    let file = primary_span
        .and_then(|sp| sp.get("file_name"))
        .and_then(|f| f.as_str())
        .map(|rel| root.join(rel).to_string_lossy().to_string());
    let line_num = primary_span
        .and_then(|sp| sp.get("line_start"))
        .and_then(|l| l.as_u64())
        .map(|l| l as u32);
    let col_num = primary_span
        .and_then(|sp| sp.get("column_start"))
        .and_then(|c| c.as_u64())
        .map(|c| c as u32);

    Some(ForgeEvent::Diagnostic {
        level,
        message: text,
        file,
        line: line_num,
        column: col_num,
        rendered,
    })
}
