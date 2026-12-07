use crate::logging::{log_event, truncate_bounded};
use serde::Serialize;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, ChildStdin, Command};
use tokio::sync::{Mutex, oneshot};

const LSP_TIMEOUT_SECS: u64 = 5;

#[derive(Debug, Clone, Serialize)]
pub struct LspStatus {
    pub available: bool,
    pub running: bool,
    pub message: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct LspDiagnosticItem {
    pub severity: String,
    pub message: String,
    pub line: u32,
    pub column: u32,
    pub end_line: u32,
    pub end_column: u32,
}

#[derive(Debug, Clone, Serialize)]
pub struct LspCompletionItem {
    pub label: String,
    pub detail: Option<String>,
    pub kind: Option<u64>,
    pub insert_text: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct LspLocation {
    pub path: String,
    pub line: u32,
    pub column: u32,
}

#[derive(Debug, Clone, Serialize)]
pub struct LspInlayHint {
    pub line: u32,
    pub character: u32,
    pub label: String,
    pub kind: Option<u64>,
}

#[derive(Debug, Clone, Serialize, serde::Deserialize)]
pub struct LspTextEdit {
    pub path: String,
    pub start_line: u32,
    pub start_character: u32,
    pub end_line: u32,
    pub end_character: u32,
    pub new_text: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct LspCodeAction {
    pub title: String,
    pub kind: Option<String>,
    pub edits: Vec<LspTextEdit>,
}

#[derive(Debug, Clone, Serialize)]
pub struct LspReferenceItem {
    pub path: String,
    pub line: u32,
    pub column: u32,
    pub preview: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum LspEvent {
    Status(LspStatus),
    Diagnostics {
        path: String,
        diagnostics: Vec<LspDiagnosticItem>,
    },
}

struct ActiveLsp {
    child: Child,
    stdin: Arc<Mutex<ChildStdin>>,
    pending: Arc<Mutex<HashMap<u64, oneshot::Sender<Value>>>>,
    next_id: AtomicU64,
}

/// Manages a `rust-analyzer` child process over stdio JSON-RPC.
pub struct LspManager {
    inner: Arc<Mutex<Option<ActiveLsp>>>,
}

impl Default for LspManager {
    fn default() -> Self {
        Self::new()
    }
}

impl LspManager {
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Mutex::new(None)),
        }
    }

    /// Checks whether `rust-analyzer` is installed on PATH.
    pub async fn probe_availability() -> LspStatus {
        match Command::new("rust-analyzer")
            .arg("--version")
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .output()
            .await
        {
            Ok(out) if out.status.success() => {
                let ver = String::from_utf8_lossy(&out.stdout).trim().to_string();
                LspStatus {
                    available: true,
                    running: false,
                    message: format!("Found {ver}"),
                }
            }
            _ => LspStatus {
                available: false,
                running: false,
                message: "rust-analyzer not found on PATH. Run `rustup component add rust-analyzer` or visit https://rust-analyzer.github.io/".to_string(),
            },
        }
    }

    /// Starts `rust-analyzer` for `root` and streams diagnostics via `on_event`.
    pub async fn start<F>(&self, root: &Path, on_event: F) -> Result<LspStatus, String>
    where
        F: Fn(LspEvent) + Send + Sync + 'static,
    {
        self.start_with_command(root, "rust-analyzer", &[], on_event)
            .await
    }

