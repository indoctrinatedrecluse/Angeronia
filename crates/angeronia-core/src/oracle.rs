use crate::logging::{log_event, truncate_bounded};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::{Duration, Instant};
use tokio::process::Command;
use tree_sitter::{Node, Parser};

const ORACLE_TIMEOUT_SECS: u64 = 6;
const MAX_ORACLE_OUTPUT_CHARS: usize = 8192;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum OracleSnippetKind {
    Main,
    Test,
    Function,
}

/// A contained Rust snippet detected by `tree-sitter-rust`.
#[derive(Debug, Clone, Serialize)]
pub struct OracleSnippet {
    pub id: String,
    pub name: String,
    pub kind: OracleSnippetKind,
    pub start_line: u32,
    pub end_line: u32,
    pub has_params: bool,
    pub is_async: bool,
    pub code: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct OracleDiagnostic {
    pub level: String,
    pub message: String,
    pub line: Option<u32>,
    pub column: Option<u32>,
}

/// Result of compiling and executing a contained snippet in The Oracle.
#[derive(Debug, Clone, Serialize)]
pub struct OracleRunResult {
    pub snippet_id: String,
    pub success: bool,
    pub timed_out: bool,
    pub stdout: String,
    pub stderr: String,
    pub visual_html: Option<String>,
    pub wasm_base64: Option<String>,
    pub diagnostics: Vec<OracleDiagnostic>,
    pub duration_ms: u128,
}

/// Extracts top-level `fn main()`, `#[test]`, and helper functions using `tree-sitter-rust`.
pub fn extract_snippets(source: &str) -> Result<Vec<OracleSnippet>, String> {
    let mut parser = Parser::new();
    parser
        .set_language(&tree_sitter_rust::LANGUAGE.into())
        .map_err(|e| format!("Failed to load tree-sitter-rust grammar: {e}"))?;

    let tree = parser
        .parse(source, None)
        .ok_or_else(|| "tree-sitter failed to parse Rust source".to_string())?;

    let root = tree.root_node();
    let bytes = source.as_bytes();
    let mut snippets = Vec::new();
    let mut cursor = root.walk();

    for child in root.children(&mut cursor) {
        if child.kind() != "function_item" {
            continue;
        }

        let name = child
            .child_by_field_name("name")
            .and_then(|n| n.utf8_text(bytes).ok())
            .unwrap_or("anonymous")
            .to_string();

        let code = child.utf8_text(bytes).unwrap_or_default().to_string();

        let has_params = child
            .child_by_field_name("parameters")
            .map(|p| p.named_child_count() > 0)
            .unwrap_or(false);

        let is_async = code.trim_start().starts_with("async ");
        let is_test = has_test_attribute(child, bytes);

        let kind = if name == "main" {
            OracleSnippetKind::Main
        } else if is_test {
            OracleSnippetKind::Test
        } else {
            OracleSnippetKind::Function
        };

        let start_line = (child.start_position().row as u32) + 1;
        let end_line = (child.end_position().row as u32) + 1;

        snippets.push(OracleSnippet {
            id: format!("{name}:{start_line}"),
            name,
            kind,
            start_line,
            end_line,
            has_params,
            is_async,
            code,
        });
    }

    Ok(snippets)
}

fn has_test_attribute(fn_node: Node, bytes: &[u8]) -> bool {
    let mut prev = fn_node.prev_sibling();
    while let Some(node) = prev {
        if node.kind() == "attribute_item" {
            if let Ok(text) = node.utf8_text(bytes)
                && text.contains("test")
            {
                return true;
            }
            prev = node.prev_sibling();
        } else if node.kind() == "line_comment" || node.kind() == "block_comment" {
            prev = node.prev_sibling();
        } else {
            break;
        }
    }
    false
}

/// Runs a contained snippet with timeout protection, bounded output, and structured diagnostics.
pub async fn run_oracle_snippet(
    source: &str,
    snippet_id: &str,
    workspace_root: Option<&Path>,
) -> OracleRunResult {
    let start = Instant::now();
    let snippets = match extract_snippets(source) {
        Ok(s) => s,
        Err(err) => {
            log_event("ERROR", "oracle", &err);
            return OracleRunResult {
                snippet_id: snippet_id.to_string(),
                success: false,
                timed_out: false,
                stdout: String::new(),
                stderr: truncate_bounded(&err, MAX_ORACLE_OUTPUT_CHARS),
                visual_html: None,
                wasm_base64: None,
                diagnostics: Vec::new(),
                duration_ms: start.elapsed().as_millis(),
            };
        }
    };

    let Some(target) = snippets.into_iter().find(|s| s.id == snippet_id) else {
        return OracleRunResult {
            snippet_id: snippet_id.to_string(),
            success: false,
            timed_out: false,
            stdout: String::new(),
            stderr: format!("Snippet '{snippet_id}' not found in active buffer."),
            visual_html: None,
            wasm_base64: None,
            diagnostics: Vec::new(),
            duration_ms: start.elapsed().as_millis(),
        };
    };

    // If marked for WASM visual sandbox (`// @oracle:wasm`), compile to wasm32-unknown-unknown
    if target.code.contains("@oracle:wasm") || source.contains("// @oracle:wasm") {
        return run_wasm_visual_snippet(source, &target, start).await;
    }

    // If it's a #[test] inside a Cargo workspace, run it via `cargo test <name> -- --exact --nocapture`
    if target.kind == OracleSnippetKind::Test
        && let Some(root) = workspace_root
        && root.join("Cargo.toml").exists()
    {
        return run_workspace_test(root, &target.name, snippet_id, start).await;
    }

    run_isolated_rustc(source, &target, start).await
}

async fn run_workspace_test(
    root: &Path,
    test_name: &str,
    snippet_id: &str,
    start: Instant,
) -> OracleRunResult {
    let mut cmd = Command::new("cargo");
    cmd.args(["test", test_name, "--", "--exact", "--nocapture"])
        .current_dir(root)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    execute_with_timeout(cmd, snippet_id, start).await
}

async fn run_isolated_rustc(
    full_source: &str,
    target: &OracleSnippet,
    start: Instant,
) -> OracleRunResult {
    let sandbox_dir = oracle_sandbox_dir();
    if let Err(e) = fs::create_dir_all(&sandbox_dir) {
        let msg = format!("Failed to create Oracle sandbox: {e}");
        log_event("ERROR", "oracle", &msg);
        return OracleRunResult {
            snippet_id: target.id.clone(),
            success: false,
            timed_out: false,
            stdout: String::new(),
            stderr: msg,
            visual_html: None,
            wasm_base64: None,
            diagnostics: Vec::new(),
            duration_ms: start.elapsed().as_millis(),
        };
    }

    let harness_src = build_harness_source(full_source, target);
    let src_path = sandbox_dir.join("oracle_snippet.rs");
    let bin_path = sandbox_dir.join(if cfg!(windows) {
        "oracle_snippet.exe"
    } else {
        "oracle_snippet"
    });

    if let Err(e) = fs::write(&src_path, harness_src) {
        let msg = format!("Failed to write Oracle harness: {e}");
        log_event("ERROR", "oracle", &msg);
        return OracleRunResult {
            snippet_id: target.id.clone(),
            success: false,
            timed_out: false,
            stdout: String::new(),
            stderr: msg,
            visual_html: None,
            wasm_base64: None,
            diagnostics: Vec::new(),
            duration_ms: start.elapsed().as_millis(),
        };
    }

    let compile_out = tokio::time::timeout(
        Duration::from_secs(ORACLE_TIMEOUT_SECS * 2),
        Command::new("rustc")
            .args(["--edition", "2024", "--error-format=json"])
            .arg(&src_path)
            .arg("-o")
            .arg(&bin_path)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .output(),
    )
    .await;

    let compile_res = match compile_out {
        Ok(Ok(out)) => out,
        Ok(Err(e)) => {
            let msg = format!("Failed to invoke rustc: {e}");
            log_event("ERROR", "oracle", &msg);
            return OracleRunResult {
                snippet_id: target.id.clone(),
                success: false,
                timed_out: false,
                stdout: String::new(),
                stderr: msg,
                visual_html: None,
                wasm_base64: None,
                diagnostics: Vec::new(),
                duration_ms: start.elapsed().as_millis(),
            };
        }
        Err(_) => {
            return OracleRunResult {
                snippet_id: target.id.clone(),
                success: false,
                timed_out: true,
                stdout: String::new(),
                stderr: "Oracle compilation timed out.".to_string(),
                visual_html: None,
                wasm_base64: None,
                diagnostics: Vec::new(),
                duration_ms: start.elapsed().as_millis(),
            };
        }
    };

    if !compile_res.status.success() {
        let raw_err = String::from_utf8_lossy(&compile_res.stderr);
        let (diagnostics, rendered_lines) = parse_rustc_json_diagnostics(&raw_err);
        let stderr_text = if rendered_lines.is_empty() {
            raw_err.to_string()
        } else {
            rendered_lines.join("\n")
        };

        return OracleRunResult {
            snippet_id: target.id.clone(),
            success: false,
            timed_out: false,
            stdout: String::new(),
            stderr: truncate_bounded(&stderr_text, MAX_ORACLE_OUTPUT_CHARS),
            visual_html: None,
            wasm_base64: None,
            diagnostics,
            duration_ms: start.elapsed().as_millis(),
        };
    }

    let mut run_cmd = Command::new(&bin_path);
    run_cmd.stdout(Stdio::piped()).stderr(Stdio::piped());
    execute_with_timeout(run_cmd, &target.id, start).await
}

async fn run_wasm_visual_snippet(
    full_source: &str,
    target: &OracleSnippet,
    start: Instant,
) -> OracleRunResult {
    let sandbox_dir = oracle_sandbox_dir();
    let _ = fs::create_dir_all(&sandbox_dir);
    let src_path = sandbox_dir.join("oracle_wasm.rs");
    let wasm_path = sandbox_dir.join("oracle_wasm.wasm");

    if let Err(e) = fs::write(&src_path, full_source) {
        return OracleRunResult {
            snippet_id: target.id.clone(),
            success: false,
            timed_out: false,
            stdout: String::new(),
            stderr: format!("Failed to write WASM source: {e}"),
            visual_html: None,
            wasm_base64: None,
            diagnostics: Vec::new(),
            duration_ms: start.elapsed().as_millis(),
        };
    }

    let compile = Command::new("rustc")
        .args([
            "--edition",
            "2024",
            "--crate-type",
            "cdylib",
            "--target",
            "wasm32-unknown-unknown",
            "--error-format=json",
        ])
        .arg(&src_path)
        .arg("-o")
        .arg(&wasm_path)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .await;

    match compile {
        Ok(out) if out.status.success() => {
            let bytes = fs::read(&wasm_path).unwrap_or_default();
            let b64 = encode_base64(&bytes);
            OracleRunResult {
                snippet_id: target.id.clone(),
                success: true,
                timed_out: false,
                stdout: format!("Compiled {} bytes to wasm32-unknown-unknown.", bytes.len()),
                stderr: String::new(),
                visual_html: None,
                wasm_base64: Some(b64),
                diagnostics: Vec::new(),
                duration_ms: start.elapsed().as_millis(),
            }
        }
        Ok(out) => {
            let raw_err = String::from_utf8_lossy(&out.stderr);
            let (diagnostics, rendered) = parse_rustc_json_diagnostics(&raw_err);
            let hint = if raw_err.contains("wasm32-unknown-unknown") {
                "\nHint: Install the WASM target via `rustup target add wasm32-unknown-unknown`."
            } else {
                ""
            };
            let err_text = if rendered.is_empty() {
                format!("{raw_err}{hint}")
            } else {
                format!("{}{hint}", rendered.join("\n"))
            };
            OracleRunResult {
                snippet_id: target.id.clone(),
                success: false,
                timed_out: false,
                stdout: String::new(),
                stderr: truncate_bounded(&err_text, MAX_ORACLE_OUTPUT_CHARS),
                visual_html: None,
                wasm_base64: None,
                diagnostics,
                duration_ms: start.elapsed().as_millis(),
            }
        }
        Err(e) => OracleRunResult {
            snippet_id: target.id.clone(),
            success: false,
            timed_out: false,
            stdout: String::new(),
            stderr: format!("Failed to invoke rustc for WASM: {e}"),
            visual_html: None,
            wasm_base64: None,
            diagnostics: Vec::new(),
            duration_ms: start.elapsed().as_millis(),
        },
    }
}

fn build_harness_source(full_source: &str, target: &OracleSnippet) -> String {
    if target.kind == OracleSnippetKind::Main {
        return full_source.to_string();
    }

    if !target.has_params && !target.is_async {
        let base = strip_top_level_main(full_source);
        format!(
            "{base}\nfn main() {{\n    let _oracle_res = {}();\n    println!(\"{{_oracle_res:?}}\");\n}}\n",
            target.name
        )
    } else {
        // Function requires arguments or async runtime; compile-check with empty main
        if full_source.contains("fn main(") {
            full_source.to_string()
        } else {
            format!(
                "{full_source}\nfn main() {{\n    println!(\"Oracle compiled '{}' (requires arguments or async runtime to invoke).\");\n}}\n",
                target.name
            )
        }
    }
}

/// Removes any top-level `fn main(...) { ... }` using `tree-sitter-rust` byte ranges,
/// preserving helper functions and types defined both above and below `main`.
fn strip_top_level_main(source: &str) -> String {
    let mut parser = Parser::new();
    if parser
        .set_language(&tree_sitter_rust::LANGUAGE.into())
        .is_err()
    {
        return source.to_string();
    }
    let Some(tree) = parser.parse(source, None) else {
        return source.to_string();
    };

    let root = tree.root_node();
    let bytes = source.as_bytes();
    let mut cursor = root.walk();
    let mut main_range: Option<(usize, usize)> = None;

    for child in root.children(&mut cursor) {
        if child.kind() == "function_item"
            && let Some(name_node) = child.child_by_field_name("name")
            && name_node.utf8_text(bytes).ok() == Some("main")
        {
            main_range = Some((child.start_byte(), child.end_byte()));
            break;
        }
    }

    if let Some((start, end)) = main_range {
        let mut out = String::with_capacity(source.len());
        out.push_str(&source[..start]);
        out.push_str(&source[end..]);
        out
    } else {
        source.to_string()
    }
}

async fn execute_with_timeout(
    mut cmd: Command,
    snippet_id: &str,
    start: Instant,
) -> OracleRunResult {
    let child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => {
            let msg = format!("Oracle execution failed to spawn: {e}");
            log_event("ERROR", "oracle", &msg);
            return OracleRunResult {
                snippet_id: snippet_id.to_string(),
                success: false,
                timed_out: false,
                stdout: String::new(),
                stderr: msg,
                visual_html: None,
                wasm_base64: None,
                diagnostics: Vec::new(),
                duration_ms: start.elapsed().as_millis(),
            };
        }
    };

