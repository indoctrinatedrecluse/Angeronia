use ignore::WalkBuilder;
use regex::RegexBuilder;
use serde::Serialize;
use std::fs;
use std::path::Path;

const MAX_SEARCH_RESULTS: usize = 250;
const MAX_SEARCH_FILE_BYTES: u64 = 1024 * 1024;

#[derive(Debug, Clone, Serialize)]
pub struct SearchMatch {
    pub path: String,
    pub rel_path: String,
    pub line: u32,
    pub column: u32,
    pub line_text: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct ReplaceReport {
    pub files_modified: usize,
    pub replacements_made: usize,
}

/// Searches a workspace respecting `.gitignore`, skipping `target/` and `.git/`.
pub fn search_workspace(
    root: &Path,
    query: &str,
    use_regex: bool,
    case_sensitive: bool,
) -> Result<Vec<SearchMatch>, String> {
    if query.is_empty() {
        return Ok(Vec::new());
    }

    let pattern = if use_regex {
        query.to_string()
    } else {
        regex::escape(query)
    };

    let re = RegexBuilder::new(&pattern)
        .case_insensitive(!case_sensitive)
        .build()
        .map_err(|e| format!("Invalid search pattern: {e}"))?;

    let mut matches = Vec::new();
    let walker = WalkBuilder::new(root)
        .hidden(false)
        .filter_entry(|e| {
            let name = e.file_name().to_string_lossy();
            name != ".git" && name != "target" && name != "node_modules"
        })
        .build();

    for entry in walker.flatten() {
        if matches.len() >= MAX_SEARCH_RESULTS {
            break;
        }
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        if fs::metadata(path)
            .map(|m| m.len() > MAX_SEARCH_FILE_BYTES)
            .unwrap_or(true)
        {
            continue;
        }
        let Ok(content) = fs::read_to_string(path) else {
            continue;
        };

        let rel_path = path
            .strip_prefix(root)
            .unwrap_or(path)
            .to_string_lossy()
            .to_string();

        for (idx, line) in content.lines().enumerate() {
            if let Some(m) = re.find(line) {
                matches.push(SearchMatch {
                    path: path.to_string_lossy().to_string(),
                    rel_path: rel_path.clone(),
                    line: (idx + 1) as u32,
                    column: (m.start() + 1) as u32,
                    line_text: line.chars().take(180).collect(),
                });
                if matches.len() >= MAX_SEARCH_RESULTS {
                    break;
                }
            }
        }
    }

    Ok(matches)
}

/// Replaces all literal or regex matches across non-ignored workspace files.
pub fn replace_in_workspace(
    root: &Path,
    query: &str,
    replacement: &str,
    use_regex: bool,
    case_sensitive: bool,
) -> Result<ReplaceReport, String> {
    if query.is_empty() {
        return Err("Search query cannot be empty.".to_string());
    }

    let pattern = if use_regex {
        query.to_string()
    } else {
        regex::escape(query)
    };

    let re = RegexBuilder::new(&pattern)
        .case_insensitive(!case_sensitive)
        .build()
        .map_err(|e| format!("Invalid search pattern: {e}"))?;

    let mut files_modified = 0usize;
    let mut replacements_made = 0usize;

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
        if fs::metadata(path)
            .map(|m| m.len() > MAX_SEARCH_FILE_BYTES)
            .unwrap_or(true)
        {
            continue;
        }
        let Ok(content) = fs::read_to_string(path) else {
            continue;
        };

        let count = re.find_iter(&content).count();
        if count > 0 {
            let updated = if use_regex {
                re.replace_all(&content, replacement).to_string()
            } else {
                re.replace_all(&content, regex::NoExpand(replacement))
                    .to_string()
            };
            fs::write(path, updated)
                .map_err(|e| format!("Failed writing {}: {e}", path.display()))?;
            files_modified += 1;
            replacements_made += count;
        }
    }

    Ok(ReplaceReport {
        files_modified,
        replacements_made,
    })
}

#[derive(Debug, Clone, Serialize)]
pub struct TodoItem {
    pub path: String,
    pub rel_path: String,
    pub line: u32,
    pub tag: String,
    pub text: String,
}

/// Scans the workspace for `TODO`, `FIXME`, `HACK`, `BUG`, and `SAFETY:` markers.
pub fn scan_workspace_todos(root: &Path) -> Result<Vec<TodoItem>, String> {
    let re = RegexBuilder::new(r"\b(TODO|FIXME|HACK|BUG|SAFETY)\s*:?\s*(.*)$")
        .case_insensitive(false)
        .build()
        .map_err(|e| e.to_string())?;

    let mut items = Vec::new();
    let walker = WalkBuilder::new(root)
        .hidden(true)
        .git_ignore(true)
        .filter_entry(|e| {
            let name = e.file_name().to_string_lossy();
            name != "target" && name != ".git" && name != "node_modules"
        })
        .build();

    for entry in walker.flatten() {
        let p = entry.path();
        if !p.is_file() {
            continue;
        }
        let Ok(meta) = fs::metadata(p) else {
            continue;
        };
        if meta.len() > MAX_SEARCH_FILE_BYTES {
            continue;
        }
        let Ok(content) = fs::read_to_string(p) else {
            continue;
        };
        let rel = p
            .strip_prefix(root)
            .unwrap_or(p)
            .to_string_lossy()
            .replace('\\', "/");
        for (idx, line) in content.lines().enumerate() {
            if let Some(caps) = re.captures(line) {
                items.push(TodoItem {
                    path: p.to_string_lossy().to_string(),
                    rel_path: rel.clone(),
                    line: (idx + 1) as u32,
                    tag: caps
                        .get(1)
                        .map(|m| m.as_str())
                        .unwrap_or("TODO")
                        .to_string(),
                    text: line.trim().to_string(),
                });
                if items.len() >= MAX_SEARCH_RESULTS {
                    return Ok(items);
                }
            }
        }
    }
    Ok(items)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn searches_and_replaces_across_workspace() {
        let dir = std::env::temp_dir().join("angeronia-search-test");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let file_a = dir.join("demo.rs");
        fs::write(&file_a, "fn alpha() {}\nfn alpha_two() {}\n").unwrap();

        let hits = search_workspace(&dir, "alpha", false, true).unwrap();
        assert_eq!(hits.len(), 2);

        let rep = replace_in_workspace(&dir, "alpha", "beta", false, true).unwrap();
        assert_eq!(rep.files_modified, 1);
        assert_eq!(rep.replacements_made, 2);
        assert!(
            fs::read_to_string(&file_a)
                .unwrap()
                .contains("fn beta_two()")
        );
        let _ = fs::remove_dir_all(&dir);
    }
}
