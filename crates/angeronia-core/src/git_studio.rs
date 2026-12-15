use crate::logging::truncate_bounded;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::Path;
use tokio::process::Command;

#[derive(Debug, Clone, Serialize)]
pub struct GitFileChange {
    pub path: String,
    pub status: String,
    pub staged: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct GitOverview {
    pub is_repo: bool,
    pub branch: String,
    pub branches: Vec<String>,
    pub changes: Vec<GitFileChange>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct GitCommitNode {
    pub hash: String,
    pub short_hash: String,
    pub parents: Vec<String>,
    pub refs: Vec<String>,
    pub author: String,
    pub rel_time: String,
    pub subject: String,
    pub lane: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct GitDiffPair {
    pub file: String,
    pub original: String,
    pub modified: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GhWorkflowRun {
    pub database_id: u64,
    pub display_title: String,
    pub name: String,
    pub status: String,
    pub conclusion: Option<String>,
    pub head_branch: String,
    pub event: String,
    pub created_at: String,
    pub url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GhWorkflowDef {
    pub id: u64,
    pub name: String,
    pub path: String,
    pub state: String,
}

async fn run_git(root: &Path, args: &[&str]) -> Result<String, String> {
    let out = Command::new("git")
        .args(args)
        .current_dir(root)
        .output()
        .await
        .map_err(|e| format!("Failed to invoke git: {e}"))?;

    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(if err.is_empty() {
            format!("git {} exited with {}", args.join(" "), out.status)
        } else {
            err
        });
    }
    Ok(String::from_utf8_lossy(&out.stdout).to_string())
}

pub async fn git_overview(root: &Path) -> GitOverview {
    let Ok(inside) = run_git(root, &["rev-parse", "--is-inside-work-tree"]).await else {
        return GitOverview {
            is_repo: false,
            branch: String::new(),
            branches: Vec::new(),
            changes: Vec::new(),
            error: Some("Not a Git repository.".to_string()),
        };
    };
    if inside.trim() != "true" {
        return GitOverview {
            is_repo: false,
            branch: String::new(),
            branches: Vec::new(),
            changes: Vec::new(),
            error: Some("Not inside a Git work tree.".to_string()),
        };
    }

    let branch = run_git(root, &["rev-parse", "--abbrev-ref", "HEAD"])
        .await
        .map(|s| s.trim().to_string())
        .unwrap_or_else(|_| "HEAD".to_string());

    let branches = run_git(root, &["branch", "--format=%(refname:short)"])
        .await
        .map(|s| {
            s.lines()
                .map(|l| l.trim().to_string())
                .filter(|l| !l.is_empty())
                .collect()
        })
        .unwrap_or_default();

    let status_out = run_git(root, &["status", "--porcelain=v1"])
        .await
        .unwrap_or_default();

    let mut changes = Vec::new();
    for line in status_out.lines() {
        if line.len() < 4 {
            continue;
        }
        let x = line.chars().next().unwrap_or(' ');
        let y = line.chars().nth(1).unwrap_or(' ');
        let path = line[3..].trim().to_string();

        if x != ' ' && x != '?' {
            changes.push(GitFileChange {
                path: path.clone(),
                status: format!("{x}"),
                staged: true,
            });
        }
        if y != ' ' {
            changes.push(GitFileChange {
                path,
                status: if y == '?' {
                    "U".to_string()
                } else {
                    format!("{y}")
                },
                staged: false,
            });
        }
    }

    GitOverview {
        is_repo: true,
        branch,
        branches,
        changes,
        error: None,
    }
}

pub async fn git_graph(root: &Path, limit: usize) -> Result<Vec<GitCommitNode>, String> {
    let lim = limit.clamp(10, 80).to_string();
    let raw = run_git(
        root,
        &[
            "log",
            "--all",
            "--topo-order",
            "--format=%H%x1f%P%x1f%D%x1f%an%x1f%ar%x1f%s",
            "-n",
            &lim,
        ],
    )
    .await?;

    let mut nodes = Vec::new();
    let mut lane_map: HashMap<String, usize> = HashMap::new();
    let mut next_lane = 0usize;

    for line in raw.lines() {
        let parts: Vec<&str> = line.split('\x1f').collect();
        if parts.len() < 6 {
            continue;
        }
        let hash = parts[0].trim().to_string();
        let short_hash = hash.chars().take(7).collect();
        let parents: Vec<String> = parts[1].split_whitespace().map(|s| s.to_string()).collect();
        let refs: Vec<String> = parts[2]
            .split(',')
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();
        let author = parts[3].trim().to_string();
        let rel_time = parts[4].trim().to_string();
        let subject = parts[5].trim().to_string();

        let lane = if let Some(&existing) = lane_map.get(&hash) {
            existing
        } else {
            let l = next_lane;
            next_lane = (next_lane + 1) % 6;
            l
        };

        if let Some(first_parent) = parents.first() {
            lane_map.entry(first_parent.clone()).or_insert(lane);
        }
        for (idx, p) in parents.iter().enumerate().skip(1) {
            lane_map.entry(p.clone()).or_insert((lane + idx) % 6);
        }

        nodes.push(GitCommitNode {
            hash,
            short_hash,
            parents,
            refs,
            author,
            rel_time,
            subject,
            lane,
        });
    }

    Ok(nodes)
}

pub async fn git_diff(root: &Path, file: &str, staged: bool) -> Result<String, String> {
    let mut args = vec!["diff"];
    if staged {
        args.push("--cached");
    }
    args.push("--");
    args.push(file);
    let out = run_git(root, &args).await?;
    Ok(truncate_bounded(&out, 16_384))
}

/// Returns `HEAD` vs working-tree file contents for side-by-side diffing.
pub async fn git_diff_pair(root: &Path, file: &str) -> Result<GitDiffPair, String> {
    let git_rel = file.replace('\\', "/");
    let spec = format!("HEAD:{git_rel}");
    let original = run_git(root, &["show", &spec]).await.unwrap_or_default();
    let full_path = root.join(file);
    let modified = std::fs::read_to_string(&full_path).unwrap_or_default();

    Ok(GitDiffPair {
        file: file.to_string(),
        original: truncate_bounded(&original, 256_000),
        modified: truncate_bounded(&modified, 256_000),
    })
}

pub async fn git_stage(root: &Path, file: &str) -> Result<(), String> {
    run_git(root, &["add", "--", file]).await.map(|_| ())
}

pub async fn git_unstage(root: &Path, file: &str) -> Result<(), String> {
    run_git(root, &["restore", "--staged", "--", file])
        .await
        .map(|_| ())
}

pub async fn git_discard(root: &Path, file: &str) -> Result<(), String> {
    run_git(root, &["checkout", "--", file]).await.map(|_| ())
}

pub async fn git_commit(root: &Path, message: &str) -> Result<String, String> {
    let msg = message.trim();
    if msg.is_empty() {
        return Err("Commit message cannot be empty.".to_string());
    }
    run_git(root, &["commit", "-m", msg]).await
}

pub async fn git_pull(root: &Path) -> Result<String, String> {
    run_git(root, &["pull"]).await
}

pub async fn git_push(root: &Path) -> Result<String, String> {
    run_git(root, &["push"]).await
}

pub async fn git_checkout(root: &Path, branch: &str, create: bool) -> Result<String, String> {
    let b = branch.trim();
    if b.is_empty() {
        return Err("Branch name cannot be empty.".to_string());
    }
    if create {
        run_git(root, &["checkout", "-b", b]).await
    } else {
        run_git(root, &["checkout", b]).await
    }
}

pub async fn gh_list_workflows(root: &Path) -> Result<Vec<GhWorkflowRun>, String> {
    let out = Command::new("gh")
        .args([
            "run",
            "list",
            "--limit",
            "15",
            "--json",
            "databaseId,displayTitle,name,status,conclusion,headBranch,event,createdAt,url",
        ])
        .current_dir(root)
        .output()
        .await
        .map_err(|e| format!("gh CLI unavailable: {e}"))?;

    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }

    serde_json::from_slice(&out.stdout).map_err(|e| format!("Failed parsing gh workflow JSON: {e}"))
}

pub async fn gh_rerun_workflow(root: &Path, run_id: u64) -> Result<String, String> {
    let out = Command::new("gh")
        .args(["run", "rerun", &run_id.to_string()])
        .current_dir(root)
        .output()
        .await
        .map_err(|e| format!("Failed invoking gh run rerun: {e}"))?;

    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    Ok(format!("Triggered rerun for workflow #{run_id}"))
}

pub async fn gh_list_workflow_defs(root: &Path) -> Result<Vec<GhWorkflowDef>, String> {
    let out = Command::new("gh")
        .args(["workflow", "list", "--json", "id,name,path,state"])
        .current_dir(root)
        .output()
        .await
        .map_err(|e| format!("gh workflow list failed: {e}"))?;

    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    serde_json::from_slice(&out.stdout)
        .map_err(|e| format!("Failed parsing gh workflow definitions: {e}"))
}

pub async fn gh_dispatch_workflow(
    root: &Path,
    workflow_id: u64,
    branch: &str,
) -> Result<String, String> {
    let mut args = vec![
        "workflow".to_string(),
        "run".to_string(),
        workflow_id.to_string(),
    ];
    if !branch.trim().is_empty() {
        args.push("--ref".to_string());
        args.push(branch.trim().to_string());
    }
    let out = Command::new("gh")
        .args(&args)
        .current_dir(root)
        .output()
        .await
        .map_err(|e| format!("Failed dispatching workflow: {e}"))?;

    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    Ok(format!("Dispatched workflow #{workflow_id}"))
}

pub async fn gh_view_run_logs(root: &Path, run_id: u64) -> Result<String, String> {
    let out = Command::new("gh")
        .args(["run", "view", &run_id.to_string(), "--log"])
        .current_dir(root)
        .output()
        .await
        .map_err(|e| format!("Failed fetching run logs: {e}"))?;

    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    let text = String::from_utf8_lossy(&out.stdout).to_string();
    Ok(truncate_bounded(&text, 16_384))
}

#[derive(Debug, Clone, Serialize)]
pub struct FileDiffHunks {
    pub added: Vec<u32>,
    pub modified: Vec<u32>,
    pub deleted: Vec<u32>,
}

/// Parses `git diff -U0` into per-line added/modified/deleted markers for CodeMirror gutter.
pub async fn git_file_hunks(root: &Path, file_path: &Path) -> FileDiffHunks {
    let mut added = Vec::new();
    let mut modified = Vec::new();
    let mut deleted = Vec::new();

    let Ok(out) = Command::new("git")
        .args(["diff", "-U0", "--"])
        .arg(file_path)
        .current_dir(root)
        .output()
        .await
    else {
        return FileDiffHunks {
            added,
            modified,
            deleted,
        };
    };
    if !out.status.success() {
        return FileDiffHunks {
            added,
            modified,
            deleted,
        };
    }

    let text = String::from_utf8_lossy(&out.stdout);
    for line in text.lines() {
        if !line.starts_with("@@") {
            continue;
        }
        // Format: @@ -old_start[,old_count] +new_start[,new_count] @@
        let parts: Vec<&str> = line.split_whitespace().collect();
        if parts.len() < 3 {
            continue;
        }
        let old_part = parts[1].trim_start_matches('-');
        let new_part = parts[2].trim_start_matches('+');
        let old_count: u32 = old_part
            .split(',')
            .nth(1)
            .and_then(|s| s.parse().ok())
            .unwrap_or(1);
        let new_start: u32 = new_part
            .split(',')
            .next()
            .and_then(|s| s.parse().ok())
            .unwrap_or(1);
        let new_count: u32 = new_part
            .split(',')
            .nth(1)
            .and_then(|s| s.parse().ok())
            .unwrap_or(1);

        if new_count == 0 {
            deleted.push(new_start.max(1));
        } else if old_count == 0 {
            for l in new_start..(new_start + new_count) {
                added.push(l);
            }
        } else {
            for l in new_start..(new_start + new_count) {
                modified.push(l);
            }
        }
    }

    FileDiffHunks {
        added,
        modified,
        deleted,
    }
}

/// Returns concise `git blame` author & summary for a 1-based line.
pub async fn git_line_blame(root: &Path, file_path: &Path, line: u32) -> Option<String> {
    let range = format!("{line},{line}");
    let out = Command::new("git")
        .args(["blame", "-L", &range, "--porcelain", "--"])
        .arg(file_path)
        .current_dir(root)
        .output()
        .await
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let mut author = String::new();
    let mut summary = String::new();
    for l in text.lines() {
        if let Some(a) = l.strip_prefix("author ") {
            author = a.trim().to_string();
        } else if let Some(s) = l.strip_prefix("summary ") {
            summary = s.trim().to_string();
        }
    }
    if author.is_empty() {
        return None;
    }
    if author == "Not Committed Yet" {
        return Some("Uncommitted change".to_string());
    }
    Some(format!("{author} — {summary}"))
}

/// Lists or manipulates git stashes (`list`, `push`, `pop`, `apply`, `drop`).
pub async fn git_stash_action(
    root: &Path,
    action: &str,
    message: Option<&str>,
) -> Result<String, String> {
    let args: Vec<String> = match action {
        "list" => vec!["stash".into(), "list".into()],
        "push" => {
            let mut v = vec!["stash".into(), "push".into()];
            if let Some(m) = message.map(str::trim).filter(|s| !s.is_empty()) {
                v.push("-m".into());
                v.push(m.to_string());
            }
            v
        }
        "pop" => vec!["stash".into(), "pop".into()],
        "apply" => vec!["stash".into(), "apply".into()],
        "drop" => vec!["stash".into(), "drop".into()],
        _ => return Err(format!("Unsupported stash action '{action}'")),
    };
    let out = Command::new("git")
        .args(&args)
        .current_dir(root)
        .output()
        .await
        .map_err(|e| format!("Failed running git stash: {e}"))?;
    let combined = format!(
        "{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
    .trim()
    .to_string();
    if !out.status.success() {
        return Err(if combined.is_empty() {
            "git stash failed".into()
        } else {
            combined
        });
    }
    Ok(if combined.is_empty() {
        "Done.".into()
    } else {
        combined
    })
}

/// Lists git worktrees (`git worktree list`).
pub async fn git_worktree_list(root: &Path) -> Result<String, String> {
    let out = Command::new("git")
        .args(["worktree", "list"])
        .current_dir(root)
        .output()
        .await
        .map_err(|e| format!("Failed running git worktree list: {e}"))?;
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

/// Lists open pull requests via `gh pr list`.
pub async fn gh_pr_list(root: &Path) -> Result<String, String> {
    let out = Command::new("gh")
        .args(["pr", "list", "--limit", "15"])
        .current_dir(root)
        .output()
        .await
        .map_err(|e| format!("gh CLI unavailable: {e}"))?;
    let combined = format!(
        "{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
    .trim()
    .to_string();
    if !out.status.success() {
        return Err(combined);
    }
    Ok(if combined.is_empty() {
        "No open pull requests.".into()
    } else {
        combined
    })
}
