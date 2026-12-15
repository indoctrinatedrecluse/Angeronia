use crate::logging::truncate_bounded;
use serde::Serialize;
use std::collections::{BTreeSet, HashMap};
use std::path::Path;
use std::time::Duration;
use tokio::process::Command;
use toml_edit::DocumentMut;
use tree_sitter::{Node, Parser};

const MAX_TOOL_OUT: usize = 16_384;

#[derive(Debug, Clone, Serialize)]
pub struct RustTraitImplItem {
    pub kind: String,
    pub label: String,
    pub line: u32,
}

#[derive(Debug, Clone, Serialize)]
pub struct UnsafeAuditItem {
    pub kind: String,
    pub snippet: String,
    pub line: u32,
}

#[derive(Debug, Clone, Serialize)]
pub struct RustStructureReport {
    pub traits_and_impls: Vec<RustTraitImplItem>,
    pub unsafe_items: Vec<UnsafeAuditItem>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ToolCommandReport {
    pub available: bool,
    pub success: bool,
    pub output: String,
}

/// Extracts traits, `impl` blocks, and `unsafe` blocks/functions using `tree-sitter-rust`.
pub fn analyze_rust_structure(source: &str) -> Result<RustStructureReport, String> {
    let mut parser = Parser::new();
    parser
        .set_language(&tree_sitter_rust::LANGUAGE.into())
        .map_err(|e| format!("Failed to load tree-sitter-rust: {e}"))?;

    let tree = parser
        .parse(source, None)
        .ok_or_else(|| "Failed to parse Rust source".to_string())?;

    let mut traits_and_impls = Vec::new();
    let mut unsafe_items = Vec::new();
    walk_node(
        tree.root_node(),
        source.as_bytes(),
        &mut traits_and_impls,
        &mut unsafe_items,
    );

    Ok(RustStructureReport {
        traits_and_impls,
        unsafe_items,
    })
}

fn walk_node(
    node: Node,
    bytes: &[u8],
    traits_and_impls: &mut Vec<RustTraitImplItem>,
    unsafe_items: &mut Vec<UnsafeAuditItem>,
) {
    let kind = node.kind();
    let line = (node.start_position().row as u32) + 1;

    if kind == "trait_item" {
        let name = node
            .child_by_field_name("name")
            .and_then(|n| n.utf8_text(bytes).ok())
            .unwrap_or("Trait");
        traits_and_impls.push(RustTraitImplItem {
            kind: "trait".to_string(),
            label: format!("trait {name}"),
            line,
        });
    } else if kind == "impl_item" {
        let header = node
            .utf8_text(bytes)
            .ok()
            .and_then(|t| t.lines().next())
            .unwrap_or("impl ...")
            .trim_end_matches('{')
            .trim()
            .to_string();
        traits_and_impls.push(RustTraitImplItem {
            kind: "impl".to_string(),
            label: header,
            line,
        });
    } else if kind == "unsafe_block" {
        let text = node
            .utf8_text(bytes)
            .unwrap_or("unsafe { ... }")
            .lines()
            .next()
            .unwrap_or("unsafe { ... }")
            .trim()
            .to_string();
        unsafe_items.push(UnsafeAuditItem {
            kind: "unsafe block".to_string(),
            snippet: truncate_bounded(&text, 120),
            line,
        });
    } else if kind == "function_item"
        && let Ok(text) = node.utf8_text(bytes)
        && text.trim_start().starts_with("unsafe ")
    {
        let header = text
            .lines()
            .next()
            .unwrap_or("unsafe fn")
            .trim()
            .to_string();
        unsafe_items.push(UnsafeAuditItem {
            kind: "unsafe fn".to_string(),
            snippet: truncate_bounded(&header, 120),
            line,
        });
    }

    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        walk_node(child, bytes, traits_and_impls, unsafe_items);
    }
}

/// Runs `cargo expand` (with graceful fallback if `cargo-expand` is not installed).
pub async fn run_cargo_expand(root: &Path, item_path: Option<String>) -> ToolCommandReport {
    let mut args = vec![
        "expand".to_string(),
        "--color".to_string(),
        "never".to_string(),
    ];
    if let Some(p) = item_path
        && !p.trim().is_empty()
    {
        args.push(p.trim().to_string());
    }
    run_cargo_subtool(
        root,
        &args,
        "cargo-expand is not installed. Install with: cargo install cargo-expand",
    )
    .await
}

/// Runs `cargo audit` (with graceful fallback if `cargo-audit` is not installed).
pub async fn run_cargo_audit(root: &Path) -> ToolCommandReport {
    run_cargo_subtool(
        root,
        &["audit".to_string()],
        "cargo-audit is not installed. Install with: cargo install cargo-audit",
    )
    .await
}