    /// Starts any stdio JSON-RPC language server (`rust-analyzer`, `zls`, `gopls`, `clangd`, `pyright-langserver`, etc.).
    pub async fn start_with_command<F>(
        &self,
        root: &Path,
        server_cmd: &str,
        server_args: &[&str],
        on_event: F,
    ) -> Result<LspStatus, String>
    where
        F: Fn(LspEvent) + Send + Sync + 'static,
    {
        self.stop().await;

        if server_cmd == "rust-analyzer" {
            let probe = Self::probe_availability().await;
            if !probe.available {
                on_event(LspEvent::Status(probe.clone()));
                return Ok(probe);
            }
        }

        let mut child = match Command::new(server_cmd)
            .args(server_args)
            .current_dir(root)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
        {
            Ok(c) => c,
            Err(e) => {
                let st = LspStatus {
                    available: false,
                    running: false,
                    message: format!("{server_cmd} not available: {e}"),
                };
                on_event(LspEvent::Status(st.clone()));
                return Ok(st);
            }
        };

        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| "Failed to acquire rust-analyzer stdin".to_string())?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| "Failed to acquire rust-analyzer stdout".to_string())?;
        let stderr = child.stderr.take();

        let stdin = Arc::new(Mutex::new(stdin));
        let pending: Arc<Mutex<HashMap<u64, oneshot::Sender<Value>>>> =
            Arc::new(Mutex::new(HashMap::new()));
        let on_event = Arc::new(on_event);

        // Stdout JSON-RPC frame reader
        let pending_reader = Arc::clone(&pending);
        let event_cb = Arc::clone(&on_event);
        tokio::spawn(async move {
            let mut reader = BufReader::new(stdout);
            while let Some(msg) = read_lsp_message(&mut reader).await {
                if let Some(id) = msg.get("id").and_then(|v| v.as_u64()) {
                    let tx = {
                        let mut guard = pending_reader.lock().await;
                        guard.remove(&id)
                    };
                    if let Some(tx) = tx {
                        let _ = tx.send(msg);
                    }
                    continue;
                }

                if msg.get("method").and_then(|m| m.as_str())
                    == Some("textDocument/publishDiagnostics")
                    && let Some(params) = msg.get("params")
                    && let Some(uri) = params.get("uri").and_then(|u| u.as_str())
                {
                    let path = uri_to_path(uri);
                    let diagnostics = parse_diagnostics(params);
                    event_cb(LspEvent::Diagnostics { path, diagnostics });
                }
            }
        });

        // Bounded stderr logger
        if let Some(err) = stderr {
            tokio::spawn(async move {
                let mut lines = BufReader::new(err).lines();
                while let Ok(Some(line)) = lines.next_line().await {
                    if !line.trim().is_empty() {
                        log_event("WARN", "lsp", &truncate_bounded(&line, 512));
                    }
                }
            });
        }

        let active = ActiveLsp {
            child,
            stdin,
            pending,
            next_id: AtomicU64::new(1),
        };

        {
            let mut guard = self.inner.lock().await;
            *guard = Some(active);
        }

        let root_uri = path_to_uri(root);
        let init_params = json!({
            "processId": std::process::id(),
            "rootUri": root_uri,
            "capabilities": {
                "textDocument": {
                    "synchronization": {
                        "didSave": true,
                        "willSave": false,
                        "dynamicRegistration": false
                    },
                    "hover": {
                        "contentFormat": ["markdown", "plaintext"]
                    },
                    "completion": {
                        "completionItem": {
                            "snippetSupport": false
                        }
                    },
                    "inlayHint": {
                        "dynamicRegistration": false
                    },
                    "publishDiagnostics": {
                        "relatedInformation": false
                    }
                }
            }
        });

        let _ = self.send_request("initialize", init_params).await?;
        self.send_notification("initialized", json!({})).await?;

