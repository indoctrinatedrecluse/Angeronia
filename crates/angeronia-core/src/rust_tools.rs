use crate::logging::truncate_bounded;
use serde::Serialize;
use std::path::Path;
use std::time::Duration;
use tokio::process::Command;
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
}