    let pid = child.id();
    match tokio::time::timeout(
        Duration::from_secs(ORACLE_TIMEOUT_SECS),
        child.wait_with_output(),
    )
    .await
    {
        Ok(Ok(output)) => {
            let stdout = truncate_bounded(
                &String::from_utf8_lossy(&output.stdout),
                MAX_ORACLE_OUTPUT_CHARS,
            );
            let visual_html = extract_visual_html(&stdout);
            OracleRunResult {
                snippet_id: snippet_id.to_string(),
                success: output.status.success(),
                timed_out: false,
                stdout,
                stderr: truncate_bounded(
                    &String::from_utf8_lossy(&output.stderr),
                    MAX_ORACLE_OUTPUT_CHARS,
                ),
                visual_html,
                wasm_base64: None,
                diagnostics: Vec::new(),
                duration_ms: start.elapsed().as_millis(),
            }
        }
        Ok(Err(e)) => OracleRunResult {
            snippet_id: snippet_id.to_string(),
            success: false,
            timed_out: false,
            stdout: String::new(),
            stderr: truncate_bounded(&format!("Execution error: {e}"), MAX_ORACLE_OUTPUT_CHARS),
            visual_html: None,
            wasm_base64: None,
            diagnostics: Vec::new(),
            duration_ms: start.elapsed().as_millis(),
        },
        Err(_) => {
            if let Some(pid) = pid {
                #[cfg(windows)]
                let _ = Command::new("taskkill")
                    .args(["/PID", &pid.to_string(), "/T", "/F"])
                    .output()
                    .await;
                #[cfg(not(windows))]
                let _ = Command::new("kill")
                    .args(["-KILL", &pid.to_string()])
                    .output()
                    .await;
            }
            OracleRunResult {
                snippet_id: snippet_id.to_string(),
                success: false,
                timed_out: true,
                stdout: String::new(),
                stderr: format!("Oracle execution timed out after {ORACLE_TIMEOUT_SECS}s."),
                visual_html: None,
                wasm_base64: None,
                diagnostics: Vec::new(),
                duration_ms: start.elapsed().as_millis(),
            }
        }
    }
}