/// Runs `cargo bench` with timeout protection.
pub async fn run_cargo_bench(root: &Path) -> ToolCommandReport {
    run_cargo_subtool(
        root,
        &["bench".to_string(), "--no-fail-fast".to_string()],
        "cargo bench failed to launch.",
    )
    .await
}

async fn run_cargo_subtool(root: &Path, args: &[String], missing_hint: &str) -> ToolCommandReport {
    let fut = Command::new("cargo").args(args).current_dir(root).output();
    match tokio::time::timeout(Duration::from_secs(30), fut).await {
        Ok(Ok(out)) => {
            let stdout = String::from_utf8_lossy(&out.stdout);
            let stderr = String::from_utf8_lossy(&out.stderr);
            let combined = format!("{stdout}\n{stderr}").trim().to_string();

            if !out.status.success() && combined.contains("no such command") {
                return ToolCommandReport {
                    available: false,
                    success: false,
                    output: missing_hint.to_string(),
                };
            }

            ToolCommandReport {
                available: true,
                success: out.status.success(),
                output: truncate_bounded(&combined, MAX_TOOL_OUT),
            }
        }
        Ok(Err(e)) => ToolCommandReport {
            available: false,
            success: false,
            output: format!("Failed to invoke cargo: {e}"),
        },
        Err(_) => ToolCommandReport {
            available: true,
            success: false,
            output: "Cargo tool timed out after 30s.".to_string(),
        },
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct BorrowExplanation {
    pub error_code: Option<String>,
    pub category: String,
    pub guidance: String,
    pub rustc_explain: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct UnusedDepsReport {
    pub available: bool,
    pub success: bool,
    pub method: String,
    pub unused: Vec<String>,
    pub used: Vec<String>,
    pub output: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct FileCoverage {
    pub file: String,
    pub percent: f64,
    pub covered_lines: Vec<u32>,
    pub uncovered_lines: Vec<u32>,
}

#[derive(Debug, Clone, Serialize)]
pub struct CoverageReport {
    pub available: bool,
    pub success: bool,
    pub total_percent: f64,
    pub files: Vec<FileCoverage>,
    pub output: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct FlamegraphReport {
    pub available: bool,
    pub success: bool,
    pub svg_path: Option<String>,
    pub svg_content: Option<String>,
    pub output: String,
}

/// Runs `rustc --explain E0xxx` to retrieve the official compiler explanation.
pub async fn explain_error_code(code: &str) -> ToolCommandReport {
    let normalized = code.trim().to_ascii_uppercase();
    let valid = normalized.starts_with('E')
        && normalized.len() == 5
        && normalized[1..].chars().all(|c| c.is_ascii_digit());
    if !valid {
        return ToolCommandReport {
            available: true,
            success: false,
            output: format!(
                "Invalid Rust error code '{code}'. Expected format like E0382 or E0502."
            ),
        };
    }

    let fut = Command::new("rustc")
        .args(["--explain", &normalized])
        .output();
    match tokio::time::timeout(Duration::from_secs(10), fut).await {
        Ok(Ok(out)) => {
            let stdout = String::from_utf8_lossy(&out.stdout);
            let stderr = String::from_utf8_lossy(&out.stderr);
            let combined = format!("{stdout}\n{stderr}").trim().to_string();
            ToolCommandReport {
                available: true,
                success: out.status.success(),
                output: truncate_bounded(&combined, MAX_TOOL_OUT),
            }
        }
        Ok(Err(e)) => ToolCommandReport {
            available: false,
            success: false,
            output: format!("Failed to invoke rustc: {e}"),
        },
        Err(_) => ToolCommandReport {
            available: true,
            success: false,
            output: "rustc --explain timed out.".to_string(),
        },
    }
}

/// Analyzes a borrow-checker / lifetime diagnostic message and fetches `rustc --explain` if an error code is present.
pub async fn analyze_borrow_diagnostic(message: &str) -> BorrowExplanation {
    let re_code = regex::Regex::new(r"\b(E\d{4})\b").ok();
    let error_code = re_code
        .as_ref()
        .and_then(|re| re.find(message))
        .map(|m| m.as_str().to_string());

    let lower = message.to_ascii_lowercase();
    let (category, guidance) = if lower.contains("does not live long enough") {
        (
            "Lifetime Scope Mismatch",
            "A reference outlives the value it borrows. Bind the owned value in an outer scope, return owned data (String/Vec) instead of a reference, or clone before moving into a closure/task.",
        )
    } else if lower.contains("cannot borrow") && lower.contains("as mutable") {
        (
            "Aliasing Violation (Mutable + Shared/Mutable)",
            "Rust enforces exclusive &mut access. End the earlier borrow's scope before taking &mut, split struct fields into disjoint borrows, or use interior mutability (RefCell/Mutex) if dynamic borrowing is required.",
        )
    } else if lower.contains("moved value") || lower.contains("use of moved value") {
        (
            "Use After Move",
            "Ownership was transferred before this line. Pass a reference (&T) instead of moving T, borrow .as_ref()/.as_deref(), or .clone() if ownership is required in multiple places.",
        )
    } else if lower.contains("cannot move out of") {
        (
            "Partial Move / Borrowed Move",
            "Cannot move a field out of a borrowed reference or Drop type. Use std::mem::take, std::mem::replace, .clone(), or match by reference.",
        )
    } else if lower.contains("cannot be sent between threads safely")
        || lower.contains("send")
        || lower.contains("sync")
    {
        (
            "Thread Safety (Send / Sync)",
            "An async task or thread boundary captured a !Send or !Sync type (like Rc or RefCell). Replace Rc with Arc, RefCell with Mutex/RwLock, or drop the guard before an .await.",
        )
    } else {
        (
            "Compiler Diagnostic",
            "Inspect the highlighted span and ownership/lifetime bounds. Use `rustc --explain` below for canonical examples.",
        )
    };

    let rustc_explain = if let Some(ref code) = error_code {
        explain_error_code(code).await.output
    } else {
        String::new()
    };

    BorrowExplanation {
        error_code,
        category: category.to_string(),
        guidance: guidance.to_string(),
        rustc_explain,
    }
}

/// Emits Assembly, MIR, or LLVM-IR via `cargo-show-asm` (if a symbol & cargo-asm are present) or `rustc --emit=...`.
pub async fn emit_rust_ir(
    root: Option<&Path>,
    source: &str,
    symbol: Option<&str>,
    kind: &str,
) -> ToolCommandReport {
    let emit_kind = match kind {
        "asm" | "mir" | "llvm-ir" => kind,
        _ => {
            return ToolCommandReport {
                available: true,
                success: false,
                output: format!(
                    "Unsupported IR kind '{kind}'. Expected 'asm', 'mir', or 'llvm-ir'."
                ),
            };
        }
    };

    // If workspace root and symbol are given, try cargo-show-asm first
    if let (Some(ws_root), Some(sym)) = (root, symbol.map(str::trim).filter(|s| !s.is_empty())) {
        let flag = match emit_kind {
            "asm" => "--rust",
            "mir" => "--mir",
            "llvm-ir" => "--llvm",
            _ => "--rust",
        };
        let rep = run_cargo_subtool(
            ws_root,
            &["asm".to_string(), flag.to_string(), sym.to_string()],
            "",
        )
        .await;
        if rep.available && rep.success {
            return rep;
        }
    }

    // Fallback: direct `rustc --edition 2024 --crate-type lib --emit=<kind> -O -o -`
    let tmp_path = std::env::temp_dir().join(format!(
        "angeronia_ir_{}_{}.rs",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));
    if let Err(e) = tokio::fs::write(&tmp_path, source).await {
        return ToolCommandReport {
            available: false,
            success: false,
            output: format!("Failed to write temp Rust source: {e}"),
        };
    }

    let emit_arg = format!("--emit={emit_kind}");
    let fut = Command::new("rustc")
        .args([
            "--edition",
            "2024",
            "--crate-type",
            "lib",
            "-O",
            &emit_arg,
            "-o",
            "-",
        ])
        .arg(&tmp_path)
        .output();

    let res = tokio::time::timeout(Duration::from_secs(20), fut).await;
    let _ = tokio::fs::remove_file(&tmp_path).await;

    match res {
        Ok(Ok(out)) => {
            let stdout = String::from_utf8_lossy(&out.stdout);
            let stderr = String::from_utf8_lossy(&out.stderr);
            let combined = if stdout.trim().is_empty() {
                stderr.trim().to_string()
            } else if stderr.trim().is_empty() {
                stdout.trim().to_string()
            } else {
                format!("{stdout}\n\n--- compiler notes ---\n{stderr}")
                    .trim()
                    .to_string()
            };
            ToolCommandReport {
                available: true,
                success: out.status.success(),
                output: truncate_bounded(&combined, MAX_TOOL_OUT * 2),
            }
        }
        Ok(Err(e)) => ToolCommandReport {
            available: false,
            success: false,
            output: format!("Failed to invoke rustc: {e}"),
        },
        Err(_) => ToolCommandReport {
            available: true,
            success: false,
            output: "rustc IR emission timed out after 20s.".to_string(),
        },
    }
}

/// Runs `cargo bloat --crates -n 20` to inspect binary size contributors.
pub async fn run_cargo_bloat(root: &Path) -> ToolCommandReport {
    run_cargo_subtool(
        root,
        &[
            "bloat".to_string(),
            "--release".to_string(),
            "--crates".to_string(),
            "-n".to_string(),
            "20".to_string(),
        ],
        "cargo-bloat is not installed. Install with: cargo install cargo-bloat",
    )
    .await
}

/// Runs `cargo machete` if available, or falls back to a real `Cargo.toml` + `src/**/*.rs` dependency reference scan.
pub async fn scan_unused_deps(root: &Path) -> UnusedDepsReport {
    let machete = run_cargo_subtool(root, &["machete".to_string()], "").await;
    if machete.available {
        let mut unused = Vec::new();
        for line in machete.output.lines() {
            let trimmed = line.trim();
            if let Some(crate_name) = trimmed
                .strip_prefix("- ")
                .or_else(|| trimmed.strip_prefix("* "))
            {
                unused.push(crate_name.trim().to_string());
            }
        }
        return UnusedDepsReport {
            available: true,
            success: machete.success,
            method: "cargo-machete".to_string(),
            unused,
            used: Vec::new(),
            output: machete.output,
        };
    }

    // Real AST/Cargo.toml fallback scan
    let cargo_toml_path = root.join("Cargo.toml");
    let raw_toml = match std::fs::read_to_string(&cargo_toml_path) {
        Ok(s) => s,
        Err(e) => {
            return UnusedDepsReport {
                available: false,
                success: false,
                method: "toml-scan".to_string(),
                unused: Vec::new(),
                used: Vec::new(),
                output: format!("Failed to read Cargo.toml: {e}"),
            };
        }
    };

    let mut deps = BTreeSet::new();
    collect_deps_from_toml(&raw_toml, &mut deps);
    // Also check workspace member Cargo.toml files if present
    if let Ok(doc) = raw_toml.parse::<DocumentMut>()
        && let Some(members) = doc
            .get("workspace")
            .and_then(|w| w.get("members"))
            .and_then(|m| m.as_array())
    {
        for m in members {
            if let Some(rel) = m.as_str() {
                let member_toml = root.join(rel).join("Cargo.toml");
                if let Ok(ms) = std::fs::read_to_string(member_toml) {
                    collect_deps_from_toml(&ms, &mut deps);
                }
            }
        }
    }

    if deps.is_empty() {
        return UnusedDepsReport {
            available: true,
            success: true,
            method:
                "toml-scan (built-in fallback; install cargo-machete for deep macro resolution)"
                    .to_string(),
            unused: Vec::new(),
            used: Vec::new(),
            output: "No [dependencies] found in Cargo.toml.".to_string(),
        };
    }

    let mut rs_corpus = String::new();
    for entry in ignore::WalkBuilder::new(root)
        .hidden(true)
        .git_ignore(true)
        .build()
        .flatten()
    {
        let p = entry.path();
        if p.extension().and_then(|e| e.to_str()) == Some("rs")
            && let Ok(content) = std::fs::read_to_string(p)
        {
            rs_corpus.push_str(&content);
            rs_corpus.push('\n');
        }
    }

    let mut used = Vec::new();
    let mut unused = Vec::new();
    for dep in deps {
        let ident = dep.replace('-', "_");
        let pat_use = format!("use {ident}");
        let pat_path = format!("{ident}::");
        let pat_extern = format!("extern crate {ident}");
        if rs_corpus.contains(&pat_use)
            || rs_corpus.contains(&pat_path)
            || rs_corpus.contains(&pat_extern)
        {
            used.push(dep);
        } else {
            unused.push(dep);
        }
    }

    let summary = if unused.is_empty() {
        format!(
            "All {} declared dependencies appear referenced in Rust source files (built-in scan; install `cargo install cargo-machete` for macro/feature-aware pruning).",
            used.len()
        )
    } else {
        format!(
            "Potentially unused dependencies ({}): {}\n\nReferenced ({}): {}\n\nTip: install `cargo install cargo-machete` for proc-macro & workspace-aware checks.",
            unused.len(),
            unused.join(", "),
            used.len(),
            used.join(", ")
        )
    };

    UnusedDepsReport {
        available: true,
        success: true,
        method: "built-in-ast-scan".to_string(),
        unused,
        used,
        output: summary,
    }
}

fn collect_deps_from_toml(raw: &str, out: &mut BTreeSet<String>) {
    if let Ok(doc) = raw.parse::<DocumentMut>() {
        for section in ["dependencies", "dev-dependencies", "build-dependencies"] {
            if let Some(tbl) = doc.get(section).and_then(|v| v.as_table()) {
                for (k, _) in tbl.iter() {
                    out.insert(k.to_string());
                }
            }
        }
    }
}

/// Runs `cargo semver-checks` to detect breaking public API changes.
pub async fn run_cargo_semver_checks(root: &Path) -> ToolCommandReport {
    run_cargo_subtool(
        root,
        &["semver-checks".to_string()],
        "cargo-semver-checks is not installed. Install with: cargo install cargo-semver-checks",
    )
    .await
}

/// Runs `cargo llvm-cov --json` and parses per-file covered and uncovered line numbers.
pub async fn run_cargo_llvm_cov(root: &Path) -> CoverageReport {
    let fut = Command::new("cargo")
        .args(["llvm-cov", "--json"])
        .current_dir(root)
        .output();

    match tokio::time::timeout(Duration::from_secs(60), fut).await {
        Ok(Ok(out)) => {
            let stdout = String::from_utf8_lossy(&out.stdout);
            let stderr = String::from_utf8_lossy(&out.stderr);
            if !out.status.success() && stderr.contains("no such command") {
                return CoverageReport {
                    available: false,
                    success: false,
                    total_percent: 0.0,
                    files: Vec::new(),
                    output: "cargo-llvm-cov is not installed. Install with: cargo install cargo-llvm-cov"
                        .to_string(),
                };
            }

            if let Ok(val) = serde_json::from_str::<serde_json::Value>(&stdout) {
                let mut files = Vec::new();
                let mut total_percent = 0.0;
                if let Some(data0) = val
                    .get("data")
                    .and_then(|d| d.as_array())
                    .and_then(|a| a.first())
                {
                    if let Some(pct) = data0
                        .get("totals")
                        .and_then(|t| t.get("lines"))
                        .and_then(|l| l.get("percent"))
                        .and_then(|p| p.as_f64())
                    {
                        total_percent = pct;
                    }
                    if let Some(file_arr) = data0.get("files").and_then(|f| f.as_array()) {
                        for f in file_arr {
                            let filename = f
                                .get("filename")
                                .and_then(|s| s.as_str())
                                .unwrap_or_default()
                                .to_string();
                            let pct = f
                                .get("summary")
                                .and_then(|s| s.get("lines"))
                                .and_then(|l| l.get("percent"))
                                .and_then(|p| p.as_f64())
                                .unwrap_or(0.0);

                            let mut line_hits: HashMap<u32, bool> = HashMap::new();
                            if let Some(segments) = f.get("segments").and_then(|s| s.as_array()) {
                                for seg in segments {
                                    if let Some(arr) = seg.as_array()
                                        && arr.len() >= 4
                                        && let (Some(line), Some(count), Some(has_count)) =
                                            (arr[0].as_u64(), arr[2].as_u64(), arr[3].as_bool())
                                        && has_count
                                    {
                                        let entry = line_hits.entry(line as u32).or_insert(false);
                                        if count > 0 {
                                            *entry = true;
                                        }
                                    }
                                }
                            }
                            let mut covered_lines = Vec::new();
                            let mut uncovered_lines = Vec::new();
                            for (ln, hit) in line_hits {
                                if hit {
                                    covered_lines.push(ln);
                                } else {
                                    uncovered_lines.push(ln);
                                }
                            }
                            covered_lines.sort_unstable();
                            uncovered_lines.sort_unstable();

                            files.push(FileCoverage {
                                file: filename,
                                percent: pct,
                                covered_lines,
                                uncovered_lines,
                            });
                        }
                    }
                }
                return CoverageReport {
                    available: true,
                    success: out.status.success(),
                    total_percent,
                    files,
                    output: format!("Total line coverage: {total_percent:.1}%"),
                };
            }

            CoverageReport {
                available: true,
                success: out.status.success(),
                total_percent: 0.0,
                files: Vec::new(),
                output: truncate_bounded(format!("{stdout}\n{stderr}").trim(), MAX_TOOL_OUT),
            }
        }
        Ok(Err(e)) => CoverageReport {
            available: false,
            success: false,
            total_percent: 0.0,
            files: Vec::new(),
            output: format!("Failed to invoke cargo llvm-cov: {e}"),
        },
        Err(_) => CoverageReport {
            available: true,
            success: false,
            total_percent: 0.0,
            files: Vec::new(),
            output: "cargo llvm-cov timed out after 60s.".to_string(),
        },
    }
}

/// Runs `cargo insta` (`insta`, `insta-accept`, `insta-reject`) or `cargo fuzz` (`fuzz`).
pub async fn run_insta_or_fuzz(root: &Path, mode: &str, target: Option<&str>) -> ToolCommandReport {
    match mode {
        "insta" => {
            run_cargo_subtool(
                root,
                &["insta".to_string(), "test".to_string()],
                "cargo-insta is not installed. Install with: cargo install cargo-insta",
            )
            .await
        }
        "insta-accept" => {
            run_cargo_subtool(
                root,
                &["insta".to_string(), "accept".to_string()],
                "cargo-insta is not installed. Install with: cargo install cargo-insta",
            )
            .await
        }
        "insta-reject" => {
            run_cargo_subtool(
                root,
                &["insta".to_string(), "reject".to_string()],
                "cargo-insta is not installed. Install with: cargo install cargo-insta",
            )
            .await
        }
        "fuzz" => {
            let t = target.map(str::trim).unwrap_or("");
            if t.is_empty() {
                run_cargo_subtool(
                    root,
                    &["fuzz".to_string(), "list".to_string()],
                    "cargo-fuzz is not installed. Install with: cargo install cargo-fuzz",
                )
                .await
            } else {
                run_cargo_subtool(
                    root,
                    &[
                        "fuzz".to_string(),
                        "run".to_string(),
                        t.to_string(),
                        "--".to_string(),
                        "-max_total_time=10".to_string(),
                    ],
                    "cargo-fuzz is not installed. Install with: cargo install cargo-fuzz",
                )
                .await
            }
        }
        _ => ToolCommandReport {
            available: true,
            success: false,
            output: format!("Unsupported mode '{mode}'."),
        },
    }
}

/// Runs `cargo flamegraph` and returns the generated SVG content for inline inspection.
pub async fn run_flamegraph(root: &Path, bin_target: Option<&str>) -> FlamegraphReport {
    let svg_path =
        std::env::temp_dir().join(format!("angeronia_flamegraph_{}.svg", std::process::id()));
    let mut args = vec![
        "flamegraph".to_string(),
        "--output".to_string(),
        svg_path.to_string_lossy().to_string(),
    ];
    if let Some(bin) = bin_target.map(str::trim).filter(|s| !s.is_empty()) {
        args.push("--bin".to_string());
        args.push(bin.to_string());
    }

    let rep = run_cargo_subtool(
        root,
        &args,
        "cargo-flamegraph is not installed. Install with: cargo install flamegraph",
    )
    .await;

    let svg_content = if rep.success && svg_path.exists() {
        std::fs::read_to_string(&svg_path)
            .ok()
            .map(|s| truncate_bounded(&s, 256_000))
    } else {
        None
    };

    FlamegraphReport {
        available: rep.available,
        success: rep.success,
        svg_path: if svg_content.is_some() {
            Some(svg_path.to_string_lossy().to_string())
        } else {
            None
        },
        svg_content,
        output: rep.output,
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct BreadcrumbItem {
    pub kind: String,
    pub name: String,
    pub line: u32,
}

/// Extracts enclosing Rust symbol breadcrumbs (`mod`, `struct`, `enum`, `trait`, `impl`, `fn`) for `line` (1-based).
pub fn extract_rust_breadcrumbs(source: &str, line: u32) -> Vec<BreadcrumbItem> {
    let mut parser = Parser::new();
    if parser
        .set_language(&tree_sitter_rust::LANGUAGE.into())
        .is_err()
    {
        return Vec::new();
    }
    let Some(tree) = parser.parse(source, None) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let target_row = line.saturating_sub(1) as usize;
    collect_breadcrumbs(tree.root_node(), source.as_bytes(), target_row, &mut out);
    out
}

fn collect_breadcrumbs(node: Node, bytes: &[u8], target_row: usize, out: &mut Vec<BreadcrumbItem>) {
    let start_row = node.start_position().row;
    let end_row = node.end_position().row;
    if target_row < start_row || target_row > end_row {
        return;
    }

    let kind = node.kind();
    let label = match kind {
        "mod_item" | "struct_item" | "enum_item" | "trait_item" | "function_item" => node
            .child_by_field_name("name")
            .and_then(|n| n.utf8_text(bytes).ok())
            .map(|s| (kind.trim_end_matches("_item").to_string(), s.to_string())),
        "impl_item" => node
            .child_by_field_name("type")
            .and_then(|n| n.utf8_text(bytes).ok())
            .map(|s| ("impl".to_string(), s.to_string())),
        _ => None,
    };

    if let Some((k, name)) = label {
        out.push(BreadcrumbItem {
            kind: k,
            name,
            line: (start_row as u32) + 1,
        });
    }

    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        collect_breadcrumbs(child, bytes, target_row, out);
    }
}

/// Formats Rust source code using `rustfmt --edition 2024`.
pub async fn format_rust_source(source: &str) -> Result<String, String> {
    use std::process::Stdio;
    use tokio::io::AsyncWriteExt;

    let mut child = Command::new("rustfmt")
        .args(["--edition", "2024"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("rustfmt unavailable: {e}"))?;

    if let Some(mut stdin) = child.stdin.take() {
        stdin
            .write_all(source.as_bytes())
            .await
            .map_err(|e| format!("Failed writing to rustfmt stdin: {e}"))?;
    }

    let out = tokio::time::timeout(Duration::from_secs(10), child.wait_with_output())
        .await
        .map_err(|_| "rustfmt timed out".to_string())?
        .map_err(|e| format!("rustfmt failed: {e}"))?;

    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(if err.is_empty() {
            "rustfmt failed due to syntax error".to_string()
        } else {
            err
        });
    }
    Ok(String::from_utf8_lossy(&out.stdout).to_string())
}

#[derive(Debug, Clone, Serialize)]
pub struct OutlineSymbol {
    pub kind: String,
    pub name: String,
    pub visibility: String,
    pub is_async: bool,
    pub is_unsafe: bool,
    pub line: u32,
    pub depth: u32,
}

/// Extracts a hierarchical Rust AST symbol outline (`mod`, `struct`, `enum`, `trait`, `impl`, `fn`).
pub fn extract_rust_outline(source: &str) -> Vec<OutlineSymbol> {
    let mut parser = Parser::new();
    if parser
        .set_language(&tree_sitter_rust::LANGUAGE.into())
        .is_err()
    {
        return Vec::new();
    }
    let Some(tree) = parser.parse(source, None) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    collect_outline(tree.root_node(), source.as_bytes(), 0, &mut out);
    out
}

fn collect_outline(node: Node, bytes: &[u8], depth: u32, out: &mut Vec<OutlineSymbol>) {
    let kind = node.kind();
    let header_line = node
        .utf8_text(bytes)
        .ok()
        .and_then(|t| t.lines().next())
        .unwrap_or("");
    let visibility = if header_line.contains("pub(crate)") {
        "pub(crate)"
    } else if header_line.contains("pub ") {
        "pub"
    } else {
        "priv"
    }
    .to_string();
    let is_async = header_line.contains("async ");
    let is_unsafe = header_line.contains("unsafe ");

    let name = match kind {
        "mod_item" | "struct_item" | "enum_item" | "trait_item" | "function_item" => node
            .child_by_field_name("name")
            .and_then(|n| n.utf8_text(bytes).ok())
            .map(str::to_string),
        "impl_item" => Some(header_line.trim_end_matches('{').trim().to_string()),
        _ => None,
    };

    let next_depth = if let Some(sym_name) = name {
        out.push(OutlineSymbol {
            kind: kind.trim_end_matches("_item").to_string(),
            name: sym_name,
            visibility,
            is_async,
            is_unsafe,
            line: (node.start_position().row as u32) + 1,
            depth,
        });
        depth + 1
    } else {
        depth
    };

    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        collect_outline(child, bytes, next_depth, out);
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct CallGraphNode {
    pub id: String,
    pub label: String,
    pub line: u32,
    pub is_unsafe: bool,
    pub is_async: bool,
    pub has_mut_borrow: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct CallGraphEdge {
    pub from: String,
    pub to: String,
    pub kind: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct CallOwnershipGraph {
    pub nodes: Vec<CallGraphNode>,
    pub edges: Vec<CallGraphEdge>,
}

/// Extracts function nodes, call edges, `&mut` borrow flags, and `unsafe` markers via `tree-sitter-rust`.
pub fn extract_call_ownership_graph(source: &str) -> CallOwnershipGraph {
    let mut parser = Parser::new();
    if parser
        .set_language(&tree_sitter_rust::LANGUAGE.into())
        .is_err()
    {
        return CallOwnershipGraph {
            nodes: Vec::new(),
            edges: Vec::new(),
        };
    }
    let Some(tree) = parser.parse(source, None) else {
        return CallOwnershipGraph {
            nodes: Vec::new(),
            edges: Vec::new(),
        };
    };

    let bytes = source.as_bytes();
    let mut nodes = Vec::new();
    let mut fn_names = BTreeSet::new();
    collect_fn_nodes(tree.root_node(), bytes, &mut nodes, &mut fn_names);

    let mut edges = Vec::new();
    let mut edge_seen = BTreeSet::new();
    collect_fn_edges(
        tree.root_node(),
        bytes,
        None,
        &fn_names,
        &mut edges,
        &mut edge_seen,
    );

    CallOwnershipGraph { nodes, edges }
}

fn collect_fn_nodes(
    node: Node,
    bytes: &[u8],
    nodes: &mut Vec<CallGraphNode>,
    fn_names: &mut BTreeSet<String>,
) {
    if node.kind() == "function_item"
        && let Some(name) = node
            .child_by_field_name("name")
            .and_then(|n| n.utf8_text(bytes).ok())
    {
        let text = node.utf8_text(bytes).unwrap_or("");
        let first_line = text.lines().next().unwrap_or("");
        fn_names.insert(name.to_string());
        nodes.push(CallGraphNode {
            id: name.to_string(),
            label: format!("fn {name}"),
            line: (node.start_position().row as u32) + 1,
            is_unsafe: first_line.contains("unsafe ") || text.contains("unsafe {"),
            is_async: first_line.contains("async "),
            has_mut_borrow: text.contains("&mut "),
        });
    }
    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        collect_fn_nodes(child, bytes, nodes, fn_names);
    }
}

fn collect_fn_edges(
    node: Node,
    bytes: &[u8],
    current_fn: Option<&str>,
    fn_names: &BTreeSet<String>,
    edges: &mut Vec<CallGraphEdge>,
    seen: &mut BTreeSet<(String, String)>,
) {
    let next_fn = if node.kind() == "function_item" {
        node.child_by_field_name("name")
            .and_then(|n| n.utf8_text(bytes).ok())
    } else {
        current_fn
    };

    if node.kind() == "call_expression"
        && let Some(caller) = next_fn
        && let Some(callee_node) = node.child_by_field_name("function")
    {
        let raw = callee_node.utf8_text(bytes).unwrap_or("");
        let callee = raw.rsplit("::").next().unwrap_or(raw).trim();
        if fn_names.contains(callee) && callee != caller {
            let key = (caller.to_string(), callee.to_string());
            if seen.insert(key) {
                let call_text = node.utf8_text(bytes).unwrap_or("");
                let kind = if call_text.contains("&mut") {
                    "mut_borrow"
                } else if call_text.contains('&') {
                    "borrow"
                } else {
                    "call"
                };
                edges.push(CallGraphEdge {
                    from: caller.to_string(),
                    to: callee.to_string(),
                    kind: kind.to_string(),
                });
            }
        }
    }

    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        collect_fn_edges(child, bytes, next_fn, fn_names, edges, seen);
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct ModuleGraphEdge {
    pub from: String,
    pub to: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct ModuleGraph {
    pub modules: Vec<String>,
    pub edges: Vec<ModuleGraphEdge>,
}

/// Scans `.rs` files in `root` to build a module & `use` import graph.
pub fn extract_module_import_graph(root: &Path) -> ModuleGraph {
    let mut modules = BTreeSet::new();
    let mut edges = Vec::new();
    let mut seen = BTreeSet::new();

    for entry in ignore::WalkBuilder::new(root)
        .hidden(true)
        .git_ignore(true)
        .filter_entry(|e| {
            let n = e.file_name().to_string_lossy();
            n != "target" && n != ".git" && n != "node_modules"
        })
        .build()
        .flatten()
    {
        let p = entry.path();
        if p.extension().and_then(|e| e.to_str()) != Some("rs") {
            continue;
        }
        let stem = p
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("mod")
            .to_string();
        modules.insert(stem.clone());

        if let Ok(content) = std::fs::read_to_string(p) {
            for line in content.lines() {
                let t = line.trim();
                if let Some(rest) = t
                    .strip_prefix("use crate::")
                    .or_else(|| t.strip_prefix("mod "))
                {
                    let target = rest.split([':', ';', ' ', '{']).next().unwrap_or("").trim();
                    if !target.is_empty()
                        && target != stem
                        && seen.insert((stem.clone(), target.to_string()))
                    {
                        modules.insert(target.to_string());
                        edges.push(ModuleGraphEdge {
                            from: stem.clone(),
                            to: target.to_string(),
                        });
                    }
                }
            }
        }
    }

    ModuleGraph {
        modules: modules.into_iter().take(40).collect(),
        edges: edges.into_iter().take(80).collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_traits_impls_and_unsafe_blocks() {
        let src = r#"
trait Oracle { fn reveal(&self); }
struct Seal;
impl Oracle for Seal { fn reveal(&self) {} }
unsafe fn raw_op() {}
fn main() {
    unsafe { raw_op(); }
}
"#;
        let rep = analyze_rust_structure(src).unwrap();
        assert_eq!(rep.traits_and_impls.len(), 2);
        assert_eq!(rep.unsafe_items.len(), 2);
    }

    #[tokio::test]
    async fn rustc_explain_validates_and_runs() {
        let bad = explain_error_code("invalid").await;
        assert!(!bad.success);

        let good = explain_error_code("E0382").await;
        assert!(good.available);
        assert!(good.success);
        assert!(good.output.contains("borrowed") || good.output.contains("moved"));
    }

    #[tokio::test]
    async fn emits_mir_from_source() {
        let rep = emit_rust_ir(
            None,
            "pub fn add(a: i32, b: i32) -> i32 { a + b }",
            None,
            "mir",
        )
        .await;
        assert!(rep.available);
        assert!(rep.success);
        assert!(rep.output.contains("fn add"));
    }
}
