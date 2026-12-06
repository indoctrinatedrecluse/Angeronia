use crate::logging::{log_event, truncate_bounded};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::Path;
use std::process::Stdio;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, ChildStdin, Command};
use tokio::sync::{Mutex, oneshot};

const DAP_TIMEOUT_SECS: u64 = 8;

#[derive(Debug, Clone, Serialize)]
pub struct DapStatus {
    pub available: bool,
    pub adapter: Option<String>,
    pub running: bool,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BreakpointSpec {
    pub file: String,
    pub line: u32,
}

#[derive(Debug, Clone, Serialize)]
pub struct StackFrameItem {
    pub id: u64,
    pub name: String,
    pub file: Option<String>,
    pub line: u32,
}

#[derive(Debug, Clone, Serialize)]
pub struct VariableItem {
    pub name: String,
    pub value: String,
    pub var_type: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum DapEvent {
    Status(DapStatus),
    Stopped { reason: String, thread_id: u64 },
    Output { category: String, output: String },
    Terminated,
}

struct ActiveDap {
    child: Child,
    stdin: Arc<Mutex<ChildStdin>>,
    pending: Arc<Mutex<HashMap<u64, oneshot::Sender<Value>>>>,
    next_seq: AtomicU64,
}

/// Debug Adapter Protocol (DAP) manager supporting `lldb-dap` and `codelldb`.
pub struct DapManager {
    inner: Arc<Mutex<Option<ActiveDap>>>,
}

impl Default for DapManager {
    fn default() -> Self {
        Self::new()
    }
}

impl DapManager {
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Mutex::new(None)),
        }
    }

    /// Probes for an installed DAP adapter (`lldb-dap` or `codelldb`).
    pub async fn probe_adapter() -> DapStatus {
        for candidate in ["lldb-dap", "codelldb"] {
            if let Ok(out) = Command::new(candidate)
                .arg("--version")
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .output()
                .await
                && out.status.success()
            {
                return DapStatus {
                    available: true,
                    adapter: Some(candidate.to_string()),
                    running: false,
                    message: format!("Found {candidate}"),
                };
            }
        }
        DapStatus {
            available: false,
            adapter: None,
            running: false,
            message: "No DAP adapter (lldb-dap or codelldb) found on PATH. Install LLVM/LLDB or CodeLLDB.".to_string(),
        }
    }

    /// Launches a compiled binary under the detected DAP adapter.
    pub async fn launch<F>(
        &self,
        program: &Path,
        cwd: &Path,
        breakpoints: &[BreakpointSpec],
        on_event: F,
    ) -> Result<DapStatus, String>
    where
        F: Fn(DapEvent) + Send + Sync + 'static,
    {
        self.stop().await;

        let probe = Self::probe_adapter().await;
        let Some(adapter) = probe.adapter.clone() else {
            on_event(DapEvent::Status(probe.clone()));
            return Ok(probe);
        };

        if !program.exists() {
            return Err(format!("Target binary not found: {}", program.display()));
        }

        let mut child = Command::new(&adapter)
            .current_dir(cwd)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("Failed to spawn {adapter}: {e}"))?;

        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| "Failed to acquire DAP stdin".to_string())?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| "Failed to acquire DAP stdout".to_string())?;
        let stderr = child.stderr.take();

        let stdin = Arc::new(Mutex::new(stdin));
        let pending: Arc<Mutex<HashMap<u64, oneshot::Sender<Value>>>> =
            Arc::new(Mutex::new(HashMap::new()));
        let on_event = Arc::new(on_event);

        let pending_reader = Arc::clone(&pending);
        let event_cb = Arc::clone(&on_event);
        tokio::spawn(async move {
            let mut reader = BufReader::new(stdout);
            while let Some(msg) = read_dap_frame(&mut reader).await {
                let msg_type = msg.get("type").and_then(|t| t.as_str()).unwrap_or("");
                if msg_type == "response"
                    && let Some(req_seq) = msg.get("request_seq").and_then(|v| v.as_u64())
                {
                    let tx = {
                        let mut guard = pending_reader.lock().await;
                        guard.remove(&req_seq)
                    };
                    if let Some(tx) = tx {
                        let _ = tx.send(msg);
                    }
                    continue;
                }

                if msg_type == "event" {
                    let ev_name = msg.get("event").and_then(|e| e.as_str()).unwrap_or("");
                    let body = msg.get("body");
                    match ev_name {
                        "stopped" => {
                            let reason = body
                                .and_then(|b| b.get("reason"))
                                .and_then(|r| r.as_str())
                                .unwrap_or("breakpoint")
                                .to_string();
                            let thread_id = body
                                .and_then(|b| b.get("threadId"))
                                .and_then(|t| t.as_u64())
                                .unwrap_or(1);
                            event_cb(DapEvent::Stopped { reason, thread_id });
                        }
                        "output" => {
                            let category = body
                                .and_then(|b| b.get("category"))
                                .and_then(|c| c.as_str())
                                .unwrap_or("console")
                                .to_string();
                            let output = body
                                .and_then(|b| b.get("output"))
                                .and_then(|o| o.as_str())
                                .unwrap_or("")
                                .to_string();
                            event_cb(DapEvent::Output {
                                category,
                                output: truncate_bounded(&output, 2048),
                            });
                        }
                        "terminated" | "exited" => {
                            event_cb(DapEvent::Terminated);
                        }
                        _ => {}
                    }
                }
            }
        });

        if let Some(err) = stderr {
            tokio::spawn(async move {
                let mut lines = BufReader::new(err).lines();
                while let Ok(Some(line)) = lines.next_line().await {
                    if !line.trim().is_empty() {
                        log_event("WARN", "dap", &truncate_bounded(&line, 512));
                    }
                }
            });
        }

        {
            let mut guard = self.inner.lock().await;
            *guard = Some(ActiveDap {
                child,
                stdin,
                pending,
                next_seq: AtomicU64::new(1),
            });
        }

        self.send_request(
            "initialize",
            json!({
                "clientID": "angeronia",
                "adapterID": adapter,
                "linesStartAt1": true,
                "columnsStartAt1": true,
                "pathFormat": "path"
            }),
        )
        .await?;

        self.send_request(
            "launch",
            json!({
                "program": program.to_string_lossy(),
                "cwd": cwd.to_string_lossy(),
                "stopOnEntry": false
            }),
        )
        .await?;

        // Group and set breakpoints by file
        let mut by_file: HashMap<String, Vec<Value>> = HashMap::new();
        for bp in breakpoints {
            by_file
                .entry(bp.file.clone())
                .or_default()
                .push(json!({ "line": bp.line }));
        }
        for (file, bps) in by_file {
            let _ = self
                .send_request(
                    "setBreakpoints",
                    json!({
                        "source": { "path": file },
                        "breakpoints": bps
                    }),
                )
                .await;
        }

        let _ = self.send_request("configurationDone", json!({})).await;

        let running_status = DapStatus {
            available: true,
            adapter: Some(adapter.clone()),
            running: true,
            message: format!("Debugging with {adapter}"),
        };
        on_event(DapEvent::Status(running_status.clone()));
        Ok(running_status)
    }

    pub async fn continue_exec(&self, thread_id: u64) -> Result<(), String> {
        self.send_request("continue", json!({ "threadId": thread_id }))
            .await
            .map(|_| ())
    }

    pub async fn step_over(&self, thread_id: u64) -> Result<(), String> {
        self.send_request("next", json!({ "threadId": thread_id }))
            .await
            .map(|_| ())
    }

    pub async fn step_into(&self, thread_id: u64) -> Result<(), String> {
        self.send_request("stepIn", json!({ "threadId": thread_id }))
            .await
            .map(|_| ())
    }

    pub async fn step_out(&self, thread_id: u64) -> Result<(), String> {
        self.send_request("stepOut", json!({ "threadId": thread_id }))
            .await
            .map(|_| ())
    }

    pub async fn stack_trace(&self, thread_id: u64) -> Result<Vec<StackFrameItem>, String> {
        let res = self
            .send_request(
                "stackTrace",
                json!({ "threadId": thread_id, "startFrame": 0, "levels": 25 }),
            )
            .await?;

        let frames = res
            .get("body")
            .and_then(|b| b.get("stackFrames"))
            .and_then(|f| f.as_array())
            .cloned()
            .unwrap_or_default();

        Ok(frames
            .into_iter()
            .filter_map(|f| {
                let id = f.get("id")?.as_u64()?;
                let name = f.get("name")?.as_str()?.to_string();
                let file = f
                    .get("source")
                    .and_then(|s| s.get("path"))
                    .and_then(|p| p.as_str())
                    .map(|s| s.to_string());
                let line = f.get("line").and_then(|l| l.as_u64()).unwrap_or(1) as u32;
                Some(StackFrameItem {
                    id,
                    name,
                    file,
                    line,
                })
            })
            .collect())
    }

    pub async fn variables_for_frame(&self, frame_id: u64) -> Result<Vec<VariableItem>, String> {
        let scopes_res = self
            .send_request("scopes", json!({ "frameId": frame_id }))
            .await?;

        let first_ref = scopes_res
            .get("body")
            .and_then(|b| b.get("scopes"))
            .and_then(|s| s.as_array())
            .and_then(|arr| arr.first())
            .and_then(|sc| sc.get("variablesReference"))
            .and_then(|r| r.as_u64())
            .unwrap_or(0);

        if first_ref == 0 {
            return Ok(Vec::new());
        }

        let vars_res = self
            .send_request("variables", json!({ "variablesReference": first_ref }))
            .await?;

        let vars = vars_res
            .get("body")
            .and_then(|b| b.get("variables"))
            .and_then(|v| v.as_array())
            .cloned()
            .unwrap_or_default();

        Ok(vars
            .into_iter()
            .take(50)
            .filter_map(|v| {
                let name = v.get("name")?.as_str()?.to_string();
                let value = v.get("value")?.as_str()?.to_string();
                let var_type = v
                    .get("type")
                    .and_then(|t| t.as_str())
                    .map(|s| s.to_string());
                Some(VariableItem {
                    name,
                    value: truncate_bounded(&value, 256),
                    var_type,
                })
            })
            .collect())
    }

    pub async fn stop(&self) {
        let mut guard = self.inner.lock().await;
        if let Some(mut active) = guard.take() {
            let _ = active.child.kill().await;
        }
    }

    async fn send_request(&self, command: &str, arguments: Value) -> Result<Value, String> {
        let (seq, stdin, rx) = {
            let guard = self.inner.lock().await;
            let active = guard
                .as_ref()
                .ok_or_else(|| "No active DAP debug session".to_string())?;
            let seq = active.next_seq.fetch_add(1, Ordering::SeqCst);
            let (tx, rx) = oneshot::channel();
            {
                let mut pending = active.pending.lock().await;
                pending.insert(seq, tx);
            }
            (seq, Arc::clone(&active.stdin), rx)
        };

        let payload = json!({
            "seq": seq,
            "type": "request",
            "command": command,
            "arguments": arguments
        });

        if let Err(e) = write_dap_frame(&stdin, &payload).await {
            self.remove_pending(seq).await;
            return Err(e);
        }

        match tokio::time::timeout(Duration::from_secs(DAP_TIMEOUT_SECS), rx).await {
            Ok(Ok(val)) => Ok(val),
            Ok(Err(_)) => {
                self.remove_pending(seq).await;
                Err("DAP response channel closed".to_string())
            }
            Err(_) => {
                self.remove_pending(seq).await;
                Err(format!("DAP request '{command}' timed out"))
            }
        }
    }

    async fn remove_pending(&self, seq: u64) {
        let pending_arc = {
            let guard = self.inner.lock().await;
            guard.as_ref().map(|a| Arc::clone(&a.pending))
        };
        if let Some(pending) = pending_arc {
            pending.lock().await.remove(&seq);
        }
    }
}

