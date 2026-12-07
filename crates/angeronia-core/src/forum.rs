use crate::logging::log_event;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::Path;
use std::time::Duration;
use toml_edit::{Array, DocumentMut, InlineTable, Item, Value};

const USER_AGENT: &str = "Angeronia-IDE/0.1.0 (https://github.com/indoctrinatedrecluse/Angeronia)";
const HTTP_TIMEOUT_SECS: u64 = 8;

/// A configurable crate registry source in The Forum.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CrateSource {
    pub id: String,
    pub name: String,
    pub api_base: String,
    pub docs_base: String,
    pub official: bool,
    pub enabled: bool,
}

/// Official channels pre-configured out of the box.
pub fn default_sources() -> Vec<CrateSource> {
    vec![CrateSource {
        id: "crates-io".to_string(),
        name: "crates.io (Official)".to_string(),
        api_base: "https://crates.io/api/v1".to_string(),
        docs_base: "https://docs.rs".to_string(),
        official: true,
        enabled: true,
    }]
}

#[derive(Debug, Clone, Serialize)]
pub struct CrateSummary {
    pub name: String,
    pub max_version: String,
    pub description: String,
    pub downloads: u64,
    pub crates_io_url: String,
    pub docs_rs_url: String,
    pub repository: Option<String>,
    pub source_name: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct CrateDetail {
    pub name: String,
    pub max_version: String,
    pub description: String,
    pub versions: Vec<String>,
    pub features: HashMap<String, Vec<String>>,
    pub crates_io_url: String,
    pub docs_rs_url: String,
    pub repository: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct InstalledCrate {
    pub name: String,
    pub version: String,
    pub features: Vec<String>,
    pub dev: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct DepGraphNode {
    pub id: String,
    pub name: String,
    pub version: String,
    pub depth: u8,
}

#[derive(Debug, Clone, Serialize)]
pub struct DepGraphEdge {
    pub from: String,
    pub to: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct DepGraphData {
    pub nodes: Vec<DepGraphNode>,
    pub edges: Vec<DepGraphEdge>,
}

/// Builds a bounded dependency graph from `cargo_metadata` (workspace roots + direct + 1-hop deps).
pub fn workspace_dependency_graph(root: &Path) -> Result<DepGraphData, String> {
    let manifest = root.join("Cargo.toml");
    if !manifest.exists() {
        return Ok(DepGraphData {
            nodes: Vec::new(),
            edges: Vec::new(),
        });
    }

    let meta = cargo_metadata::MetadataCommand::new()
        .manifest_path(&manifest)
        .exec()
        .map_err(|e| format!("Failed resolving Cargo dependency graph: {e}"))?;

    let mut pkg_by_id = HashMap::new();
    for p in &meta.packages {
        pkg_by_id.insert(p.id.repr.clone(), p);
    }

    let workspace_ids: std::collections::HashSet<String> = meta
        .workspace_members
        .iter()
        .map(|m| m.repr.clone())
        .collect();

    let mut nodes = Vec::new();
    let mut seen_nodes = std::collections::HashSet::new();
    let mut edges = Vec::new();

    if let Some(resolve) = &meta.resolve {
        for rnode in &resolve.nodes {
            if !workspace_ids.contains(&rnode.id.repr) {
                continue;
            }
            if let Some(pkg) = pkg_by_id.get(&rnode.id.repr)
                && seen_nodes.insert(pkg.name.to_string())
            {
                nodes.push(DepGraphNode {
                    id: pkg.name.to_string(),
                    name: pkg.name.to_string(),
                    version: pkg.version.to_string(),
                    depth: 0,
                });
            }

            let from_name = pkg_by_id
                .get(&rnode.id.repr)
                .map(|p| p.name.to_string())
                .unwrap_or_default();

            for dep in &rnode.deps {
                if let Some(dpkg) = pkg_by_id.get(&dep.pkg.repr) {
                    let dep_name = dpkg.name.to_string();
                    edges.push(DepGraphEdge {
                        from: from_name.clone(),
                        to: dep_name.clone(),
                    });
                    if seen_nodes.insert(dep_name.clone()) && nodes.len() < 36 {
                        nodes.push(DepGraphNode {
                            id: dep_name.clone(),
                            name: dep_name,
                            version: dpkg.version.to_string(),
                            depth: if workspace_ids.contains(&dep.pkg.repr) {
                                0
                            } else {
                                1
                            },
                        });
                    }
                }
            }
        }
    }

    Ok(DepGraphData { nodes, edges })
}

fn build_http_client() -> Result<Client, String> {
    Client::builder()
        .user_agent(USER_AGENT)
        .timeout(Duration::from_secs(HTTP_TIMEOUT_SECS))
        .build()
        .map_err(|e| format!("Failed to initialize HTTP client: {e}"))
}

/// Validates a registry source URL (HTTPS required except localhost).
pub fn validate_source_url(url: &str) -> Result<(), String> {
    let trimmed = url.trim();
    if trimmed.starts_with("https://")
        || trimmed.starts_with("http://localhost")
        || trimmed.starts_with("http://127.0.0.1")
    {
        Ok(())
    } else {
        Err("Registry URL must use https:// (or http://localhost for local mirrors).".to_string())
    }
}

/// Validates a Cargo crate name to prevent invalid or injected manifest keys.
pub fn validate_crate_name(name: &str) -> Result<(), String> {
    if name.is_empty() || name.len() > 64 {
        return Err("Crate name must be between 1 and 64 characters.".to_string());
    }
    let mut chars = name.chars();
    let first = chars.next().unwrap_or('_');
    if !first.is_ascii_alphabetic() {
        return Err("Crate name must start with an ASCII letter.".to_string());
    }
    if !chars.all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-') {
        return Err("Crate name may only contain ASCII letters, digits, '-' or '_'.".to_string());
    }
    Ok(())
}

/// Searches enabled crate sources for matching packages.
pub async fn search_crates(
    query: &str,
    sources: &[CrateSource],
) -> Result<Vec<CrateSummary>, String> {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return Ok(Vec::new());
    }

    let client = build_http_client()?;
    let active_sources: Vec<&CrateSource> = sources.iter().filter(|s| s.enabled).collect();
    if active_sources.is_empty() {
        return Err("No crate sources are enabled in The Forum.".to_string());
    }

    let mut results = Vec::new();
    let mut last_err: Option<String> = None;

    for src in active_sources {
        if let Err(e) = validate_source_url(&src.api_base) {
            last_err = Some(e);
            continue;
        }

        let url = format!("{}/crates", src.api_base.trim_end_matches('/'));
        let resp = match client
            .get(&url)
            .query(&[("q", trimmed), ("per_page", "20")])
            .send()
            .await
        {
            Ok(r) => r,
            Err(e) => {
                let msg = format!("Search request to {} failed: {e}", src.name);
                log_event("WARN", "forum", &msg);
                last_err = Some(msg);
                continue;
            }
        };

        if !resp.status().is_success() {
            let msg = format!("{} returned HTTP {}", src.name, resp.status());
            log_event("WARN", "forum", &msg);
            last_err = Some(msg);
            continue;
        }

        let body: serde_json::Value = match resp.json().await {
            Ok(v) => v,
            Err(e) => {
                let msg = format!("Invalid JSON from {}: {e}", src.name);
                log_event("WARN", "forum", &msg);
                last_err = Some(msg);
                continue;
            }
        };

        if let Some(arr) = body.get("crates").and_then(|c| c.as_array()) {
            for item in arr {
                let Some(name) = item.get("name").and_then(|v| v.as_str()) else {
                    continue;
                };
                let max_version = item
                    .get("max_stable_version")
                    .or_else(|| item.get("max_version"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("0.0.0")
                    .to_string();
                let description = item
                    .get("description")
                    .and_then(|v| v.as_str())
                    .unwrap_or("No description provided.")
                    .to_string();
                let downloads = item.get("downloads").and_then(|v| v.as_u64()).unwrap_or(0);
                let repository = item
                    .get("repository")
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string());
                let docs_base = src.docs_base.trim_end_matches('/');

                results.push(CrateSummary {
                    name: name.to_string(),
                    max_version: max_version.clone(),
                    description,
                    downloads,
                    crates_io_url: format!("https://crates.io/crates/{name}"),
                    docs_rs_url: format!("{docs_base}/{name}/{max_version}"),
                    repository,
                    source_name: src.name.clone(),
                });
            }
        }
    }

    if results.is_empty()
        && let Some(err) = last_err
    {
        return Err(err);
    }

    Ok(results)
}

/// Fetches detailed versions and feature flags for a crate from the primary enabled source.
pub async fn get_crate_detail(name: &str, sources: &[CrateSource]) -> Result<CrateDetail, String> {
    validate_crate_name(name)?;
    let src = sources
        .iter()
        .find(|s| s.enabled)
        .ok_or_else(|| "No enabled crate source configured.".to_string())?;
    validate_source_url(&src.api_base)?;

    let client = build_http_client()?;
    let url = format!("{}/crates/{name}", src.api_base.trim_end_matches('/'));
    let resp = client
        .get(&url)
        .send()
        .await
        .map_err(|e| format!("Failed to fetch crate details: {e}"))?;

    if !resp.status().is_success() {
        return Err(format!(
            "Registry returned HTTP {} for '{name}'",
            resp.status()
        ));
    }

    let body: serde_json::Value = resp
        .json()
        .await
        .map_err(|e| format!("Invalid JSON response for '{name}': {e}"))?;

    let krate = body
        .get("crate")
        .ok_or_else(|| "Malformed registry response: missing 'crate' field".to_string())?;
    let max_version = krate
        .get("max_stable_version")
        .or_else(|| krate.get("max_version"))
        .and_then(|v| v.as_str())
        .unwrap_or("0.0.0")
        .to_string();
    let description = krate
        .get("description")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let repository = krate
        .get("repository")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());

    let mut versions = Vec::new();
    let mut features = HashMap::new();

    if let Some(vers) = body.get("versions").and_then(|v| v.as_array()) {
        for v in vers {
            if v.get("yanked").and_then(|y| y.as_bool()) == Some(true) {
                continue;
            }
            if let Some(num) = v.get("num").and_then(|n| n.as_str()) {
                if versions.is_empty()
                    && let Some(fmap) = v.get("features").and_then(|f| f.as_object())
                {
                    for (fk, fv) in fmap {
                        let deps = fv
                            .as_array()
                            .map(|arr| {
                                arr.iter()
                                    .filter_map(|x| x.as_str().map(|s| s.to_string()))
                                    .collect()
                            })
                            .unwrap_or_default();
                        features.insert(fk.clone(), deps);
                    }
                }
                versions.push(num.to_string());
                if versions.len() >= 15 {
                    break;
                }
            }
        }
    }

    let safe_docs_base = if validate_source_url(&src.docs_base).is_ok() {
        src.docs_base.trim_end_matches('/')
    } else {
        "https://docs.rs"
    };
    Ok(CrateDetail {
        name: name.to_string(),
        max_version: max_version.clone(),
        description,
        versions,
        features,
        crates_io_url: format!("https://crates.io/crates/{name}"),
        docs_rs_url: format!("{safe_docs_base}/{name}/{max_version}"),
        repository,
    })
}

/// Lists installed dependencies from `Cargo.toml` using `toml_edit`.
pub fn list_installed_crates(root: &Path) -> Result<Vec<InstalledCrate>, String> {
    let manifest = root.join("Cargo.toml");
    if !manifest.exists() {
        return Ok(Vec::new());
    }
    let raw =
        fs::read_to_string(&manifest).map_err(|e| format!("Failed to read Cargo.toml: {e}"))?;
    let doc: DocumentMut = raw
        .parse()
        .map_err(|e| format!("Failed to parse Cargo.toml: {e}"))?;

    let mut installed = Vec::new();
    collect_deps_from_table(doc.get("dependencies"), false, &mut installed);
    collect_deps_from_table(doc.get("dev-dependencies"), true, &mut installed);
    Ok(installed)
}

fn collect_deps_from_table(item: Option<&Item>, dev: bool, out: &mut Vec<InstalledCrate>) {
    let Some(table) = item.and_then(|i| i.as_table()) else {
        return;
    };
    for (name, val) in table.iter() {
        let mut version = "*".to_string();
        let mut features = Vec::new();

        if let Some(s) = val.as_str() {
            version = s.to_string();
        } else if let Some(t) = val.as_inline_table() {
            if let Some(v) = t.get("version").and_then(|x| x.as_str()) {
                version = v.to_string();
            }
            if let Some(arr) = t.get("features").and_then(|x| x.as_array()) {
                features = arr
                    .iter()
                    .filter_map(|x| x.as_str().map(|s| s.to_string()))
                    .collect();
            }
        } else if let Some(t) = val.as_table() {
            if let Some(v) = t.get("version").and_then(|x| x.as_str()) {
                version = v.to_string();
            }
            if let Some(arr) = t.get("features").and_then(|x| x.as_array()) {
                features = arr
                    .iter()
                    .filter_map(|x| x.as_str().map(|s| s.to_string()))
                    .collect();
            }
        }

        out.push(InstalledCrate {
            name: name.to_string(),
            version,
            features,
            dev,
        });
    }
}

/// Safely adds or updates a dependency in `Cargo.toml` while preserving comments/formatting.
pub fn install_crate_in_manifest(
    root: &Path,
    name: &str,
    version: &str,
    features: &[String],
    dev: bool,
) -> Result<(), String> {
    validate_crate_name(name)?;
    let ver = version.trim();
    if ver.is_empty() || ver.len() > 32 {
        return Err("Invalid crate version string.".to_string());
    }

    let manifest = root.join("Cargo.toml");
    if !manifest.exists() {
        return Err("No Cargo.toml found in workspace root.".to_string());
    }

    let raw =
        fs::read_to_string(&manifest).map_err(|e| format!("Failed to read Cargo.toml: {e}"))?;
    let mut doc: DocumentMut = raw
        .parse()
        .map_err(|e| format!("Failed to parse Cargo.toml: {e}"))?;

    let section = if dev {
        "dev-dependencies"
    } else {
        "dependencies"
    };
    if doc.get(section).is_none() {
        doc[section] = Item::Table(toml_edit::Table::new());
    }

    if features.is_empty() {
        doc[section][name] = Item::Value(Value::from(ver));
    } else {
        let mut inline = InlineTable::new();
        inline.insert("version", Value::from(ver));
        let mut arr = Array::new();
        for f in features {
            let trimmed = f.trim();
            if !trimmed.is_empty() {
                arr.push(trimmed);
            }
        }
        inline.insert("features", Value::Array(arr));
        doc[section][name] = Item::Value(Value::InlineTable(inline));
    }

    fs::write(&manifest, doc.to_string())
        .map_err(|e| format!("Failed to write Cargo.toml: {e}"))?;
    log_event(
        "INFO",
        "forum",
        &format!("Installed {name} = \"{ver}\" into {section}"),
    );
    Ok(())
}

/// Safely removes a dependency from `Cargo.toml`.
pub fn remove_crate_from_manifest(root: &Path, name: &str, dev: bool) -> Result<(), String> {
    validate_crate_name(name)?;
    let manifest = root.join("Cargo.toml");
    let raw =
        fs::read_to_string(&manifest).map_err(|e| format!("Failed to read Cargo.toml: {e}"))?;
    let mut doc: DocumentMut = raw
        .parse()
        .map_err(|e| format!("Failed to parse Cargo.toml: {e}"))?;

    let section = if dev {
        "dev-dependencies"
    } else {
        "dependencies"
    };
    if let Some(tbl) = doc.get_mut(section).and_then(|s| s.as_table_mut()) {
        tbl.remove(name);
    }

    fs::write(&manifest, doc.to_string())
        .map_err(|e| format!("Failed to write Cargo.toml: {e}"))?;
    log_event("INFO", "forum", &format!("Removed {name} from {section}"));
    Ok(())
}

/// Checks for outdated/updatable crates via `cargo outdated` or `cargo update --dry-run`.
pub async fn check_outdated_crates(root: &Path) -> Result<String, String> {
    let outdated = tokio::process::Command::new("cargo")
        .args(["outdated", "--root-deps-only"])
        .current_dir(root)
        .output()
        .await;
    if let Ok(out) = outdated
        && out.status.success()
    {
        return Ok(String::from_utf8_lossy(&out.stdout).trim().to_string());
    }

    let dry = tokio::process::Command::new("cargo")
        .args(["update", "--dry-run"])
        .current_dir(root)
        .output()
        .await
        .map_err(|e| format!("Failed to run cargo update --dry-run: {e}"))?;
    let combined = format!(
        "{}\n{}",
        String::from_utf8_lossy(&dry.stdout),
        String::from_utf8_lossy(&dry.stderr)
    )
    .trim()
    .to_string();
    Ok(if combined.is_empty() {
        "All Cargo.lock dependencies are up to date.".to_string()
    } else {
        combined
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_crate_names_strictly() {
        assert!(validate_crate_name("serde_json").is_ok());
        assert!(validate_crate_name("tokio").is_ok());
        assert!(validate_crate_name("").is_err());
        assert!(validate_crate_name("123bad").is_err());
        assert!(validate_crate_name("bad;injection").is_err());
    }

    #[test]
    fn installs_and_removes_crate_preserving_comments() {
        let dir = std::env::temp_dir().join("angeronia-forum-test");
        let _ = fs::create_dir_all(&dir);
        let manifest = dir.join("Cargo.toml");
        fs::write(
            &manifest,
            "# Keep this comment\n[package]\nname = \"demo\"\nversion = \"0.1.0\"\n\n[dependencies]\n",
        )
        .unwrap();

        install_crate_in_manifest(&dir, "serde", "1.0", &["derive".to_string()], false).unwrap();
        let updated = fs::read_to_string(&manifest).unwrap();
        assert!(updated.contains("# Keep this comment"));
        assert!(updated.contains("serde"));

        let list = list_installed_crates(&dir).unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].name, "serde");

        remove_crate_from_manifest(&dir, "serde", false).unwrap();
        let after_rm = list_installed_crates(&dir).unwrap();
        assert!(after_rm.is_empty());
        let _ = fs::remove_dir_all(&dir);
    }
}
