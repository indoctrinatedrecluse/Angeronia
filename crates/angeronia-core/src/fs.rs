use crate::logging::log_event;
use ignore::WalkBuilder;
use notify::{Event, RecommendedWatcher, RecursiveMode, Watcher};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const IGNORED_DIRS: &[&str] = &[".git", "target", "node_modules", ".idea", ".vscode", "dist"];
const MAX_EDITOR_FILE_BYTES: u64 = 4 * 1024 * 1024;

/// A file or directory node inside an opened Rust workspace.
#[derive(Debug, Clone, Serialize)]
pub struct WorkspaceNode {
    pub name: String,
    pub path: String,
    pub is_dir: bool,
    pub children: Option<Vec<WorkspaceNode>>,
}

#[derive(Debug, Clone, Serialize)]
pub struct QuickFileItem {
    pub name: String,
    pub path: String,
    pub rel_path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct PersistedSession {
    pub last_workspace: Option<String>,
    pub open_tabs: Vec<String>,
    pub active_tab: Option<String>,
    pub cinematic_bg: bool,
}

/// Manages a debounced filesystem watcher for the active workspace.
pub struct WorkspaceWatcher {
    watcher: Arc<Mutex<Option<RecommendedWatcher>>>,
}

impl Default for WorkspaceWatcher {
    fn default() -> Self {
        Self::new()
    }
}

impl WorkspaceWatcher {
    pub fn new() -> Self {
        Self {
            watcher: Arc::new(Mutex::new(None)),
        }
    }

    /// Starts watching `root` and invokes `on_change` when non-artifact files change.
    pub fn watch<F>(&self, root: &Path, on_change: F) -> Result<(), String>
    where
        F: Fn() + Send + 'static,
    {
        let last_emit = Arc::new(Mutex::new(Instant::now() - Duration::from_secs(10)));
        let watcher = notify::recommended_watcher(move |res: Result<Event, notify::Error>| {
            let Ok(ev) = res else {
                return;
            };
            let relevant = ev.paths.iter().any(|p| {
                let s = p.to_string_lossy();
                !s.contains("\\target\\")
                    && !s.contains("/target/")
                    && !s.contains("\\.git\\")
                    && !s.contains("/.git/")
                    && !s.contains("node_modules")
            });
            if !relevant {
                return;
            }
            if let Ok(mut guard) = last_emit.lock()
                && guard.elapsed() >= Duration::from_millis(500)
            {
                *guard = Instant::now();
                on_change();
            }
        })
        .map_err(|e| format!("Failed to create file watcher: {e}"))?;

        let mut w = watcher;
        w.watch(root, RecursiveMode::Recursive)
            .map_err(|e| format!("Failed to watch {}: {e}", root.display()))?;

        if let Ok(mut guard) = self.watcher.lock() {
            *guard = Some(w);
        }
        Ok(())
    }

    pub fn stop(&self) {
        if let Ok(mut guard) = self.watcher.lock() {
            *guard = None;
        }
    }
}

/// Recursively builds a sorted workspace file tree, skipping build/VCS artifacts.
pub fn read_workspace_tree(root: &Path) -> Result<Vec<WorkspaceNode>, String> {
    if !root.exists() {
        return Err(format!("Workspace path does not exist: {}", root.display()));
    }
    if !root.is_dir() {
        return Err(format!(
            "Workspace path is not a directory: {}",
            root.display()
        ));
    }
    read_dir_recursive(root, 0, 8)
}

fn read_dir_recursive(
    dir: &Path,
    depth: usize,
    max_depth: usize,
) -> Result<Vec<WorkspaceNode>, String> {
    if depth >= max_depth {
        return Ok(Vec::new());
    }

    let entries = fs::read_dir(dir)
        .map_err(|e| format!("Failed to read directory {}: {e}", dir.display()))?;

    let mut nodes = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        let is_dir = path.is_dir();

        if is_dir && IGNORED_DIRS.contains(&name.as_str()) {
            continue;
        }

        let children = if is_dir {
            Some(read_dir_recursive(&path, depth + 1, max_depth)?)
        } else {
            None
        };

        nodes.push(WorkspaceNode {
            name,
            path: path.to_string_lossy().to_string(),
            is_dir,
            children,
        });
    }

