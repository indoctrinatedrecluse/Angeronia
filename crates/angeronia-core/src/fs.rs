use serde::Serialize;
use std::fs;
use std::path::Path;

const IGNORED_DIRS: &[&str] = &[".git", "target", "node_modules", ".idea", ".vscode", "dist"];

/// A file or directory node inside an opened Rust workspace.
#[derive(Debug, Clone, Serialize)]
pub struct WorkspaceNode {
    pub name: String,
    pub path: String,
    pub is_dir: bool,
    pub children: Option<Vec<WorkspaceNode>>,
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

/// Maximum file size (4 MB) loaded into the editor to keep UI responsive.
const MAX_EDITOR_FILE_BYTES: u64 = 4 * 1024 * 1024;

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