        let ready = LspStatus {
            available: true,
            running: true,
            message: "rust-analyzer active".to_string(),
        };
        on_event(LspEvent::Status(ready.clone()));
        Ok(ready)
    }

    pub async fn did_open(&self, path: &Path, text: &str, version: i32) -> Result<(), String> {
        self.send_notification(
            "textDocument/didOpen",
            json!({
                "textDocument": {
                    "uri": path_to_uri(path),
                    "languageId": "rust",
                    "version": version,
                    "text": text
                }
            }),
        )
        .await
    }

    pub async fn did_change(&self, path: &Path, text: &str, version: i32) -> Result<(), String> {
        self.send_notification(
            "textDocument/didChange",
            json!({
                "textDocument": {
                    "uri": path_to_uri(path),
                    "version": version
                },
                "contentChanges": [{ "text": text }]
            }),
        )
        .await
    }

    pub async fn did_save(&self, path: &Path, text: &str) -> Result<(), String> {
        self.send_notification(
            "textDocument/didSave",
            json!({
                "textDocument": { "uri": path_to_uri(path) },
                "text": text
            }),
        )
        .await
    }

    pub async fn hover(
        &self,
        path: &Path,
        line: u32,
        character: u32,
    ) -> Result<Option<String>, String> {
        let res = self
            .send_request(
                "textDocument/hover",
                json!({
                    "textDocument": { "uri": path_to_uri(path) },
                    "position": { "line": line, "character": character }
                }),
            )
            .await?;

        let Some(contents) = res.get("result").and_then(|r| r.get("contents")) else {
            return Ok(None);
        };

        let text = if let Some(s) = contents.as_str() {
            s.to_string()
        } else if let Some(v) = contents.get("value").and_then(|v| v.as_str()) {
            v.to_string()
        } else if let Some(arr) = contents.as_array() {
            arr.iter()
                .filter_map(|item| {
                    item.as_str()
                        .or_else(|| item.get("value").and_then(|v| v.as_str()))
                })
                .collect::<Vec<_>>()
                .join("\n\n")
        } else {
            String::new()
        };

        if text.trim().is_empty() {
            Ok(None)
        } else {
            Ok(Some(truncate_bounded(&text, 2048)))
        }
    }

    pub async fn completion(
        &self,
        path: &Path,
        line: u32,
        character: u32,
    ) -> Result<Vec<LspCompletionItem>, String> {
        let res = self
            .send_request(
                "textDocument/completion",
                json!({
                    "textDocument": { "uri": path_to_uri(path) },
                    "position": { "line": line, "character": character }
                }),
            )
            .await?;

        let result = match res.get("result") {
            Some(r) if !r.is_null() => r,
            _ => return Ok(Vec::new()),
        };

        let items = result
            .get("items")
            .and_then(|i| i.as_array())
            .or_else(|| result.as_array())
            .cloned()
            .unwrap_or_default();

        Ok(items
            .into_iter()
            .take(40)
            .filter_map(|item| {
                let label = item.get("label")?.as_str()?.to_string();
                let detail = item
                    .get("detail")
                    .and_then(|d| d.as_str())
                    .map(|s| s.to_string());
                let kind = item.get("kind").and_then(|k| k.as_u64());
                let insert_text = item
                    .get("insertText")
                    .and_then(|t| t.as_str())
                    .map(|s| s.to_string());
                Some(LspCompletionItem {
                    label,
                    detail,
                    kind,
                    insert_text,
                })
            })
            .collect())
    }

    pub async fn goto_definition(
        &self,
        path: &Path,
        line: u32,
        character: u32,
    ) -> Result<Option<LspLocation>, String> {
        let res = self
            .send_request(
                "textDocument/definition",
                json!({
                    "textDocument": { "uri": path_to_uri(path) },
                    "position": { "line": line, "character": character }
                }),
            )
            .await?;

        let result = match res.get("result") {
            Some(r) if !r.is_null() => r,
            _ => return Ok(None),
        };

        let first = if let Some(arr) = result.as_array() {
            arr.first()
        } else {
            Some(result)
        };

        let Some(loc) = first else {
            return Ok(None);
        };

        let uri = loc
            .get("uri")
            .or_else(|| loc.get("targetUri"))
            .and_then(|u| u.as_str());
        let range = loc
            .get("range")
            .or_else(|| loc.get("targetSelectionRange"))
            .or_else(|| loc.get("targetRange"));

        if let (Some(uri), Some(range)) = (uri, range) {
            let line = range
                .get("start")
                .and_then(|s| s.get("line"))
                .and_then(|l| l.as_u64())
                .unwrap_or(0) as u32
                + 1;
            let column = range
                .get("start")
                .and_then(|s| s.get("character"))
                .and_then(|c| c.as_u64())
                .unwrap_or(0) as u32
                + 1;
            return Ok(Some(LspLocation {
                path: uri_to_path(uri),
                line,
                column,
            }));
        }

        Ok(None)
    }

    pub async fn inlay_hints(
        &self,
        path: &Path,
        start_line: u32,
        end_line: u32,
    ) -> Result<Vec<LspInlayHint>, String> {
        let res = self
            .send_request(
                "textDocument/inlayHint",
                json!({
                    "textDocument": { "uri": path_to_uri(path) },
                    "range": {
                        "start": { "line": start_line, "character": 0 },
                        "end": { "line": end_line, "character": 0 }
                    }
                }),
            )
            .await?;

        let Some(arr) = res.get("result").and_then(|r| r.as_array()) else {
            return Ok(Vec::new());
        };

        Ok(arr
            .iter()
            .take(150)
            .filter_map(|hint| {
                let pos = hint.get("position")?;
                let line = pos.get("line")?.as_u64()? as u32 + 1;
                let character = pos.get("character")?.as_u64()? as u32;
                let kind = hint.get("kind").and_then(|k| k.as_u64());
                let label = if let Some(s) = hint.get("label").and_then(|l| l.as_str()) {
                    s.to_string()
                } else {
                    let parts = hint.get("label").and_then(|l| l.as_array())?;
                    parts
                        .iter()
                        .filter_map(|p| p.get("value").and_then(|v| v.as_str()))
                        .collect::<Vec<_>>()
                        .join("")
                };
                if label.is_empty() {
                    return None;
                }
                Some(LspInlayHint {
                    line,
                    character,
                    label,
                    kind,
                })
            })
            .collect())
    }

    pub async fn code_actions(
        &self,
        path: &Path,
        start_line: u32,
        start_character: u32,
        end_line: u32,
        end_character: u32,
    ) -> Result<Vec<LspCodeAction>, String> {
        let res = self
            .send_request(
                "textDocument/codeAction",
                json!({
                    "textDocument": { "uri": path_to_uri(path) },
                    "range": {
                        "start": {
                            "line": start_line.saturating_sub(1),
                            "character": start_character
                        },
                        "end": {
                            "line": end_line.saturating_sub(1),
                            "character": end_character
                        }
                    },
                    "context": {
                        "diagnostics": []
                    }
                }),
            )
            .await?;

        let Some(arr) = res.get("result").and_then(|r| r.as_array()) else {
            return Ok(Vec::new());
        };

        let mut actions = Vec::new();
        for item in arr.iter().take(25) {
            let Some(title) = item.get("title").and_then(|t| t.as_str()) else {
                continue;
            };
            let kind = item
                .get("kind")
                .and_then(|k| k.as_str())
                .map(str::to_string);
            let mut edits = Vec::new();

            if let Some(edit_obj) = item.get("edit") {
                if let Some(changes) = edit_obj.get("changes").and_then(|c| c.as_object()) {
                    for (uri, text_edits) in changes {
                        if let Some(arr_edits) = text_edits.as_array() {
                            collect_text_edits(uri, arr_edits, &mut edits);
                        }
                    }
                }
                if let Some(doc_changes) =
                    edit_obj.get("documentChanges").and_then(|d| d.as_array())
                {
                    for dc in doc_changes {
                        if let (Some(uri), Some(arr_edits)) = (
                            dc.get("textDocument")
                                .and_then(|td| td.get("uri"))
                                .and_then(|u| u.as_str()),
                            dc.get("edits").and_then(|e| e.as_array()),
                        ) {
                            collect_text_edits(uri, arr_edits, &mut edits);
                        }
                    }
                }
            }

            if !edits.is_empty() {
                actions.push(LspCodeAction {
                    title: title.to_string(),
                    kind,
                    edits,
                });
            }
        }

        Ok(actions)
    }

    /// Finds all references to the symbol at `(line, character)` (0-based).
    pub async fn find_references(
        &self,
        path: &Path,
        line: u32,
        character: u32,
    ) -> Result<Vec<LspReferenceItem>, String> {
        let res = self
            .send_request(
                "textDocument/references",
                json!({
                    "textDocument": { "uri": path_to_uri(path) },
                    "position": { "line": line, "character": character },
                    "context": { "includeDeclaration": true }
                }),
            )
            .await?;

        let Some(arr) = res.get("result").and_then(|r| r.as_array()) else {
            return Ok(Vec::new());
        };

        let mut out = Vec::new();
        for loc in arr.iter().take(200) {
            let Some(uri) = loc.get("uri").and_then(|u| u.as_str()) else {
                continue;
            };
            let Some(range) = loc.get("range") else {
                continue;
            };
            let ln = range
                .get("start")
                .and_then(|s| s.get("line"))
                .and_then(|l| l.as_u64())
                .unwrap_or(0) as u32
                + 1;
            let col = range
                .get("start")
                .and_then(|s| s.get("character"))
                .and_then(|c| c.as_u64())
                .unwrap_or(0) as u32
                + 1;
            let p = uri_to_path(uri);
            let preview = std::fs::read_to_string(&p)
                .ok()
                .and_then(|txt| {
                    txt.lines()
                        .nth((ln.saturating_sub(1)) as usize)
                        .map(|s| s.trim().to_string())
                })
                .unwrap_or_default();
            out.push(LspReferenceItem {
                path: p,
                line: ln,
                column: col,
                preview,
            });
        }
        Ok(out)
    }

    /// Computes workspace-wide rename edits for the symbol at `(line, character)` (0-based).
    pub async fn rename_symbol(
        &self,
        path: &Path,
        line: u32,
        character: u32,
        new_name: &str,
    ) -> Result<Vec<LspTextEdit>, String> {
        let trimmed = new_name.trim();
        if trimmed.is_empty() {
            return Err("New symbol name cannot be empty.".to_string());
        }
        let res = self
            .send_request(
                "textDocument/rename",
                json!({
                    "textDocument": { "uri": path_to_uri(path) },
                    "position": { "line": line, "character": character },
                    "newName": trimmed
                }),
            )
            .await?;

        if let Some(err) = res
            .get("error")
            .and_then(|e| e.get("message"))
            .and_then(|m| m.as_str())
        {
            return Err(err.to_string());
        }

        let Some(edit_obj) = res.get("result") else {
            return Ok(Vec::new());
        };
        let mut edits = Vec::new();
        if let Some(changes) = edit_obj.get("changes").and_then(|c| c.as_object()) {
            for (uri, arr) in changes {
                if let Some(arr_edits) = arr.as_array() {
                    collect_text_edits(uri, arr_edits, &mut edits);
                }
            }
        }
        if let Some(doc_changes) = edit_obj.get("documentChanges").and_then(|d| d.as_array()) {
            for dc in doc_changes {
                if let (Some(uri), Some(arr_edits)) = (
                    dc.get("textDocument")
                        .and_then(|td| td.get("uri"))
                        .and_then(|u| u.as_str()),
                    dc.get("edits").and_then(|e| e.as_array()),
                ) {
                    collect_text_edits(uri, arr_edits, &mut edits);
                }
            }
        }
        Ok(edits)
    }

    pub async fn stop(&self) {
        let mut guard = self.inner.lock().await;
        if let Some(mut active) = guard.take() {
            let _ = active.child.kill().await;
        }
    }

    async fn send_request(&self, method: &str, params: Value) -> Result<Value, String> {
        let (id, stdin, rx) = {
            let guard = self.inner.lock().await;
            let active = guard
                .as_ref()
                .ok_or_else(|| "rust-analyzer is not running".to_string())?;
            let id = active.next_id.fetch_add(1, Ordering::SeqCst);
            let (tx, rx) = oneshot::channel();
            {
                let mut pending = active.pending.lock().await;
                pending.insert(id, tx);
            }
            (id, Arc::clone(&active.stdin), rx)
        };

        let payload = json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": method,
            "params": params
        });
        if let Err(e) = write_lsp_message(&stdin, &payload).await {
            self.remove_pending(id).await;
            return Err(e);
        }

        match tokio::time::timeout(Duration::from_secs(LSP_TIMEOUT_SECS), rx).await {
            Ok(Ok(val)) => Ok(val),
            Ok(Err(_)) => {
                self.remove_pending(id).await;
                Err("LSP response channel closed".to_string())
            }
            Err(_) => {
                self.remove_pending(id).await;
                Err(format!("LSP request '{method}' timed out"))
            }
        }
    }

    async fn remove_pending(&self, id: u64) {
        let pending_arc = {
            let guard = self.inner.lock().await;
            guard.as_ref().map(|a| Arc::clone(&a.pending))
        };
        if let Some(pending) = pending_arc {
            pending.lock().await.remove(&id);
        }
    }

    async fn send_notification(&self, method: &str, params: Value) -> Result<(), String> {
        let stdin = {
            let guard = self.inner.lock().await;
            let active = guard
                .as_ref()
                .ok_or_else(|| "rust-analyzer is not running".to_string())?;
            Arc::clone(&active.stdin)
        };

        let payload = json!({
            "jsonrpc": "2.0",
            "method": method,
            "params": params
        });
        write_lsp_message(&stdin, &payload).await
    }
}

