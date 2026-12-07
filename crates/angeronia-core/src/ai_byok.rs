use crate::ai_history::{
    CommandRecord, WriteRecord, build_attached_files_context, build_bounded_history_context,
    local_app_root,
};
use crate::logging::{log_event, truncate_bounded};
use keyring::Entry;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;
use tokio::process::Command;
use tokio::sync::{Mutex, oneshot};

const KEYRING_SERVICE: &str = "angeronia-ide";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelOption {
    pub id: String,
    pub label: String,
    pub dynamic: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct ProviderConfigView {
    pub id: String,
    pub name: String,
    pub default_endpoint: String,
    pub custom_endpoint: Option<String>,
    pub has_key: bool,
    pub requires_key: bool,
    pub models: Vec<ModelOption>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
struct StoredProvidersFile {
    custom_endpoints: HashMap<String, String>,
    dynamic_models: HashMap<String, Vec<ModelOption>>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ConnectionTestResult {
    pub ok: bool,
    pub message: String,
    pub dynamic_models: Vec<ModelOption>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum AiStreamEvent {
    ReasoningDelta {
        text: String,
    },
    TextDelta {
        text: String,
    },
    ToolCall {
        id: String,
        name: String,
        detail: String,
    },
    ApprovalNeeded {
        approval_id: String,
        tool_name: String,
        detail: String,
    },
    ToolResult {
        id: String,
        name: String,
        detail: String,
        write_record: Option<WriteRecord>,
        command_record: Option<CommandRecord>,
    },
    Summary {
        writes: Vec<WriteRecord>,
        commands: Vec<CommandRecord>,
    },
    Done,
    Error {
        message: String,
    },
}

/// Manages pending tool/command approvals between Rust tool loops and the SolidJS UI.
pub struct ApprovalManager {
    pending: Arc<Mutex<HashMap<String, oneshot::Sender<bool>>>>,
}

impl Default for ApprovalManager {
    fn default() -> Self {
        Self::new()
    }
}

impl ApprovalManager {
    pub fn new() -> Self {
        Self {
            pending: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    pub async fn request_approval(&self, approval_id: &str) -> bool {
        let (tx, rx) = oneshot::channel();
        {
            let mut guard = self.pending.lock().await;
            guard.insert(approval_id.to_string(), tx);
        }
        match tokio::time::timeout(Duration::from_secs(120), rx).await {
            Ok(Ok(approved)) => approved,
            _ => {
                let mut guard = self.pending.lock().await;
                guard.remove(approval_id);
                false
            }
        }
    }

    pub async fn resolve(&self, approval_id: &str, approved: bool) -> bool {
        let tx = {
            let mut guard = self.pending.lock().await;
            guard.remove(approval_id)
        };
        if let Some(tx) = tx {
            let _ = tx.send(approved);
            true
        } else {
            false
        }
    }
}

struct ProviderMeta {
    id: &'static str,
    name: &'static str,
    default_endpoint: &'static str,
    requires_key: bool,
    builtin_models: &'static [(&'static str, &'static str)],
}

const PROVIDERS: &[ProviderMeta] = &[
    ProviderMeta {
        id: "gemini",
        name: "Google Gemini (AI Studio)",
        default_endpoint: "https://generativelanguage.googleapis.com/v1beta",
        requires_key: true,
        builtin_models: &[
            ("gemini-2.5-pro", "Gemini 2.5 Pro"),
            ("gemini-2.5-flash", "Gemini 2.5 Flash"),
        ],
    },
    ProviderMeta {
        id: "openai",
        name: "OpenAI & Compatible",
        default_endpoint: "https://api.openai.com/v1",
        requires_key: true,
        builtin_models: &[
            ("gpt-4.1", "GPT-4.1"),
            ("gpt-4o", "GPT-4o"),
            ("o3-mini", "o3-mini"),
        ],
    },
    ProviderMeta {
        id: "anthropic",
        name: "Anthropic Claude",
        default_endpoint: "https://api.anthropic.com/v1",
        requires_key: true,
        builtin_models: &[
            ("claude-sonnet-4-20250514", "Claude Sonnet 4"),
            ("claude-3-7-sonnet-20250219", "Claude 3.7 Sonnet"),
            ("claude-3-5-haiku-20241022", "Claude 3.5 Haiku"),
        ],
    },
    ProviderMeta {
        id: "deepseek",
        name: "DeepSeek",
        default_endpoint: "https://api.deepseek.com/v1",
        requires_key: true,
        builtin_models: &[
            ("deepseek-chat", "DeepSeek V3 Chat"),
            ("deepseek-reasoner", "DeepSeek R1 Reasoner"),
        ],
    },
    ProviderMeta {
        id: "openrouter",
        name: "OpenRouter & Compatible",
        default_endpoint: "https://openrouter.ai/api/v1",
        requires_key: true,
        builtin_models: &[
            ("anthropic/claude-sonnet-4", "Claude Sonnet 4 (OR)"),
            ("google/gemini-2.5-pro", "Gemini 2.5 Pro (OR)"),
            ("deepseek/deepseek-r1", "DeepSeek R1 (OR)"),
        ],
    },
    ProviderMeta {
        id: "ollama",
        name: "Ollama (Local)",
        default_endpoint: "http://localhost:11434/v1",
        requires_key: false,
        builtin_models: &[
            ("qwen2.5-coder:14b", "Qwen 2.5 Coder 14B"),
            ("deepseek-r1:14b", "DeepSeek R1 14B"),
            ("llama3.3", "Llama 3.3"),
        ],
    },
];

fn providers_file_path() -> PathBuf {
    local_app_root().join("ai-providers.json")
}

fn load_stored_providers() -> StoredProvidersFile {
    let Ok(raw) = fs::read_to_string(providers_file_path()) else {
        return StoredProvidersFile::default();
    };
    serde_json::from_str(&raw).unwrap_or_default()
}

fn save_stored_providers(data: &StoredProvidersFile) -> Result<(), String> {
    let path = providers_file_path();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("Failed creating config dir: {e}"))?;
    }
    let json = serde_json::to_string_pretty(data)
        .map_err(|e| format!("Failed serializing provider config: {e}"))?;
    fs::write(path, json).map_err(|e| format!("Failed saving provider config: {e}"))
}

fn keyring_get(provider: &str) -> Option<String> {
    let entry = Entry::new(KEYRING_SERVICE, provider).ok()?;
    entry.get_password().ok().filter(|s| !s.trim().is_empty())
}

fn keyring_set(provider: &str, key: &str) -> Result<(), String> {
    let entry = Entry::new(KEYRING_SERVICE, provider).map_err(|e| format!("Keyring error: {e}"))?;
    if key.trim().is_empty() {
        let _ = entry.delete_credential();
        Ok(())
    } else {
        entry
            .set_password(key.trim())
            .map_err(|e| format!("Failed storing API key in OS keyring: {e}"))
    }
}

pub fn list_provider_configs() -> Vec<ProviderConfigView> {
    let stored = load_stored_providers();
    PROVIDERS
        .iter()
        .map(|p| {
            let mut models: Vec<ModelOption> = p
                .builtin_models
                .iter()
                .map(|(id, label)| ModelOption {
                    id: (*id).to_string(),
                    label: (*label).to_string(),
                    dynamic: false,
                })
                .collect();

            if let Some(dyn_list) = stored.dynamic_models.get(p.id) {
                for dm in dyn_list {
                    if !models.iter().any(|m| m.id == dm.id) {
                        models.push(dm.clone());
                    }
                }
            }

            ProviderConfigView {
                id: p.id.to_string(),
                name: p.name.to_string(),
                default_endpoint: p.default_endpoint.to_string(),
                custom_endpoint: stored.custom_endpoints.get(p.id).cloned(),
                has_key: keyring_get(p.id).is_some(),
                requires_key: p.requires_key,
                models,
            }
        })
        .collect()
}

pub fn save_provider_config(
    provider: &str,
    api_key: Option<String>,
    custom_endpoint: Option<String>,
) -> Result<(), String> {
    if let Some(key) = api_key {
        keyring_set(provider, &key)?;
    }

    let mut stored = load_stored_providers();
    match custom_endpoint {
        Some(ep) if !ep.trim().is_empty() => {
            stored.custom_endpoints.insert(
                provider.to_string(),
                ep.trim().trim_end_matches('/').to_string(),
            );
        }
        _ => {
            stored.custom_endpoints.remove(provider);
        }
    }
    save_stored_providers(&stored)
}

pub fn reveal_provider_key(provider: &str) -> Result<String, String> {
    Ok(keyring_get(provider).unwrap_or_default())
}

fn effective_endpoint(provider: &str) -> String {
    let stored = load_stored_providers();
    if let Some(custom) = stored.custom_endpoints.get(provider)
        && !custom.trim().is_empty()
    {
        return custom.trim().trim_end_matches('/').to_string();
    }
    PROVIDERS
        .iter()
        .find(|p| p.id == provider)
        .map(|p| p.default_endpoint.to_string())
        .unwrap_or_else(|| "https://api.openai.com/v1".to_string())
}

/// Tests provider connectivity + API key and dynamically queries available models.
pub async fn test_provider_connection(provider: &str) -> ConnectionTestResult {
    let endpoint = effective_endpoint(provider);
    let key = keyring_get(provider).unwrap_or_default();
    let requires_key = PROVIDERS
        .iter()
        .find(|p| p.id == provider)
        .map(|p| p.requires_key)
        .unwrap_or(true);

    if requires_key && key.is_empty() {
        return ConnectionTestResult {
            ok: false,
            message: format!("No API key stored for {provider}."),
            dynamic_models: Vec::new(),
        };
    }

    let Ok(client) = Client::builder().timeout(Duration::from_secs(10)).build() else {
        return ConnectionTestResult {
            ok: false,
            message: "Failed to create HTTP client.".to_string(),
            dynamic_models: Vec::new(),
        };
    };

    let req = if provider == "gemini" {
        client
            .get(format!("{endpoint}/models"))
            .query(&[("key", key.as_str())])
    } else if provider == "anthropic" {
        client
            .get(format!("{endpoint}/models"))
            .header("x-api-key", &key)
            .header("anthropic-version", "2023-06-01")
    } else {
        let mut r = client.get(format!("{endpoint}/models"));
        if !key.is_empty() {
            r = r.bearer_auth(&key);
        }
        r
    };

    let resp = match req.send().await {
        Ok(r) => r,
        Err(e) => {
            return ConnectionTestResult {
                ok: false,
                message: format!("Connection failed: {e}"),
                dynamic_models: Vec::new(),
            };
        }
    };

    if !resp.status().is_success() {
        let code = resp.status();
        let body = resp.text().await.unwrap_or_default();
        return ConnectionTestResult {
            ok: false,
            message: format!("HTTP {code}: {}", truncate_bounded(&body, 220)),
            dynamic_models: Vec::new(),
        };
    }

    let val: Value = match resp.json().await {
        Ok(v) => v,
        Err(e) => {
            return ConnectionTestResult {
                ok: false,
                message: format!("Invalid JSON from {endpoint}: {e}"),
                dynamic_models: Vec::new(),
            };
        }
    };

    let mut discovered = Vec::new();
    if provider == "gemini" {
        if let Some(arr) = val.get("models").and_then(|m| m.as_array()) {
            for item in arr.iter().take(30) {
                if let Some(raw_name) = item.get("name").and_then(|n| n.as_str()) {
                    let id = raw_name.strip_prefix("models/").unwrap_or(raw_name);
                    let display = item
                        .get("displayName")
                        .and_then(|d| d.as_str())
                        .unwrap_or(id);
                    discovered.push(ModelOption {
                        id: id.to_string(),
                        label: display.to_string(),
                        dynamic: true,
                    });
                }
            }
        }
    } else if let Some(arr) = val.get("data").and_then(|d| d.as_array()) {
        for item in arr.iter().take(40) {
            if let Some(id) = item.get("id").and_then(|i| i.as_str()) {
                let label = item.get("name").and_then(|n| n.as_str()).unwrap_or(id);
                discovered.push(ModelOption {
                    id: id.to_string(),
                    label: label.to_string(),
                    dynamic: true,
                });
            }
        }
    }

    if !discovered.is_empty() {
        let mut stored = load_stored_providers();
        stored
            .dynamic_models
            .insert(provider.to_string(), discovered.clone());
        let _ = save_stored_providers(&stored);
    }

    ConnectionTestResult {
        ok: true,
        message: format!(
            "Connected to {endpoint} ({} models discovered)",
            discovered.len()
        ),
        dynamic_models: discovered,
    }
}

/// Runs a BYOK chat turn with streaming, reasoning extraction, and tool execution.
#[allow(clippy::too_many_arguments)]
pub async fn run_byok_chat<F>(
    provider: &str,
    model: &str,
    prompt: &str,
    attached_files: &[String],
    history: &[(String, String)],
    workspace_root: Option<&Path>,
    yolo_mode: bool,
    approvals: Arc<ApprovalManager>,
    on_event: F,
) where
    F: Fn(AiStreamEvent) + Send + Sync + 'static,
{
    let endpoint = effective_endpoint(provider);
    let key = keyring_get(provider).unwrap_or_default();
    let requires_key = PROVIDERS
        .iter()
        .find(|p| p.id == provider)
        .map(|p| p.requires_key)
        .unwrap_or(true);

    if requires_key && key.is_empty() {
        on_event(AiStreamEvent::Error {
            message: format!("API key missing for {provider}. Open Tools → API Keys to configure."),
        });
        return;
    }

    let files_ctx = workspace_root
        .map(|r| build_attached_files_context(r, attached_files))
        .unwrap_or_default();
    let user_payload = if files_ctx.is_empty() {
        prompt.to_string()
    } else {
        format!("{prompt}\n\n[Attached Workspace Files]{files_ctx}")
    };

    let system_prompt = "You are Angeronia AI, an expert Rust IDE assistant. Be concise and accurate. When modifying files or running commands, use the provided tools.";
    let mut writes_summary = Vec::new();
    let mut commands_summary = Vec::new();

    if provider == "gemini" {
        run_gemini_turn(
            &endpoint,
            &key,
            model,
            system_prompt,
            history,
            &user_payload,
            workspace_root,
            yolo_mode,
            &approvals,
            &mut writes_summary,
            &mut commands_summary,
            &on_event,
        )
        .await;
    } else if provider == "anthropic" {
        run_anthropic_turn(
            &endpoint,
            &key,
            model,
            system_prompt,
            history,
            &user_payload,
            workspace_root,
            yolo_mode,
            &approvals,
            &mut writes_summary,
            &mut commands_summary,
            &on_event,
        )
        .await;
    } else {
        run_openai_compat_turn(
            &endpoint,
            &key,
            model,
            system_prompt,
            history,
            &user_payload,
            workspace_root,
            yolo_mode,
            &approvals,
            &mut writes_summary,
            &mut commands_summary,
            &on_event,
        )
        .await;
    }

    on_event(AiStreamEvent::Summary {
        writes: writes_summary,
        commands: commands_summary,
    });
    on_event(AiStreamEvent::Done);
}

#[allow(clippy::too_many_arguments)]
async fn run_openai_compat_turn<F>(
    endpoint: &str,
    key: &str,
    model: &str,
    system_prompt: &str,
    history: &[(String, String)],
    user_payload: &str,
    workspace_root: Option<&Path>,
    yolo_mode: bool,
    approvals: &Arc<ApprovalManager>,
    writes_summary: &mut Vec<WriteRecord>,
    commands_summary: &mut Vec<CommandRecord>,
    on_event: &F,
) where
    F: Fn(AiStreamEvent) + Send + Sync,
{
    let Ok(client) = Client::builder().timeout(Duration::from_secs(90)).build() else {
        on_event(AiStreamEvent::Error {
            message: "HTTP client initialization failed.".to_string(),
        });
        return;
    };

    let mut messages = vec![json!({ "role": "system", "content": system_prompt })];
    for (role, content) in build_bounded_history_raw(history) {
        messages.push(json!({ "role": role, "content": content }));
    }
    messages.push(json!({ "role": "user", "content": user_payload }));

    let tools = openai_tool_defs();

    for _step in 0..6 {
        let body = json!({
            "model": model,
            "messages": messages,
            "tools": tools,
            "stream": true
        });

        let mut req = client
            .post(format!("{endpoint}/chat/completions"))
            .json(&body);
        if !key.is_empty() {
            req = req.bearer_auth(key);
        }

        let resp = match req.send().await {
            Ok(r) => r,
            Err(e) => {
                on_event(AiStreamEvent::Error {
                    message: format!("Request error: {e}"),
                });
                return;
            }
        };

        if !resp.status().is_success() {
            let status = resp.status();
            let err_body = resp.text().await.unwrap_or_default();
            on_event(AiStreamEvent::Error {
                message: format!("HTTP {status}: {}", truncate_bounded(&err_body, 320)),
            });
            return;
        }

        let mut full_text = String::new();
        let mut tool_calls: HashMap<usize, (String, String, String)> = HashMap::new();
        let mut resp = resp;
        let mut line_buf = String::new();

        while let Ok(Some(chunk)) = resp.chunk().await {
            line_buf.push_str(&String::from_utf8_lossy(&chunk));
            while let Some(pos) = line_buf.find('\n') {
                let line = line_buf[..pos].trim().to_string();
                line_buf.drain(..=pos);
                let Some(data) = line.strip_prefix("data:") else {
                    continue;
                };
                let data = data.trim();
                if data == "[DONE]" {
                    continue;
                }
                let Ok(val) = serde_json::from_str::<Value>(data) else {
                    continue;
                };
                let Some(delta) = val
                    .get("choices")
                    .and_then(|c| c.get(0))
                    .and_then(|c| c.get("delta"))
                else {
                    continue;
                };

                if let Some(reasoning) = delta
                    .get("reasoning_content")
                    .or_else(|| delta.get("reasoning"))
                    .and_then(|r| r.as_str())
                {
                    on_event(AiStreamEvent::ReasoningDelta {
                        text: reasoning.to_string(),
                    });
                }

                if let Some(txt) = delta.get("content").and_then(|c| c.as_str()) {
                    full_text.push_str(txt);
                    on_event(AiStreamEvent::TextDelta {
                        text: txt.to_string(),
                    });
                }

                if let Some(tcs) = delta.get("tool_calls").and_then(|t| t.as_array()) {
                    for tc in tcs {
                        let idx = tc.get("index").and_then(|i| i.as_u64()).unwrap_or(0) as usize;
                        let entry = tool_calls.entry(idx).or_insert_with(|| {
                            (format!("call_{idx}"), String::new(), String::new())
                        });
                        if let Some(id) = tc.get("id").and_then(|i| i.as_str()) {
                            entry.0 = id.to_string();
                        }
                        if let Some(fname) = tc
                            .get("function")
                            .and_then(|f| f.get("name"))
                            .and_then(|n| n.as_str())
                        {
                            entry.1.push_str(fname);
                        }
                        if let Some(args) = tc
                            .get("function")
                            .and_then(|f| f.get("arguments"))
                            .and_then(|a| a.as_str())
                        {
                            entry.2.push_str(args);
                        }
                    }
                }
            }
        }

        if tool_calls.is_empty() {
            return;
        }

        let mut ordered: Vec<(String, String, String)> = tool_calls.into_values().collect();
        ordered.sort_by(|a, b| a.0.cmp(&b.0));

        let assistant_tcs: Vec<Value> = ordered
            .iter()
            .map(|(id, name, args)| {
                json!({
                    "id": id,
                    "type": "function",
                    "function": { "name": name, "arguments": args }
                })
            })
            .collect();

        messages.push(json!({
            "role": "assistant",
            "content": full_text,
            "tool_calls": assistant_tcs
        }));

        for (id, name, args_str) in ordered {
            let args: Value = serde_json::from_str(&args_str).unwrap_or_else(|_| json!({}));
            let tool_out = execute_ide_tool(
                &id,
                &name,
                &args,
                workspace_root,
                yolo_mode,
                approvals,
                writes_summary,
                commands_summary,
                on_event,
            )
            .await;

            messages.push(json!({
                "role": "tool",
                "tool_call_id": id,
                "content": tool_out
            }));
        }
    }
}

#[allow(clippy::too_many_arguments)]
async fn run_anthropic_turn<F>(
    endpoint: &str,
    key: &str,
    model: &str,
    system_prompt: &str,
    history: &[(String, String)],
    user_payload: &str,
    _workspace_root: Option<&Path>,
    _yolo_mode: bool,
    _approvals: &Arc<ApprovalManager>,
    _writes_summary: &mut Vec<WriteRecord>,
    _commands_summary: &mut Vec<CommandRecord>,
    on_event: &F,
) where
    F: Fn(AiStreamEvent) + Send + Sync,
{
    let Ok(client) = Client::builder().timeout(Duration::from_secs(90)).build() else {
        on_event(AiStreamEvent::Error {
            message: "HTTP client initialization failed.".to_string(),
        });
        return;
    };

    let mut messages: Vec<Value> = build_bounded_history_raw(history)
        .into_iter()
        .map(|(role, content)| json!({ "role": role, "content": content }))
        .collect();
    messages.push(json!({ "role": "user", "content": user_payload }));

    let body = json!({
        "model": model,
        "max_tokens": 4096,
        "system": system_prompt,
        "messages": messages,
        "stream": true
    });

    let resp = match client
        .post(format!("{endpoint}/messages"))
        .header("x-api-key", key)
        .header("anthropic-version", "2023-06-01")
        .json(&body)
        .send()
        .await
    {
        Ok(r) => r,
        Err(e) => {
            on_event(AiStreamEvent::Error {
                message: format!("Anthropic request failed: {e}"),
            });
            return;
        }
    };

    if !resp.status().is_success() {
        let status = resp.status();
        let err_body = resp.text().await.unwrap_or_default();
        on_event(AiStreamEvent::Error {
            message: format!("HTTP {status}: {}", truncate_bounded(&err_body, 320)),
        });
        return;
    }

    let mut resp = resp;
    let mut line_buf = String::new();
    while let Ok(Some(chunk)) = resp.chunk().await {
        line_buf.push_str(&String::from_utf8_lossy(&chunk));
        while let Some(pos) = line_buf.find('\n') {
            let line = line_buf[..pos].trim().to_string();
            line_buf.drain(..=pos);
            let Some(data) = line.strip_prefix("data:") else {
                continue;
            };
            let Ok(val) = serde_json::from_str::<Value>(data.trim()) else {
                continue;
            };
            if let Some(delta) = val.get("delta") {
                if let Some(thinking) = delta.get("thinking").and_then(|t| t.as_str()) {
                    on_event(AiStreamEvent::ReasoningDelta {
                        text: thinking.to_string(),
                    });
                }
                if let Some(txt) = delta.get("text").and_then(|t| t.as_str()) {
                    on_event(AiStreamEvent::TextDelta {
                        text: txt.to_string(),
                    });
                }
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
async fn run_gemini_turn<F>(
    endpoint: &str,
    key: &str,
    model: &str,
    system_prompt: &str,
    history: &[(String, String)],
    user_payload: &str,
    _workspace_root: Option<&Path>,
    _yolo_mode: bool,
    _approvals: &Arc<ApprovalManager>,
    _writes_summary: &mut Vec<WriteRecord>,
    _commands_summary: &mut Vec<CommandRecord>,
    on_event: &F,
) where
    F: Fn(AiStreamEvent) + Send + Sync,
{
    let Ok(client) = Client::builder().timeout(Duration::from_secs(90)).build() else {
        on_event(AiStreamEvent::Error {
            message: "HTTP client initialization failed.".to_string(),
        });
        return;
    };

    let mut contents: Vec<Value> = build_bounded_history_raw(history)
        .into_iter()
        .map(|(role, text)| {
            let gem_role = if role == "assistant" { "model" } else { "user" };
            json!({ "role": gem_role, "parts": [{ "text": text }] })
        })
        .collect();
    contents.push(json!({ "role": "user", "parts": [{ "text": user_payload }] }));

    let body = json!({
        "systemInstruction": { "parts": [{ "text": system_prompt }] },
        "contents": contents
    });

    let url = format!("{endpoint}/models/{model}:streamGenerateContent?alt=sse");
    let resp = match client
        .post(&url)
        .query(&[("key", key)])
        .json(&body)
        .send()
        .await
    {
        Ok(r) => r,
        Err(e) => {
            on_event(AiStreamEvent::Error {
                message: format!("Gemini request failed: {e}"),
            });
            return;
        }
    };

    if !resp.status().is_success() {
        let status = resp.status();
        let err_body = resp.text().await.unwrap_or_default();
        on_event(AiStreamEvent::Error {
            message: format!("HTTP {status}: {}", truncate_bounded(&err_body, 320)),
        });
        return;
    }

    let mut resp = resp;
    let mut line_buf = String::new();
    while let Ok(Some(chunk)) = resp.chunk().await {
        line_buf.push_str(&String::from_utf8_lossy(&chunk));
        while let Some(pos) = line_buf.find('\n') {
            let line = line_buf[..pos].trim().to_string();
            line_buf.drain(..=pos);
            let Some(data) = line.strip_prefix("data:") else {
                continue;
            };
            let Ok(val) = serde_json::from_str::<Value>(data.trim()) else {
                continue;
            };
            if let Some(parts) = val
                .get("candidates")
                .and_then(|c| c.get(0))
                .and_then(|c| c.get("content"))
                .and_then(|c| c.get("parts"))
                .and_then(|p| p.as_array())
            {
                for part in parts {
                    let is_thought = part
                        .get("thought")
                        .and_then(|t| t.as_bool())
                        .unwrap_or(false);
                    if let Some(txt) = part.get("text").and_then(|t| t.as_str()) {
                        if is_thought {
                            on_event(AiStreamEvent::ReasoningDelta {
                                text: txt.to_string(),
                            });
                        } else {
                            on_event(AiStreamEvent::TextDelta {
                                text: txt.to_string(),
                            });
                        }
                    }
                }
            }
        }
    }
}

fn build_bounded_history_raw(history: &[(String, String)]) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut used = 0usize;
    for (role, text) in history.iter().rev() {
        let t = truncate_bounded(text, 1800);
        if used + t.len() > 8000 && !out.is_empty() {
            break;
        }
        used += t.len();
        out.push((role.clone(), t));
    }
    out.reverse();
    out
}

fn openai_tool_defs() -> Value {
    json!([
        {
            "type": "function",
            "function": {
                "name": "read_workspace_file",
                "description": "Read a file inside the opened Rust workspace",
                "parameters": {
                    "type": "object",
                    "properties": { "rel_path": { "type": "string" } },
                    "required": ["rel_path"]
                }
            }
        },
        {
            "type": "function",
            "function": {
                "name": "write_workspace_file",
                "description": "Write or update a file inside the opened Rust workspace",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "rel_path": { "type": "string" },
                        "content": { "type": "string" }
                    },
                    "required": ["rel_path", "content"]
                }
            }
        },
        {
            "type": "function",
            "function": {
                "name": "run_workspace_command",
                "description": "Run a shell/cargo command in the workspace root",
                "parameters": {
                    "type": "object",
                    "properties": { "command": { "type": "string" } },
                    "required": ["command"]
                }
            }
        }
    ])
}

#[allow(clippy::too_many_arguments)]
async fn execute_ide_tool<F>(
    id: &str,
    name: &str,
    args: &Value,
    workspace_root: Option<&Path>,
    yolo_mode: bool,
    approvals: &Arc<ApprovalManager>,
    writes_summary: &mut Vec<WriteRecord>,
    commands_summary: &mut Vec<CommandRecord>,
    on_event: &F,
) -> String
where
    F: Fn(AiStreamEvent) + Send + Sync,
{
    let Some(root) = workspace_root else {
        return "No workspace folder is currently open.".to_string();
    };

    match name {
        "read_workspace_file" => {
            let rel = args
                .get("rel_path")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim();
            if rel.is_empty() || rel.contains("..") {
                return "Invalid relative path.".to_string();
            }
            on_event(AiStreamEvent::ToolCall {
                id: id.to_string(),
                name: name.to_string(),
                detail: format!("Read {rel}"),
            });
            let out = fs::read_to_string(root.join(rel))
                .map(|c| truncate_bounded(&c, 8000))
                .unwrap_or_else(|e| format!("Read error: {e}"));
            on_event(AiStreamEvent::ToolResult {
                id: id.to_string(),
                name: name.to_string(),
                detail: format!("Read {rel}"),
                write_record: None,
                command_record: None,
            });
            out
        }
        "write_workspace_file" => {
            let rel = args
                .get("rel_path")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim();
            let content = args.get("content").and_then(|v| v.as_str()).unwrap_or("");
            if rel.is_empty() || rel.contains("..") {
                return "Invalid relative path.".to_string();
            }
            let full = root.join(rel);
            let original = fs::read_to_string(&full).unwrap_or_default();
            on_event(AiStreamEvent::ToolCall {
                id: id.to_string(),
                name: name.to_string(),
                detail: format!("Write {rel}"),
            });
            if let Some(parent) = full.parent() {
                let _ = fs::create_dir_all(parent);
            }
            match fs::write(&full, content) {
                Ok(_) => {
                    let rec = WriteRecord {
                        path: rel.to_string(),
                        original: truncate_bounded(&original, 64_000),
                        modified: truncate_bounded(content, 64_000),
                    };
                    writes_summary.push(rec.clone());
                    on_event(AiStreamEvent::ToolResult {
                        id: id.to_string(),
                        name: name.to_string(),
                        detail: format!("Wrote {rel}"),
                        write_record: Some(rec),
                        command_record: None,
                    });
                    format!("Wrote {rel} successfully.")
                }
                Err(e) => format!("Failed writing {rel}: {e}"),
            }
        }
        "run_workspace_command" => {
            let cmd_str = args
                .get("command")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim();
            if cmd_str.is_empty() {
                return "Empty command.".to_string();
            }
            on_event(AiStreamEvent::ToolCall {
                id: id.to_string(),
                name: name.to_string(),
                detail: cmd_str.to_string(),
            });

            if !yolo_mode {
                let approval_id = format!("appr-{id}");
                on_event(AiStreamEvent::ApprovalNeeded {
                    approval_id: approval_id.clone(),
                    tool_name: name.to_string(),
                    detail: cmd_str.to_string(),
                });
                if !approvals.request_approval(&approval_id).await {
                    return "Command execution denied by user.".to_string();
                }
            }

            let out = if cfg!(windows) {
                Command::new("powershell.exe")
                    .args(["-NoProfile", "-Command", cmd_str])
                    .current_dir(root)
                    .output()
                    .await
            } else {
                Command::new("sh")
                    .args(["-c", cmd_str])
                    .current_dir(root)
                    .output()
                    .await
            };

            match out {
                Ok(o) => {
                    let code = o.status.code().unwrap_or(-1);
                    let text = format!(
                        "{}{}",
                        String::from_utf8_lossy(&o.stdout),
                        String::from_utf8_lossy(&o.stderr)
                    );
                    let preview = truncate_bounded(&text, 4000);
                    let rec = CommandRecord {
                        command: cmd_str.to_string(),
                        exit_code: code,
                        output_preview: preview.clone(),
                    };
                    commands_summary.push(rec.clone());
                    on_event(AiStreamEvent::ToolResult {
                        id: id.to_string(),
                        name: name.to_string(),
                        detail: format!("{cmd_str} (exit {code})"),
                        write_record: None,
                        command_record: Some(rec),
                    });
                    preview
                }
                Err(e) => {
                    log_event("ERROR", "ai_byok", &format!("Command failed: {e}"));
                    format!("Command spawn failed: {e}")
                }
            }
        }
        _ => format!("Unknown tool: {name}"),
    }
}

pub fn make_context_bundle(
    workspace_root: Option<&Path>,
    attached_files: &[String],
    messages: &[crate::ai_history::ChatMessage],
) -> (Vec<(String, String)>, String) {
    let hist = build_bounded_history_context(messages);
    let files = workspace_root
        .map(|r| build_attached_files_context(r, attached_files))
        .unwrap_or_default();
    (hist, files)
}
