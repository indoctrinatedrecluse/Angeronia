use crate::logging::{log_event, truncate_bounded};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// Maximum messages kept in a single chat before truncating the oldest half.
pub const MAX_CHAT_MESSAGES: usize = 40;
/// Maximum total character budget for a stored chat's messages before half-truncation.
pub const MAX_CHAT_TOTAL_CHARS: usize = 48_000;
/// Strict character budget for chat history sent as LLM context.
pub const MAX_CONTEXT_HISTORY_CHARS: usize = 8_000;
/// Strict character budget for `@`-included files sent as LLM context.
pub const MAX_CONTEXT_FILES_CHARS: usize = 12_000;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WriteRecord {
    pub path: String,
    pub original: String,
    pub modified: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CommandRecord {
    pub command: String,
    pub exit_code: i32,
    pub output_preview: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolTraceItem {
    pub id: String,
    pub name: String,
    pub detail: String,
    pub write_record: Option<WriteRecord>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatMessage {
    pub id: String,
    pub role: String, // "user" | "assistant"
    pub content: String,
    pub reasoning: Option<String>,
    pub tool_traces: Vec<ToolTraceItem>,
    pub write_summary: Vec<WriteRecord>,
    pub command_summary: Vec<CommandRecord>,
    pub timestamp_secs: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatSession {
    pub id: String,
    pub title: String,
    pub workspace_key: String,
    pub archived: bool,
    pub updated_at_secs: u64,
    pub messages: Vec<ChatMessage>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ChatSessionMeta {
    pub id: String,
    pub title: String,
    pub archived: bool,
    pub updated_at_secs: u64,
    pub message_count: usize,
}

pub fn local_app_root() -> PathBuf {
    #[cfg(windows)]
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        return PathBuf::from(local).join("Angeronia");
    }
    if let Ok(xdg) = std::env::var("XDG_DATA_HOME") {
        return PathBuf::from(xdg).join("Angeronia");
    }
    if let Ok(home) = std::env::var("HOME") {
        return PathBuf::from(home)
            .join(".local")
            .join("share")
            .join("Angeronia");
    }
    std::env::temp_dir().join("Angeronia")
}

fn workspace_slug(workspace_root: Option<&Path>) -> String {
    let Some(root) = workspace_root else {
        return "_global".to_string();
    };
    let raw = root.to_string_lossy();
    let name = root
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "workspace".to_string());
    let mut hash: u64 = 5381;
    for b in raw.as_bytes() {
        hash = hash.wrapping_mul(33).wrapping_add(*b as u64);
    }
    let clean_name: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    format!("{clean_name}_{:08x}", hash as u32)
}

fn history_dir(namespace: &str, workspace_root: Option<&Path>) -> PathBuf {
    // namespace: ".AIChat" or ".Antigravity"
    local_app_root()
        .join(namespace)
        .join(workspace_slug(workspace_root))
}

pub fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Enforces strict chat length limits by truncating the oldest half when exceeded.
pub fn enforce_chat_bounds(session: &mut ChatSession) {
    let total_chars: usize = session
        .messages
        .iter()
        .map(|m| m.content.len() + m.reasoning.as_ref().map(|r| r.len()).unwrap_or(0))
        .sum();

    if session.messages.len() > MAX_CHAT_MESSAGES || total_chars > MAX_CHAT_TOTAL_CHARS {
        let half = (session.messages.len() / 2).max(1);
        if half < session.messages.len() {
            session.messages.drain(..half);
            log_event(
                "INFO",
                "ai_history",
                &format!(
                    "Truncated oldest {half} messages in chat {} to stay within bounds",
                    session.id
                ),
            );
        }
    }
}

/// Builds a strictly length-bounded history slice for prompt context.
pub fn build_bounded_history_context(messages: &[ChatMessage]) -> Vec<(String, String)> {
    let mut picked = Vec::new();
    let mut used_chars = 0usize;

    for msg in messages.iter().rev() {
        let bounded = truncate_bounded(&msg.content, 2000);
        if used_chars + bounded.len() > MAX_CONTEXT_HISTORY_CHARS && !picked.is_empty() {
            break;
        }
        used_chars += bounded.len();
        picked.push((msg.role.clone(), bounded));
    }

    picked.reverse();
    picked
}

/// Reads `@`-mentioned files from the workspace within a strict total character budget.
pub fn build_attached_files_context(root: &Path, rel_paths: &[String]) -> String {
    if rel_paths.is_empty() {
        return String::new();
    }
    let mut out = String::new();
    let mut used = 0usize;

    for rel in rel_paths.iter().take(8) {
        let clean_rel = rel.trim_start_matches('@').trim();
        if clean_rel.is_empty() || clean_rel.contains("..") {
            continue;
        }
        let full = root.join(clean_rel);
        let Ok(content) = fs::read_to_string(&full) else {
            continue;
        };
        let remaining = MAX_CONTEXT_FILES_CHARS.saturating_sub(used);
        if remaining < 128 {
            break;
        }
        let snippet = truncate_bounded(&content, remaining.min(4000));
        used += snippet.len();
        out.push_str(&format!("\n--- File: {clean_rel} ---\n{snippet}\n"));
    }

    out
}

pub fn list_chat_sessions(namespace: &str, workspace_root: Option<&Path>) -> Vec<ChatSessionMeta> {
    let dir = history_dir(namespace, workspace_root);
    let Ok(entries) = fs::read_dir(&dir) else {
        return Vec::new();
    };

    let mut list = Vec::new();
    for entry in entries.flatten() {
        let p = entry.path();
        if p.extension().and_then(|e| e.to_str()) != Some("json") {
            continue;
        }
        if let Ok(raw) = fs::read_to_string(&p)
            && let Ok(sess) = serde_json::from_str::<ChatSession>(&raw)
        {
            list.push(ChatSessionMeta {
                id: sess.id,
                title: sess.title,
                archived: sess.archived,
                updated_at_secs: sess.updated_at_secs,
                message_count: sess.messages.len(),
            });
        }
    }

    list.sort_by_key(|a| std::cmp::Reverse(a.updated_at_secs));
    list
}

pub fn load_chat_session(
    namespace: &str,
    workspace_root: Option<&Path>,
    chat_id: &str,
) -> Result<ChatSession, String> {
    let path = history_dir(namespace, workspace_root).join(format!("{chat_id}.json"));
    let raw =
        fs::read_to_string(&path).map_err(|e| format!("Failed to load chat {chat_id}: {e}"))?;
    serde_json::from_str(&raw).map_err(|e| format!("Invalid chat JSON: {e}"))
}

pub fn save_chat_session(
    namespace: &str,
    workspace_root: Option<&Path>,
    mut session: ChatSession,
) -> Result<ChatSession, String> {
    enforce_chat_bounds(&mut session);
    session.updated_at_secs = now_secs();
    if session.title.trim().is_empty()
        && let Some(first_user) = session.messages.iter().find(|m| m.role == "user")
    {
        session.title = truncate_bounded(first_user.content.trim(), 48);
    }
    if session.title.trim().is_empty() {
        session.title = "New Sanctum Chat".to_string();
    }

    let dir = history_dir(namespace, workspace_root);
    fs::create_dir_all(&dir).map_err(|e| format!("Failed creating history dir: {e}"))?;
    let path = dir.join(format!("{}.json", session.id));
    let json = serde_json::to_string_pretty(&session)
        .map_err(|e| format!("Failed serializing chat: {e}"))?;
    fs::write(&path, json).map_err(|e| format!("Failed saving chat: {e}"))?;
    Ok(session)
}

pub fn archive_and_new_chat(
    namespace: &str,
    workspace_root: Option<&Path>,
    current_id: Option<&str>,
) -> Result<ChatSession, String> {
    if let Some(cid) = current_id
        && let Ok(mut existing) = load_chat_session(namespace, workspace_root, cid)
    {
        if existing.messages.is_empty() {
            let _ = delete_chat_session(namespace, workspace_root, cid);
        } else {
            existing.archived = true;
            let _ = save_chat_session(namespace, workspace_root, existing);
        }
    }

    let new_sess = ChatSession {
        id: format!("chat-{}", now_secs()),
        title: "New Sanctum Chat".to_string(),
        workspace_key: workspace_slug(workspace_root),
        archived: false,
        updated_at_secs: now_secs(),
        messages: Vec::new(),
    };
    save_chat_session(namespace, workspace_root, new_sess)
}

pub fn delete_chat_session(
    namespace: &str,
    workspace_root: Option<&Path>,
    chat_id: &str,
) -> Result<(), String> {
    let path = history_dir(namespace, workspace_root).join(format!("{chat_id}.json"));
    if path.exists() {
        fs::remove_file(&path).map_err(|e| format!("Failed deleting chat: {e}"))?;
    }
    Ok(())
}

pub fn load_latest_chat(namespace: &str, workspace_root: Option<&Path>) -> Option<ChatSession> {
    let list = list_chat_sessions(namespace, workspace_root);
    let target = list.iter().find(|m| !m.archived).or_else(|| list.first())?;
    load_chat_session(namespace, workspace_root, &target.id).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn truncates_half_when_message_count_exceeds_limit() {
        let mut sess = ChatSession {
            id: "test".to_string(),
            title: "Test".to_string(),
            workspace_key: "demo".to_string(),
            archived: false,
            updated_at_secs: 0,
            messages: (0..45)
                .map(|i| ChatMessage {
                    id: format!("m{i}"),
                    role: "user".to_string(),
                    content: format!("msg {i}"),
                    reasoning: None,
                    tool_traces: vec![],
                    write_summary: vec![],
                    command_summary: vec![],
                    timestamp_secs: i as u64,
                })
                .collect(),
        };
        enforce_chat_bounds(&mut sess);
        assert!(sess.messages.len() <= MAX_CHAT_MESSAGES);
        assert_eq!(sess.messages[0].id, "m22");
    }
}