async fn write_lsp_message(stdin: &Arc<Mutex<ChildStdin>>, payload: &Value) -> Result<(), String> {
    let body = serde_json::to_string(payload).map_err(|e| format!("JSON encode error: {e}"))?;
    let frame = format!("Content-Length: {}\r\n\r\n{}", body.len(), body);
    let mut guard = stdin.lock().await;
    guard
        .write_all(frame.as_bytes())
        .await
        .map_err(|e| format!("Failed writing to rust-analyzer: {e}"))?;
    guard
        .flush()
        .await
        .map_err(|e| format!("Failed flushing rust-analyzer stdin: {e}"))
}

async fn read_lsp_message<R: tokio::io::AsyncRead + Unpin>(
    reader: &mut BufReader<R>,
) -> Option<Value> {
    let mut content_length: usize = 0;
    loop {
        let mut header_line = String::new();
        let bytes = reader.read_line(&mut header_line).await.ok()?;
        if bytes == 0 {
            return None;
        }
        let trimmed = header_line.trim();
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

fn parse_diagnostics(params: &Value) -> Vec<LspDiagnosticItem> {
    let Some(arr) = params.get("diagnostics").and_then(|d| d.as_array()) else {
        return Vec::new();
    };

    arr.iter()
        .take(100)
        .filter_map(|d| {
            let message = d.get("message")?.as_str()?.to_string();
            let sev_num = d.get("severity").and_then(|s| s.as_u64()).unwrap_or(1);
            let severity = match sev_num {
                1 => "error",
                2 => "warning",
                3 => "info",
                _ => "hint",
            }
            .to_string();
            let range = d.get("range")?;
            let start = range.get("start")?;
            let end = range.get("end")?;
            Some(LspDiagnosticItem {
                severity,
                message,
                line: start.get("line").and_then(|v| v.as_u64()).unwrap_or(0) as u32 + 1,
                column: start.get("character").and_then(|v| v.as_u64()).unwrap_or(0) as u32 + 1,
                end_line: end.get("line").and_then(|v| v.as_u64()).unwrap_or(0) as u32 + 1,
                end_column: end.get("character").and_then(|v| v.as_u64()).unwrap_or(0) as u32 + 1,
            })
        })
        .collect()
}

fn path_to_uri(path: &Path) -> String {
    let norm = path.to_string_lossy().replace('\\', "/");
    if norm.starts_with('/') {
        format!("file://{norm}")
    } else {
        format!("file:///{norm}")
    }
}

fn uri_to_path(uri: &str) -> String {
    let stripped = uri
        .strip_prefix("file:///")
        .or_else(|| uri.strip_prefix("file://"))
        .unwrap_or(uri);
    let decoded = percent_decode(stripped);
    #[cfg(windows)]
    {
        PathBuf::from(decoded.replace('/', "\\"))
            .to_string_lossy()
            .to_string()
    }
    #[cfg(not(windows))]
    {
        PathBuf::from(format!("/{decoded}"))
            .to_string_lossy()
            .to_string()
    }
}

fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let (Some(hi), Some(lo)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2]))
        {
            out.push((hi << 4) | lo);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

fn collect_text_edits(uri: &str, arr_edits: &[Value], out: &mut Vec<LspTextEdit>) {
    let path = uri_to_path(uri);
    for te in arr_edits {
        let Some(range) = te.get("range") else {
            continue;
        };
        let Some(new_text) = te.get("newText").and_then(|t| t.as_str()) else {
            continue;
        };
        let start = range.get("start");
        let end = range.get("end");
        let start_line = start
            .and_then(|s| s.get("line"))
            .and_then(|l| l.as_u64())
            .unwrap_or(0) as u32
            + 1;
        let start_character = start
            .and_then(|s| s.get("character"))
            .and_then(|c| c.as_u64())
            .unwrap_or(0) as u32;
        let end_line = end
            .and_then(|e| e.get("line"))
            .and_then(|l| l.as_u64())
            .unwrap_or(0) as u32
            + 1;
        let end_character = end
            .and_then(|e| e.get("character"))
            .and_then(|c| c.as_u64())
            .unwrap_or(0) as u32;
        out.push(LspTextEdit {
            path: path.clone(),
            start_line,
            start_character,
            end_line,
            end_character,
            new_text: new_text.to_string(),
        });
    }
}

/// Applies a batch of LSP workspace `LspTextEdit`s atomically per file in reverse position order.
pub fn apply_workspace_edits(edits: &[LspTextEdit]) -> Result<Vec<String>, String> {
    let mut grouped: HashMap<String, Vec<&LspTextEdit>> = HashMap::new();
    for e in edits {
        grouped.entry(e.path.clone()).or_default().push(e);
    }

    let mut modified_files = Vec::new();
    for (file_path, mut file_edits) in grouped {
        let Ok(content) = std::fs::read_to_string(&file_path) else {
            continue;
        };
        let mut line_starts = vec![0usize];
        for (idx, b) in content.bytes().enumerate() {
            if b == b'\n' {
                line_starts.push(idx + 1);
            }
        }
        let to_byte_offset = |line1: u32, ch: u32| -> usize {
            let l_idx = (line1.saturating_sub(1) as usize).min(line_starts.len().saturating_sub(1));
            let base = line_starts[l_idx];
            let line_slice = &content[base..];
            let mut cur = base;
            for (i, c) in line_slice.chars().enumerate() {
                if i >= ch as usize || c == '\n' {
                    break;
                }
                cur += c.len_utf8();
            }
            cur.min(content.len())
        };

        file_edits.sort_by(|a, b| {
            b.start_line
                .cmp(&a.start_line)
                .then_with(|| b.start_character.cmp(&a.start_character))
        });

        let mut updated = content.clone();
        for e in file_edits {
            let from = to_byte_offset(e.start_line, e.start_character);
            let to = to_byte_offset(e.end_line, e.end_character);
            if from <= to && to <= updated.len() {
                updated.replace_range(from..to, &e.new_text);
            }
        }
        std::fs::write(&file_path, updated)
            .map_err(|err| format!("Failed to write {file_path}: {err}"))?;
        modified_files.push(file_path);
    }

    Ok(modified_files)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_percent_encoded_file_uri() {
        let decoded = percent_decode("d%3A/Projects/My%20App/src/main.rs");
        assert_eq!(decoded, "d:/Projects/My App/src/main.rs");
    }
}