    nodes.sort_by(|a, b| match (a.is_dir, b.is_dir) {
        (true, false) => std::cmp::Ordering::Less,
        (false, true) => std::cmp::Ordering::Greater,
        _ => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
    });

    Ok(nodes)
}

/// Lists all non-ignored files in a workspace for Quick Open (`Ctrl+P`).
pub fn list_quick_files(root: &Path) -> Vec<QuickFileItem> {
    let mut out = Vec::new();
    let walker = WalkBuilder::new(root)
        .hidden(false)
        .filter_entry(|e| {
            let name = e.file_name().to_string_lossy();
            name != ".git" && name != "target" && name != "node_modules"
        })
        .build();

    for entry in walker.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        let rel_path = path
            .strip_prefix(root)
            .unwrap_or(path)
            .to_string_lossy()
            .to_string();
        out.push(QuickFileItem {
            name,
            path: path.to_string_lossy().to_string(),
            rel_path,
        });
        if out.len() >= 1500 {
            break;
        }
    }
    out
}

/// Reads a UTF-8 text file from disk with size and binary-file guards.
pub fn read_file_content(path: &Path) -> Result<String, String> {
    let meta =
        fs::metadata(path).map_err(|e| format!("Failed to inspect {}: {e}", path.display()))?;
    if meta.len() > MAX_EDITOR_FILE_BYTES {
        return Err(format!(
            "File {} is too large ({} bytes; limit is 4 MB).",
            path.display(),
            meta.len()
        ));
    }
    fs::read_to_string(path).map_err(|e| format!("Failed to read {}: {e}", path.display()))
}

/// Writes UTF-8 text content to disk, creating parent directories if needed.
pub fn write_file_content(path: &Path, content: &str) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("Failed to create parent directory: {e}"))?;
    }
    fs::write(path, content).map_err(|e| format!("Failed to write {}: {e}", path.display()))
}

pub fn create_file_at(path: &Path) -> Result<(), String> {
    if path.exists() {
        return Err(format!("Path already exists: {}", path.display()));
    }
    write_file_content(path, "")
}

pub fn create_dir_at(path: &Path) -> Result<(), String> {
    if path.exists() {
        return Err(format!("Directory already exists: {}", path.display()));
    }
    fs::create_dir_all(path).map_err(|e| format!("Failed to create directory: {e}"))
}

pub fn rename_path(old_path: &Path, new_path: &Path) -> Result<(), String> {
    if !old_path.exists() {
        return Err(format!("Source does not exist: {}", old_path.display()));
    }
    if new_path.exists() {
        return Err(format!("Target already exists: {}", new_path.display()));
    }
    fs::rename(old_path, new_path).map_err(|e| format!("Failed to rename: {e}"))
}

pub fn delete_path(path: &Path) -> Result<(), String> {
    if !path.exists() {
        return Err(format!("Path does not exist: {}", path.display()));
    }
    if path.parent().is_none() {
        return Err("Refusing to delete filesystem root.".to_string());
    }
    if path.is_dir() {
        fs::remove_dir_all(path).map_err(|e| format!("Failed to delete directory: {e}"))
    } else {
        fs::remove_file(path).map_err(|e| format!("Failed to delete file: {e}"))
    }
}

fn session_file_path() -> PathBuf {
    std::env::temp_dir().join("angeronia-session.json")
}

pub fn save_session_state(session: &PersistedSession) -> Result<(), String> {
    let json = serde_json::to_string_pretty(session)
        .map_err(|e| format!("Failed to serialize session: {e}"))?;
    fs::write(session_file_path(), json).map_err(|e| format!("Failed to save session: {e}"))
}

pub fn load_session_state() -> PersistedSession {
    let path = session_file_path();
    let Ok(raw) = fs::read_to_string(&path) else {
        return PersistedSession {
            cinematic_bg: true,
            ..Default::default()
        };
    };
    serde_json::from_str(&raw).unwrap_or_else(|e| {
        log_event("WARN", "fs", &format!("Corrupt session file ignored: {e}"));
        PersistedSession {
            cinematic_bg: true,
            ..Default::default()
        }
    })
}