fn extract_visual_html(stdout: &str) -> Option<String> {
    if let Some(rest) = stdout.split("ANGERONIA_VISUAL_HTML:").nth(1) {
        let trimmed = rest.trim();
        if !trimmed.is_empty() {
            return Some(trimmed.to_string());
        }
    }
    if let Some(start) = stdout.find("<svg")
        && let Some(end_rel) = stdout[start..].find("</svg>")
    {
        let svg = &stdout[start..start + end_rel + 6];
        return Some(format!(
            "<!doctype html><html><body style=\"margin:0;background:#0e0a16;display:grid;place-items:center;min-height:100vh;\">{svg}</body></html>"
        ));
    }
    None
}

fn encode_base64(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as usize;
        let b1 = *chunk.get(1).unwrap_or(&0) as usize;
        let b2 = *chunk.get(2).unwrap_or(&0) as usize;
        out.push(TABLE[b0 >> 2] as char);
        out.push(TABLE[((b0 & 0x03) << 4) | (b1 >> 4)] as char);
        out.push(if chunk.len() > 1 {
            TABLE[((b1 & 0x0F) << 2) | (b2 >> 6)] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TABLE[b2 & 0x3F] as char
        } else {
            '='
        });
    }
    out
}

fn parse_rustc_json_diagnostics(raw: &str) -> (Vec<OracleDiagnostic>, Vec<String>) {
    let mut diags = Vec::new();
    let mut rendered = Vec::new();

    for line in raw.lines() {
        let Ok(val) = serde_json::from_str::<serde_json::Value>(line) else {
            continue;
        };
        let level = val
            .get("level")
            .and_then(|v| v.as_str())
            .unwrap_or("error")
            .to_string();
        let message = val
            .get("message")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        if let Some(r) = val.get("rendered").and_then(|v| v.as_str()) {
            rendered.push(r.to_string());
        }
        let span = val
            .get("spans")
            .and_then(|s| s.as_array())
            .and_then(|arr| arr.first());
        let line_num = span
            .and_then(|s| s.get("line_start"))
            .and_then(|l| l.as_u64())
            .map(|l| l as u32);
        let col_num = span
            .and_then(|s| s.get("column_start"))
            .and_then(|c| c.as_u64())
            .map(|c| c as u32);

        if !message.is_empty() {
            diags.push(OracleDiagnostic {
                level,
                message,
                line: line_num,
                column: col_num,
            });
        }
    }

    (diags, rendered)
}

fn oracle_sandbox_dir() -> PathBuf {
    std::env::temp_dir().join("angeronia-oracle-sandbox")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_main_test_and_helper_functions() {
        let src = r#"
fn helper() -> i32 { 42 }

#[test]
fn checks_math() { assert_eq!(helper(), 42); }

fn main() { println!("{}", helper()); }
"#;
        let snippets = extract_snippets(src).expect("should parse rust");
        assert_eq!(snippets.len(), 3);
        assert_eq!(snippets[0].kind, OracleSnippetKind::Function);
        assert_eq!(snippets[1].kind, OracleSnippetKind::Test);
        assert_eq!(snippets[2].kind, OracleSnippetKind::Main);
    }

    #[test]
    fn strip_top_level_main_preserves_functions_below_main() {
        let src = r#"
fn main() { println!("hi"); }
fn below_main() -> i32 { 7 }
"#;
        let stripped = strip_top_level_main(src);
        assert!(!stripped.contains("println!(\"hi\")"));
        assert!(stripped.contains("fn below_main() -> i32 { 7 }"));
    }
}