async fn write_dap_frame(stdin: &Arc<Mutex<ChildStdin>>, payload: &Value) -> Result<(), String> {
    let body = serde_json::to_string(payload).map_err(|e| format!("DAP JSON error: {e}"))?;
    let frame = format!("Content-Length: {}\r\n\r\n{}", body.len(), body);
    let mut guard = stdin.lock().await;
    guard
        .write_all(frame.as_bytes())
        .await
        .map_err(|e| format!("Failed writing to DAP adapter: {e}"))?;
    guard
        .flush()
        .await
        .map_err(|e| format!("Failed flushing DAP stdin: {e}"))
}

async fn read_dap_frame<R: tokio::io::AsyncRead + Unpin>(
    reader: &mut BufReader<R>,
) -> Option<Value> {
    let mut content_length: usize = 0;
    loop {
        let mut header = String::new();
        let bytes = reader.read_line(&mut header).await.ok()?;
        if bytes == 0 {
            return None;
        }
        let trimmed = header.trim();
        if trimmed.is_empty() {
            break;
        }
        if let Some(len_str) = trimmed.strip_prefix("Content-Length:") {
            content_length = len_str.trim().parse().unwrap_or(0);
        }
    }

    if content_length == 0 || content_length > 16 * 1024 * 1024 {
        return None;
    }

    let mut buf = vec![0u8; content_length];
    reader.read_exact(&mut buf).await.ok()?;
    serde_json::from_slice(&buf).ok()
}
