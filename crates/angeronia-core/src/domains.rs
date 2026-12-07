use crate::logging::truncate_bounded;
use crate::rust_tools::ToolCommandReport;
use serde::Serialize;
use std::path::Path;
use std::process::Stdio;
use std::time::Duration;
use tokio::io::AsyncWriteExt;
use tokio::process::Command;
use tree_sitter::Parser;

const MAX_DOMAIN_OUT: usize = 16_384;

#[derive(Debug, Clone, Serialize)]
pub struct DbQueryReport {
    pub available: bool,
    pub success: bool,
    pub rows_json: String,
    pub output: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct RustdocItemPreview {
    pub signature: String,
    pub line: u32,
    pub html: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct RustdocPreviewReport {
    pub crate_doc_html: String,
    pub items: Vec<RustdocItemPreview>,
}

#[derive(Debug, Clone, Serialize)]
pub struct BitfieldDecodeReport {
    pub input: String,
    pub u64_val: u64,
    pub i64_val: i64,
    pub hex: String,
    pub binary_grouped: String,
    pub bytes_le: Vec<String>,
    pub bytes_be: Vec<String>,
    pub f32_approx: f32,
    pub f64_approx: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct StructFieldLayout {
    pub name: String,
    pub ty: String,
    pub offset: usize,
    pub size: usize,
    pub align: usize,
    pub padding_before: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct StructLayoutReport {
    pub name: String,
    pub repr: String,
    pub total_size: usize,
    pub align: usize,
    pub tail_padding: usize,
    pub fields: Vec<StructFieldLayout>,
}

#[derive(Debug, Clone, Serialize)]
pub struct WslDistrosReport {
    pub available: bool,
    pub distros: Vec<String>,
    pub output: String,
}

/// Lists connected debug probes via `probe-rs list`.
pub async fn probe_list_probes() -> ToolCommandReport {
    run_cli_tool(
        "probe-rs",
        &["list"],
        None,
        "probe-rs is not installed. Install with: cargo install probe-rs-tools",
        15,
    )
    .await
}

/// Flashes & runs firmware via `probe-rs run --chip <chip>`.
pub async fn probe_flash(root: &Path, chip: &str) -> ToolCommandReport {
    let c = chip.trim();
    if c.is_empty() {
        return ToolCommandReport {
            available: true,
            success: false,
            output: "Specify a target chip (e.g. STM32F411CEUx or nRF52840_xxAA).".to_string(),
        };
    }
    run_cli_tool(
        "probe-rs",
        &["run", "--chip", c],
        Some(root),
        "probe-rs is not installed. Install with: cargo install probe-rs-tools",
        30,
    )
    .await
}

/// Runs `sqlx migrate <info|run|revert>` in the workspace.
pub async fn db_sqlx_migrate(root: &Path, action: &str) -> ToolCommandReport {
    let sub = match action {
        "info" | "run" | "revert" => action,
        _ => {
            return ToolCommandReport {
                available: true,
                success: false,
                output: format!("Unsupported sqlx migrate action '{action}'."),
            };
        }
    };
    run_cli_tool(
        "sqlx",
        &["migrate", sub],
        Some(root),
        "sqlx-cli is not installed. Install with: cargo install sqlx-cli",
        30,
    )
    .await
}

/// Executes a SQL query against a local SQLite database file using `sqlite3 -json` or Python `sqlite3` fallback.
pub async fn db_query_sqlite(db_path: &Path, sql: &str) -> DbQueryReport {
    if !db_path.exists() {
        return DbQueryReport {
            available: true,
            success: false,
            rows_json: "[]".to_string(),
            output: format!("Database file does not exist: {}", db_path.display()),
        };
    }
    let db_str = db_path.to_string_lossy().to_string();

    let sqlite_fut = Command::new("sqlite3")
        .args(["-json", &db_str, sql])
        .output();
    if let Ok(Ok(out)) = tokio::time::timeout(Duration::from_secs(15), sqlite_fut).await {
        let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
        let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return DbQueryReport {
            available: true,
            success: out.status.success(),
            rows_json: if stdout.is_empty() {
                "[]".to_string()
            } else {
                truncate_bounded(&stdout, MAX_DOMAIN_OUT)
            },
            output: if out.status.success() {
                "Executed via sqlite3 CLI.".to_string()
            } else {
                stderr
            },
        };
    }

    // Fallback to Python stdlib sqlite3
    let py_script = r#"
import json, sqlite3, sys
db, query = sys.argv[1], sys.argv[2]
conn = sqlite3.connect(db)
conn.row_factory = sqlite3.Row
cur = conn.cursor()
cur.execute(query)
if cur.description:
    rows = [dict(r) for r in cur.fetchall()]
    print(json.dumps(rows, default=str))
else:
    conn.commit()
    print(json.dumps([{"rows_affected": cur.rowcount}]))
"#;
    let py_fut = Command::new("python")
        .args(["-c", py_script, &db_str, sql])
        .output();
    match tokio::time::timeout(Duration::from_secs(15), py_fut).await {
        Ok(Ok(out)) => {
            let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
            let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
            DbQueryReport {
                available: true,
                success: out.status.success(),
                rows_json: if out.status.success() && !stdout.is_empty() {
                    truncate_bounded(&stdout, MAX_DOMAIN_OUT)
                } else {
                    "[]".to_string()
                },
                output: if out.status.success() {
                    "Executed via Python sqlite3.".to_string()
                } else {
                    truncate_bounded(&stderr, MAX_DOMAIN_OUT)
                },
            }
        }
        _ => DbQueryReport {
            available: false,
            success: false,
            rows_json: "[]".to_string(),
            output: "Neither `sqlite3` CLI nor `python` with sqlite3 was found on PATH."
                .to_string(),
        },
    }
}

/// Renders Rust `//!` / `///` doc-comments or a Markdown document into safe HTML.
pub fn render_rustdoc_preview(source: &str, is_markdown: bool) -> RustdocPreviewReport {
    if is_markdown {
        return RustdocPreviewReport {
            crate_doc_html: markdown_to_safe_html(source),
            items: Vec::new(),
        };
    }

    let mut crate_docs = Vec::new();
    let mut pending_docs = Vec::new();
    let mut items = Vec::new();

    for (idx, line) in source.lines().enumerate() {
        let trimmed = line.trim();
        if let Some(doc) = trimmed.strip_prefix("//!") {
            crate_docs.push(doc.strip_prefix(' ').unwrap_or(doc).to_string());
        } else if let Some(doc) = trimmed.strip_prefix("///") {
            pending_docs.push(doc.strip_prefix(' ').unwrap_or(doc).to_string());
        } else if trimmed.starts_with("#[") || trimmed.is_empty() {
            // Keep pending_docs across attributes like #[inline] or #[derive(...)]
        } else {
            if !pending_docs.is_empty() {
                let sig = trimmed.trim_end_matches('{').trim().to_string();
                items.push(RustdocItemPreview {
                    signature: sig,
                    line: (idx + 1) as u32,
                    html: markdown_to_safe_html(&pending_docs.join("\n")),
                });
                pending_docs.clear();
            }
        }
    }

    RustdocPreviewReport {
        crate_doc_html: markdown_to_safe_html(&crate_docs.join("\n")),
        items,
    }
}

fn escape_html(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn format_inline_md(line: &str) -> String {
    let escaped = escape_html(line);
    let mut out = String::new();
    let mut chars = escaped.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '`' {
            let mut code = String::new();
            for nc in chars.by_ref() {
                if nc == '`' {
                    break;
                }
                code.push(nc);
            }
            out.push_str("<code>");
            out.push_str(&code);
            out.push_str("</code>");
        } else {
            out.push(c);
        }
    }
    out
}

fn markdown_to_safe_html(md: &str) -> String {
    let mut html = String::new();
    let mut in_code = false;
    let mut in_list = false;

    for raw in md.lines() {
        let trimmed = raw.trim();
        if trimmed.starts_with("```") {
            if in_list {
                html.push_str("</ul>");
                in_list = false;
            }
            if in_code {
                html.push_str("</code></pre>");
                in_code = false;
            } else {
                html.push_str("<pre><code>");
                in_code = true;
            }
            continue;
        }
        if in_code {
            html.push_str(&escape_html(raw));
            html.push('\n');
            continue;
        }
        if trimmed.is_empty() {
            if in_list {
                html.push_str("</ul>");
                in_list = false;
            }
            continue;
        }
        if let Some(h3) = trimmed.strip_prefix("### ") {
            html.push_str(&format!("<h4>{}</h4>", format_inline_md(h3)));
        } else if let Some(h2) = trimmed.strip_prefix("## ") {
            html.push_str(&format!("<h3>{}</h3>", format_inline_md(h2)));
        } else if let Some(h1) = trimmed.strip_prefix("# ") {
            html.push_str(&format!("<h2>{}</h2>", format_inline_md(h1)));
        } else if let Some(li) = trimmed
            .strip_prefix("- ")
            .or_else(|| trimmed.strip_prefix("* "))
        {
            if !in_list {
                html.push_str("<ul>");
                in_list = true;
            }
            html.push_str(&format!("<li>{}</li>", format_inline_md(li)));
        } else if let Some(bq) = trimmed.strip_prefix("> ") {
            html.push_str(&format!(
                "<blockquote>{}</blockquote>",
                format_inline_md(bq)
            ));
        } else {
            if in_list {
                html.push_str("</ul>");
                in_list = false;
            }
            html.push_str(&format!("<p>{}</p>", format_inline_md(trimmed)));
        }
    }
    if in_list {
        html.push_str("</ul>");
    }
    if in_code {
        html.push_str("</code></pre>");
    }
    html
}

/// Decodes hex (`0x..`), binary (`0b..`), octal (`0o..`), signed/unsigned integer, or float literals into bitfields.
pub fn decode_number_bits(input: &str) -> Result<BitfieldDecodeReport, String> {
    let clean = input.trim().replace('_', "");
    if clean.is_empty() {
        return Err("Enter a number (e.g. 0xDEADBEEF, 0b10101100, -42, or 3.14).".to_string());
    }

    let u64_val: u64 = if let Some(hex) = clean
        .strip_prefix("0x")
        .or_else(|| clean.strip_prefix("0X"))
    {
        u64::from_str_radix(hex, 16).map_err(|e| format!("Invalid hex literal: {e}"))?
    } else if let Some(bin) = clean
        .strip_prefix("0b")
        .or_else(|| clean.strip_prefix("0B"))
    {
        u64::from_str_radix(bin, 2).map_err(|e| format!("Invalid binary literal: {e}"))?
    } else if let Some(oct) = clean
        .strip_prefix("0o")
        .or_else(|| clean.strip_prefix("0O"))
    {
        u64::from_str_radix(oct, 8).map_err(|e| format!("Invalid octal literal: {e}"))?
    } else if clean.contains('.') {
        let f = clean
            .parse::<f64>()
            .map_err(|e| format!("Invalid float literal: {e}"))?;
        f.to_bits()
    } else if clean.starts_with('-') {
        let i = clean
            .parse::<i64>()
            .map_err(|e| format!("Invalid signed integer: {e}"))?;
        i as u64
    } else {
        clean
            .parse::<u64>()
            .map_err(|e| format!("Invalid unsigned integer: {e}"))?
    };

    let bin = format!("{u64_val:064b}");
    let binary_grouped = bin
        .as_bytes()
        .chunks(4)
        .map(|c| std::str::from_utf8(c).unwrap_or(""))
        .collect::<Vec<_>>()
        .join(" ");

    let bytes_le = u64_val
        .to_le_bytes()
        .iter()
        .map(|b| format!("{b:02X}"))
        .collect();
    let bytes_be = u64_val
        .to_be_bytes()
        .iter()
        .map(|b| format!("{b:02X}"))
        .collect();

    Ok(BitfieldDecodeReport {
        input: input.trim().to_string(),
        u64_val,
        i64_val: u64_val as i64,
        hex: format!("0x{u64_val:016X}"),
        binary_grouped,
        bytes_le,
        bytes_be,
        f32_approx: f32::from_bits(u64_val as u32),
        f64_approx: f64::from_bits(u64_val),
    })
}

/// Calculates `#[repr(C)]` / packed / Rust field offsets, padding, and total sizes using `tree-sitter-rust`.
pub fn calculate_repr_c_layout(source: &str) -> Result<Vec<StructLayoutReport>, String> {
    let mut parser = Parser::new();
    parser
        .set_language(&tree_sitter_rust::LANGUAGE.into())
        .map_err(|e| format!("Failed to load tree-sitter-rust: {e}"))?;
    let tree = parser
        .parse(source, None)
        .ok_or_else(|| "Failed to parse Rust source".to_string())?;

    let mut reports = Vec::new();
    let bytes = source.as_bytes();
    collect_struct_layouts(tree.root_node(), bytes, &mut reports);
    Ok(reports)
}

fn collect_struct_layouts(
    node: tree_sitter::Node,
    bytes: &[u8],
    out: &mut Vec<StructLayoutReport>,
) {
    if node.kind() == "struct_item" {
        let name = node
            .child_by_field_name("name")
            .and_then(|n| n.utf8_text(bytes).ok())
            .unwrap_or("Struct")
            .to_string();

        // Check preceding sibling attributes for #[repr(...)]
        let mut repr = "Rust (compiler-reordered; showing declaration order)".to_string();
        let mut packed = false;
        let mut prev = node.prev_sibling();
        while let Some(p) = prev {
            if p.kind() == "attribute_item" {
                let text = p.utf8_text(bytes).unwrap_or("");
                if text.contains("repr(C)") {
                    repr = "#[repr(C)]".to_string();
                } else if text.contains("repr(packed)") {
                    repr = "#[repr(packed)]".to_string();
                    packed = true;
                }
                prev = p.prev_sibling();
            } else {
                break;
            }
        }

        let mut fields = Vec::new();
        let mut offset = 0usize;
        let mut max_align = 1usize;

        if let Some(body) = node.child_by_field_name("body") {
            let mut cursor = body.walk();
            for child in body.children(&mut cursor) {
                if child.kind() == "field_declaration" {
                    let fname = child
                        .child_by_field_name("name")
                        .and_then(|n| n.utf8_text(bytes).ok())
                        .unwrap_or("field")
                        .to_string();
                    let fty = child
                        .child_by_field_name("type")
                        .and_then(|n| n.utf8_text(bytes).ok())
                        .unwrap_or("()")
                        .trim()
                        .to_string();

                    let (size, raw_align) = primitive_size_align(&fty);
                    let align = if packed { 1 } else { raw_align.max(1) };
                    max_align = max_align.max(align);
                    let rem = offset % align;
                    let padding_before = if rem == 0 { 0 } else { align - rem };
                    offset += padding_before;
                    fields.push(StructFieldLayout {
                        name: fname,
                        ty: fty,
                        offset,
                        size,
                        align,
                        padding_before,
                    });
                    offset += size;
                }
            }
        }

        let rem = offset % max_align;
        let tail_padding = if rem == 0 { 0 } else { max_align - rem };
        let total_size = offset + tail_padding;

        out.push(StructLayoutReport {
            name,
            repr,
            total_size,
            align: max_align,
            tail_padding,
            fields,
        });
    }

    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        collect_struct_layouts(child, bytes, out);
    }
}

fn primitive_size_align(ty: &str) -> (usize, usize) {
    let t = ty.trim();
    if t.starts_with('*') || (t.starts_with('&') && !t.contains("str") && !t.contains('[')) {
        return (8, 8);
    }
    if t.starts_with('&') {
        return (16, 8); // fat pointer (&str, &[T])
    }
    if let Some(inner) = t.strip_prefix('[').and_then(|s| s.strip_suffix(']'))
        && let Some((elem, count_str)) = inner.rsplit_once(';')
        && let Ok(count) = count_str.trim().parse::<usize>()
    {
        let (es, ea) = primitive_size_align(elem);
        return (es * count, ea);
    }
    match t {
        "()" => (0, 1),
        "bool" | "u8" | "i8" => (1, 1),
        "u16" | "i16" => (2, 2),
        "u32" | "i32" | "f32" | "char" => (4, 4),
        "u64" | "i64" | "f64" | "usize" | "isize" => (8, 8),
        "u128" | "i128" => (16, 16),
        "String" | "Vec" => (24, 8),
        _ if t.starts_with("Vec<") => (24, 8),
        _ if t.starts_with("Box<") => (8, 8),
        _ if t.starts_with("Option<") => (8, 8),
        _ => (8, 8),
    }
}

/// Reads plain text from the OS clipboard.
pub async fn clipboard_read_os() -> Result<String, String> {
    #[cfg(target_os = "windows")]
    let out = Command::new("powershell")
        .args(["-NoProfile", "-Command", "Get-Clipboard -Raw"])
        .output()
        .await
        .map_err(|e| format!("Failed to read OS clipboard: {e}"))?;

    #[cfg(target_os = "macos")]
    let out = Command::new("pbpaste")
        .output()
        .await
        .map_err(|e| format!("Failed to read OS clipboard: {e}"))?;

    #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
    let out = Command::new("xclip")
        .args(["-o", "-selection", "clipboard"])
        .output()
        .await
        .map_err(|e| format!("Failed to read OS clipboard: {e}"))?;

    Ok(String::from_utf8_lossy(&out.stdout).to_string())
}

/// Writes plain text to the OS clipboard using stdin so quoting/escaping is always safe.
pub async fn clipboard_write_os(text: &str) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    let mut child = Command::new("powershell")
        .args([
            "-NoProfile",
            "-Command",
            "Set-Clipboard -Value ([Console]::In.ReadToEnd())",
        ])
        .stdin(Stdio::piped())
        .spawn()
        .map_err(|e| format!("Failed to spawn Set-Clipboard: {e}"))?;

    #[cfg(target_os = "macos")]
    let mut child = Command::new("pbcopy")
        .stdin(Stdio::piped())
        .spawn()
        .map_err(|e| format!("Failed to spawn pbcopy: {e}"))?;

    #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
    let mut child = Command::new("xclip")
        .args(["-i", "-selection", "clipboard"])
        .stdin(Stdio::piped())
        .spawn()
        .map_err(|e| format!("Failed to spawn xclip: {e}"))?;

    if let Some(mut stdin) = child.stdin.take() {
        stdin
            .write_all(text.as_bytes())
            .await
            .map_err(|e| format!("Failed to write clipboard stdin: {e}"))?;
    }
    let status = child
        .wait()
        .await
        .map_err(|e| format!("Clipboard command failed: {e}"))?;
    if !status.success() {
        return Err("Clipboard command exited with non-zero status".to_string());
    }
    Ok(())
}

/// Lists installed WSL2 distributions (`wsl -l -q`).
pub async fn list_wsl_distros() -> WslDistrosReport {
    let fut = Command::new("wsl").args(["-l", "-q"]).output();
    match tokio::time::timeout(Duration::from_secs(10), fut).await {
        Ok(Ok(out)) => {
            // wsl.exe often emits UTF-16LE on Windows
            let raw = decode_wsl_output(&out.stdout);
            let distros: Vec<String> = raw
                .lines()
                .map(|l| l.trim().trim_matches('\0').to_string())
                .filter(|l| !l.is_empty())
                .collect();
            WslDistrosReport {
                available: out.status.success(),
                distros,
                output: raw.trim().to_string(),
            }
        }
        Ok(Err(e)) => WslDistrosReport {
            available: false,
            distros: Vec::new(),
            output: format!("wsl.exe unavailable: {e}"),
        },
        Err(_) => WslDistrosReport {
            available: false,
            distros: Vec::new(),
            output: "wsl -l -q timed out.".to_string(),
        },
    }
}

fn decode_wsl_output(bytes: &[u8]) -> String {
    if bytes.len() >= 2 && bytes.iter().skip(1).step_by(2).take(8).any(|&b| b == 0) {
        let u16s: Vec<u16> = bytes
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        String::from_utf16_lossy(&u16s)
    } else {
        String::from_utf8_lossy(bytes).to_string()
    }
}

/// Runs a Cargo command inside a WSL2 distro (`mode = "wsl"`) or over SSH (`mode = "ssh"`).
pub async fn run_remote_cargo(
    mode: &str,
    target: &str,
    remote_path: &str,
    cargo_args: &str,
) -> ToolCommandReport {
    let t = target.trim();
    let rp = remote_path.trim();
    let args = cargo_args.trim();
    if t.is_empty() || rp.is_empty() || args.is_empty() {
        return ToolCommandReport {
            available: true,
            success: false,
            output: "Target, remote path, and cargo arguments are all required.".to_string(),
        };
    }

    let safe_cmd = format!("cd '{}' && cargo {}", rp.replace('\'', "'\\''"), args);

    let fut = match mode {
        "wsl" => Command::new("wsl")
            .args(["-d", t, "--", "bash", "-lc", &safe_cmd])
            .output(),
        "ssh" => Command::new("ssh")
            .args([
                "-o",
                "BatchMode=yes",
                "-o",
                "ConnectTimeout=8",
                t,
                &safe_cmd,
            ])
            .output(),
        _ => {
            return ToolCommandReport {
                available: true,
                success: false,
                output: format!("Unsupported remote mode '{mode}'."),
            };
        }
    };

    match tokio::time::timeout(Duration::from_secs(45), fut).await {
        Ok(Ok(out)) => {
            let stdout = String::from_utf8_lossy(&out.stdout);
            let stderr = String::from_utf8_lossy(&out.stderr);
            ToolCommandReport {
                available: true,
                success: out.status.success(),
                output: truncate_bounded(format!("{stdout}\n{stderr}").trim(), MAX_DOMAIN_OUT),
            }
        }
        Ok(Err(e)) => ToolCommandReport {
            available: false,
            success: false,
            output: format!("Failed to launch {mode}: {e}"),
        },
        Err(_) => ToolCommandReport {
            available: true,
            success: false,
            output: format!("Remote {mode} command timed out after 45s."),
        },
    }
}

async fn run_cli_tool(
    program: &str,
    args: &[&str],
    cwd: Option<&Path>,
    missing_hint: &str,
    timeout_secs: u64,
) -> ToolCommandReport {
    let mut cmd = Command::new(program);
    cmd.args(args);
    if let Some(dir) = cwd {
        cmd.current_dir(dir);
    }
    match tokio::time::timeout(Duration::from_secs(timeout_secs), cmd.output()).await {
        Ok(Ok(out)) => {
            let stdout = String::from_utf8_lossy(&out.stdout);
            let stderr = String::from_utf8_lossy(&out.stderr);
            ToolCommandReport {
                available: true,
                success: out.status.success(),
                output: truncate_bounded(format!("{stdout}\n{stderr}").trim(), MAX_DOMAIN_OUT),
            }
        }
        Ok(Err(e)) => {
            let msg = if e.kind() == std::io::ErrorKind::NotFound {
                missing_hint.to_string()
            } else {
                format!("Failed to invoke {program}: {e}")
            };
            ToolCommandReport {
                available: false,
                success: false,
                output: msg,
            }
        }
        Err(_) => ToolCommandReport {
            available: true,
            success: false,
            output: format!("{program} timed out after {timeout_secs}s."),
        },
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct DockerStatusReport {
    pub docker_available: bool,
    pub has_dockerfile: bool,
    pub has_compose: bool,
    pub has_devcontainer: bool,
    pub containers_output: String,
}

/// Inspects workspace Docker/DevContainer files and lists running containers via `docker ps`.
pub async fn docker_status(root: &Path) -> DockerStatusReport {
    let has_dockerfile = root.join("Dockerfile").exists();
    let has_compose = root.join("docker-compose.yml").exists()
        || root.join("docker-compose.yaml").exists()
        || root.join("compose.yml").exists();
    let has_devcontainer = root
        .join(".devcontainer")
        .join("devcontainer.json")
        .exists();

    let rep = run_cli_tool(
        "docker",
        &[
            "ps",
            "--format",
            "table {{.ID}}\t{{.Image}}\t{{.Status}}\t{{.Names}}",
        ],
        Some(root),
        "Docker CLI is not installed or daemon is not running.",
        10,
    )
    .await;

    DockerStatusReport {
        docker_available: rep.available && rep.success,
        has_dockerfile,
        has_compose,
        has_devcontainer,
        containers_output: rep.output,
    }
}

/// Runs Docker/Compose actions (`build`, `compose-up`, `compose-down`, `stop`, `logs`) safely.
pub async fn docker_action(root: &Path, action: &str, target: Option<&str>) -> ToolCommandReport {
    let tgt = target.map(str::trim).unwrap_or("");
    match action {
        "build" => {
            let tag = if tgt.is_empty() {
                "angeronia-app:latest"
            } else {
                tgt
            };
            run_cli_tool(
                "docker",
                &["build", "-t", tag, "."],
                Some(root),
                "Docker CLI is not installed.",
                60,
            )
            .await
        }
        "compose-up" => {
            run_cli_tool(
                "docker",
                &["compose", "up", "-d"],
                Some(root),
                "Docker Compose unavailable.",
                60,
            )
            .await
        }
        "compose-down" => {
            run_cli_tool(
                "docker",
                &["compose", "down"],
                Some(root),
                "Docker Compose unavailable.",
                45,
            )
            .await
        }
        "stop" if !tgt.is_empty() => {
            run_cli_tool(
                "docker",
                &["stop", tgt],
                Some(root),
                "Docker unavailable.",
                20,
            )
            .await
        }
        "logs" if !tgt.is_empty() => {
            run_cli_tool(
                "docker",
                &["logs", "--tail", "80", tgt],
                Some(root),
                "Docker unavailable.",
                15,
            )
            .await
        }
        _ => ToolCommandReport {
            available: true,
            success: false,
            output: "Specify a valid Docker action and container/image target.".to_string(),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_hex_and_calculates_repr_c_layout() {
        let bits = decode_number_bits("0xDEADBEEF").unwrap();
        assert_eq!(bits.u64_val, 0xDEADBEEF);
        assert_eq!(bits.hex, "0x00000000DEADBEEF");

        let src = r#"
#[repr(C)]
struct Packet {
    flag: u8,
    id: u32,
    tail: u16,
}
"#;
        let layouts = calculate_repr_c_layout(src).unwrap();
        assert_eq!(layouts.len(), 1);
        assert_eq!(layouts[0].total_size, 12);
        assert_eq!(layouts[0].align, 4);
        assert_eq!(layouts[0].fields[1].offset, 4);
        assert_eq!(layouts[0].fields[1].padding_before, 3);
        assert_eq!(layouts[0].tail_padding, 2);
    }

    #[test]
    fn renders_rustdoc_comments() {
        let src = "//! Crate overview\n/// Adds `a` and `b`.\npub fn add(a: i32, b: i32) -> i32 { a + b }";
        let rep = render_rustdoc_preview(src, false);
        assert!(rep.crate_doc_html.contains("Crate overview"));
        assert_eq!(rep.items.len(), 1);
        assert!(rep.items[0].html.contains("<code>a</code>"));
    }
}
