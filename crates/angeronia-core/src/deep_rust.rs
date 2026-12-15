use crate::logging::truncate_bounded;
use crate::rust_tools::ToolCommandReport;
use serde::Serialize;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Duration;
use tokio::process::Command;

const MAX_DEEP_OUT: usize = 24_576;

/// Generates idiomatic `#[derive(Debug, Clone, Serialize, Deserialize)]` Rust structs from JSON, TOML, or SQL DDL.
pub fn generate_rust_structs(input: &str, format: &str, root_name: &str) -> Result<String, String> {
    let struct_name = to_pascal_case(if root_name.trim().is_empty() {
        "RootPayload"
    } else {
        root_name
    });
    let mut defs: BTreeMap<String, String> = BTreeMap::new();

    match format {
        "json" => {
            let val: serde_json::Value =
                serde_json::from_str(input).map_err(|e| format!("Invalid JSON: {e}"))?;
            json_to_struct(&struct_name, &val, &mut defs);
        }
        "toml" => {
            let doc: toml_edit::DocumentMut =
                input.parse().map_err(|e| format!("Invalid TOML: {e}"))?;
            let json_val = toml_item_to_json(doc.as_item());
            json_to_struct(&struct_name, &json_val, &mut defs);
        }
        "sql" => {
            sql_ddl_to_structs(input, &mut defs)?;
        }
        _ => return Err(format!("Unsupported schema format '{format}'.")),
    }

    if defs.is_empty() {
        return Err("No object/table definitions found to convert.".to_string());
    }

    let mut out = String::from("use serde::{Deserialize, Serialize};\n\n");
    for body in defs.values() {
        out.push_str(body);
        out.push('\n');
    }
    Ok(out.trim_end().to_string())
}

fn json_to_struct(
    name: &str,
    val: &serde_json::Value,
    defs: &mut BTreeMap<String, String>,
) -> String {
    match val {
        serde_json::Value::Null => "Option<serde_json::Value>".to_string(),
        serde_json::Value::Bool(_) => "bool".to_string(),
        serde_json::Value::Number(n) => {
            if n.is_i64() {
                "i64".to_string()
            } else if n.is_u64() {
                "u64".to_string()
            } else {
                "f64".to_string()
            }
        }
        serde_json::Value::String(_) => "String".to_string(),
        serde_json::Value::Array(arr) => {
            if let Some(first) = arr.first() {
                let inner = json_to_struct(&format!("{name}Item"), first, defs);
                format!("Vec<{inner}>")
            } else {
                "Vec<serde_json::Value>".to_string()
            }
        }
        serde_json::Value::Object(map) => {
            let mut s =
                format!("#[derive(Debug, Clone, Serialize, Deserialize)]\npub struct {name} {{\n");
            for (k, v) in map {
                let field = to_snake_case(k);
                let ty = json_to_struct(&to_pascal_case(k), v, defs);
                if field != *k {
                    s.push_str(&format!("    #[serde(rename = \"{k}\")]\n"));
                }
                s.push_str(&format!("    pub {field}: {ty},\n"));
            }
            s.push_str("}\n");
            defs.insert(name.to_string(), s);
            name.to_string()
        }
    }
}

fn toml_item_to_json(item: &toml_edit::Item) -> serde_json::Value {
    match item {
        toml_edit::Item::Value(v) => match v {
            toml_edit::Value::String(s) => serde_json::Value::String(s.value().clone()),
            toml_edit::Value::Integer(i) => serde_json::json!(*i.value()),
            toml_edit::Value::Float(f) => serde_json::json!(*f.value()),
            toml_edit::Value::Boolean(b) => serde_json::Value::Bool(*b.value()),
            toml_edit::Value::Datetime(dt) => serde_json::Value::String(dt.value().to_string()),
            toml_edit::Value::Array(arr) => serde_json::Value::Array(
                arr.iter()
                    .map(|x| toml_item_to_json(&toml_edit::Item::Value(x.clone())))
                    .collect(),
            ),
            toml_edit::Value::InlineTable(tbl) => {
                let mut m = serde_json::Map::new();
                for (k, v) in tbl.iter() {
                    m.insert(
                        k.to_string(),
                        toml_item_to_json(&toml_edit::Item::Value(v.clone())),
                    );
                }
                serde_json::Value::Object(m)
            }
        },
        toml_edit::Item::Table(tbl) => {
            let mut m = serde_json::Map::new();
            for (k, v) in tbl.iter() {
                m.insert(k.to_string(), toml_item_to_json(v));
            }
            serde_json::Value::Object(m)
        }
        toml_edit::Item::ArrayOfTables(arr) => serde_json::Value::Array(
            arr.iter()
                .map(|t| toml_item_to_json(&toml_edit::Item::Table(t.clone())))
                .collect(),
        ),
        toml_edit::Item::None => serde_json::Value::Null,
    }
}

fn sql_ddl_to_structs(sql: &str, defs: &mut BTreeMap<String, String>) -> Result<(), String> {
    let re = regex::Regex::new(
        r"(?is)CREATE\s+TABLE\s+(?:IF\s+NOT\s+EXISTS\s+)?[`\x22]?(\w+)[`\x22]?\s*\((.*?)\)",
    )
    .map_err(|e| e.to_string())?;
    for cap in re.captures_iter(sql) {
        let tbl = to_pascal_case(&cap[1]);
        let cols_raw = &cap[2];
        let mut s =
            format!("#[derive(Debug, Clone, Serialize, Deserialize)]\npub struct {tbl} {{\n");
        for line in cols_raw.split(',') {
            let t = line.trim();
            if t.is_empty()
                || t.to_ascii_uppercase().starts_with("PRIMARY ")
                || t.to_ascii_uppercase().starts_with("FOREIGN ")
                || t.to_ascii_uppercase().starts_with("CONSTRAINT ")
                || t.to_ascii_uppercase().starts_with("UNIQUE ")
            {
                continue;
            }
            let mut parts = t.split_whitespace();
            let Some(col_raw) = parts.next() else {
                continue;
            };
            let Some(ty_raw) = parts.next() else { continue };
            let col = to_snake_case(col_raw.trim_matches(|c| c == '`' || c == '"'));
            let up = ty_raw.to_ascii_uppercase();
            let base_ty = if up.contains("BIGINT") || up.contains("INT8") {
                "i64"
            } else if up.contains("INT") {
                "i32"
            } else if up.contains("BOOL") {
                "bool"
            } else if up.contains("REAL")
                || up.contains("FLOAT")
                || up.contains("DOUBLE")
                || up.contains("NUMERIC")
            {
                "f64"
            } else if up.contains("BLOB") || up.contains("BYTEA") {
                "Vec<u8>"
            } else {
                "String"
            };
            let not_null = t.to_ascii_uppercase().contains("NOT NULL")
                || t.to_ascii_uppercase().contains("PRIMARY KEY");
            let final_ty = if not_null {
                base_ty.to_string()
            } else {
                format!("Option<{base_ty}>")
            };
            s.push_str(&format!("    pub {col}: {final_ty},\n"));
        }
        s.push_str("}\n");
        defs.insert(tbl, s);
    }
    Ok(())
}

fn to_pascal_case(s: &str) -> String {
    let mut out = String::new();
    for part in s.split(|c: char| !c.is_ascii_alphanumeric()) {
        if part.is_empty() {
            continue;
        }
        let mut ch = part.chars();
        if let Some(first) = ch.next() {
            out.push(first.to_ascii_uppercase());
            out.push_str(ch.as_str());
        }
    }
    if out.is_empty() {
        "Item".to_string()
    } else {
        out
    }
}

fn to_snake_case(s: &str) -> String {
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if c.is_ascii_uppercase() {
            if i > 0 && !out.ends_with('_') {
                out.push('_');
            }
            out.push(c.to_ascii_lowercase());
        } else if c.is_ascii_alphanumeric() {
            out.push(c);
        } else if !out.ends_with('_') {
            out.push('_');
        }
    }
    let clean = out.trim_matches('_').to_string();
    match clean.as_str() {
        "type" | "match" | "fn" | "mod" | "impl" | "loop" | "ref" | "in" | "as" => {
            format!("r#{clean}")
        }
        "" => "field".to_string(),
        _ => clean,
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct CriterionBenchItem {
    pub name: String,
    pub mean_ns: f64,
    pub median_ns: f64,
    pub change_pct: Option<f64>,
}

/// Scans `target/criterion/**/new/estimates.json` for real benchmark measurements.
pub fn scan_criterion_benchmarks(root: &Path) -> Vec<CriterionBenchItem> {
    let crit_dir = root.join("target").join("criterion");
    if !crit_dir.is_dir() {
        return Vec::new();
    }
    let mut items = Vec::new();
    for entry in ignore::WalkBuilder::new(&crit_dir)
        .hidden(false)
        .git_ignore(false)
        .build()
        .flatten()
    {
        let p = entry.path();
        if p.file_name().and_then(|n| n.to_str()) == Some("estimates.json")
            && p.parent()
                .and_then(|d| d.file_name())
                .and_then(|n| n.to_str())
                == Some("new")
            && let Ok(raw) = std::fs::read_to_string(p)
            && let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw)
        {
            let mean_ns = val
                .get("mean")
                .and_then(|m| m.get("point_estimate"))
                .and_then(|v| v.as_f64())
                .unwrap_or(0.0);
            let median_ns = val
                .get("median")
                .and_then(|m| m.get("point_estimate"))
                .and_then(|v| v.as_f64())
                .unwrap_or(0.0);
            let bench_dir = p.parent().and_then(|d| d.parent());
            let name = bench_dir
                .and_then(|d| d.strip_prefix(&crit_dir).ok())
                .map(|r| r.to_string_lossy().replace('\\', "/"))
                .unwrap_or_else(|| "bench".to_string());

            let change_pct = bench_dir
                .map(|d| d.join("base").join("estimates.json"))
                .filter(|bp| bp.exists())
                .and_then(|bp| std::fs::read_to_string(bp).ok())
                .and_then(|bs| serde_json::from_str::<serde_json::Value>(&bs).ok())
                .and_then(|bv| {
                    bv.get("mean")
                        .and_then(|m| m.get("point_estimate"))
                        .and_then(|v| v.as_f64())
                })
                .filter(|&base| base > 0.0)
                .map(|base| ((mean_ns - base) / base) * 100.0);

            items.push(CriterionBenchItem {
                name,
                mean_ns,
                median_ns,
                change_pct,
            });
        }
    }
    items
}

/// Runs `cargo tree -d` to detect duplicate dependency versions in `Cargo.lock`.
pub async fn run_cargo_tree_duplicates(root: &Path) -> ToolCommandReport {
    let fut = Command::new("cargo")
        .args(["tree", "-d"])
        .current_dir(root)
        .output();
    match tokio::time::timeout(Duration::from_secs(20), fut).await {
        Ok(Ok(out)) => {
            let stdout = String::from_utf8_lossy(&out.stdout);
            let stderr = String::from_utf8_lossy(&out.stderr);
            let combined = format!("{stdout}\n{stderr}").trim().to_string();
            ToolCommandReport {
                available: true,
                success: out.status.success(),
                output: truncate_bounded(
                    if combined.is_empty() {
                        "No duplicate crate versions found in Cargo.lock."
                    } else {
                        &combined
                    },
                    MAX_DEEP_OUT,
                ),
            }
        }
        Ok(Err(e)) => ToolCommandReport {
            available: false,
            success: false,
            output: format!("Failed to run cargo tree -d: {e}"),
        },
        Err(_) => ToolCommandReport {
            available: true,
            success: false,
            output: "cargo tree -d timed out after 20s.".to_string(),
        },
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct BacktraceFrame {
    pub symbol: String,
    pub file: Option<String>,
    pub line: Option<u32>,
    pub is_workspace: bool,
}

/// Parses `RUST_BACKTRACE=1` output into clickable workspace vs external stack frames.
pub fn parse_rust_backtrace(root: Option<&Path>, trace: &str) -> Vec<BacktraceFrame> {
    let re_at = regex::Regex::new(r"^\s*at\s+(.+):(\d+)(?::\d+)?\s*$").ok();
    let mut frames = Vec::new();
    let mut pending_sym = String::new();

    for raw in trace.lines() {
        let trimmed = raw.trim();
        if let Some(ref re) = re_at
            && let Some(cap) = re.captures(trimmed)
        {
            let file_raw = cap[1].trim().to_string();
            let line_num = cap[2].parse::<u32>().ok();
            let resolved = if let Some(ws) = root {
                let cand = ws.join(&file_raw);
                if cand.exists() {
                    cand.to_string_lossy().to_string()
                } else {
                    file_raw.clone()
                }
            } else {
                file_raw.clone()
            };
            let is_ws = !file_raw.starts_with("/rustc/")
                && !file_raw.contains(".cargo\\registry")
                && !file_raw.contains(".cargo/registry")
                && Path::new(&resolved).exists();

            frames.push(BacktraceFrame {
                symbol: if pending_sym.is_empty() {
                    file_raw
                } else {
                    std::mem::take(&mut pending_sym)
                },
                file: Some(resolved),
                line: line_num,
                is_workspace: is_ws,
            });
        } else if trimmed.contains(": ")
            && trimmed.chars().next().is_some_and(|c| c.is_ascii_digit())
        {
            pending_sym = trimmed.to_string();
        }
    }
    frames
}

#[derive(Debug, Clone, Serialize)]
pub struct RegexTestReport {
    pub valid: bool,
    pub error: Option<String>,
    pub match_count: usize,
    pub matches: Vec<String>,
}

/// Tests a Rust `regex` pattern against sample text, returning matches and capture groups.
pub fn test_rust_regex(pattern: &str, text: &str) -> RegexTestReport {
    match regex::Regex::new(pattern) {
        Ok(re) => {
            let mut matches = Vec::new();
            for cap in re.captures_iter(text).take(100) {
                let full = cap.get(0).map(|m| m.as_str()).unwrap_or("");
                if cap.len() > 1 {
                    let groups: Vec<String> = (1..cap.len())
                        .map(|i| format!("${i}={}", cap.get(i).map(|m| m.as_str()).unwrap_or("")))
                        .collect();
                    matches.push(format!("{full}  [{}]", groups.join(", ")));
                } else {
                    matches.push(full.to_string());
                }
            }
            RegexTestReport {
                valid: true,
                error: None,
                match_count: matches.len(),
                matches,
            }
        }
        Err(e) => RegexTestReport {
            valid: false,
            error: Some(e.to_string()),
            match_count: 0,
            matches: Vec::new(),
        },
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct TracingLogEvent {
    pub timestamp: String,
    pub level: String,
    pub target: String,
    pub message: String,
}

/// Parses `tracing-subscriber` JSON lines into structured async/telemetry events.
pub fn parse_tracing_ndjson(ndjson: &str) -> Vec<TracingLogEvent> {
    let mut events = Vec::new();
    for line in ndjson.lines().take(300) {
        let t = line.trim();
        if t.is_empty() {
            continue;
        }
        if let Ok(val) = serde_json::from_str::<serde_json::Value>(t) {
            let timestamp = val
                .get("timestamp")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let level = val
                .get("level")
                .and_then(|v| v.as_str())
                .unwrap_or("INFO")
                .to_string();
            let target = val
                .get("target")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let message = val
                .get("fields")
                .and_then(|f| f.get("message"))
                .or_else(|| val.get("message"))
                .and_then(|v| v.as_str())
                .unwrap_or(t)
                .to_string();
            events.push(TracingLogEvent {
                timestamp,
                level,
                target,
                message,
            });
        }
    }
    events
}

#[derive(Debug, Clone, Serialize)]
pub struct BinaryInspectReport {
    pub format: String,
    pub size_bytes: u64,
    pub sections_output: String,
    pub strings_sample: Vec<String>,
}

/// Inspects an ELF / PE / Mach-O binary: magic format, section headers (`llvm-objdump`/`objdump`), and ASCII strings.
pub async fn inspect_binary_file(path: &Path) -> Result<BinaryInspectReport, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("Failed to read binary: {e}"))?;
    let size_bytes = bytes.len() as u64;
    let format = if bytes.starts_with(b"MZ") {
        "Windows PE (MZ)".to_string()
    } else if bytes.starts_with(b"\x7fELF") {
        let bits = if bytes.get(4) == Some(&2) {
            "64-bit"
        } else {
            "32-bit"
        };
        format!("ELF ({bits})")
    } else if bytes.len() >= 4
        && matches!(
            &bytes[..4],
            [0xCF, 0xFA, 0xED, 0xFE] | [0xFE, 0xED, 0xFA, 0xCF] | [0xCA, 0xFE, 0xBA, 0xBE]
        )
    {
        "Mach-O".to_string()
    } else {
        "Raw / Unknown Binary".to_string()
    };

    let mut strings_sample = Vec::new();
    let mut cur = String::new();
    for &b in bytes.iter().take(512 * 1024) {
        if (0x20..=0x7E).contains(&b) {
            cur.push(b as char);
        } else {
            if cur.len() >= 6 {
                strings_sample.push(std::mem::take(&mut cur));
                if strings_sample.len() >= 80 {
                    break;
                }
            }
            cur.clear();
        }
    }

    let mut sections_output = String::new();
    for tool in ["llvm-objdump", "objdump"] {
        if let Ok(Ok(out)) = tokio::time::timeout(
            Duration::from_secs(10),
            Command::new(tool).arg("-h").arg(path).output(),
        )
        .await
            && out.status.success()
        {
            sections_output = truncate_bounded(&String::from_utf8_lossy(&out.stdout), 12_000);
            break;
        }
    }
    if sections_output.is_empty() {
        sections_output = format!(
            "Detected {format} ({size_bytes} bytes). Install `llvm-objdump` or `binutils` for full section tables."
        );
    }

    Ok(BinaryInspectReport {
        format,
        size_bytes,
        sections_output,
        strings_sample,
    })
}

#[derive(Debug, Clone, Serialize)]
pub struct CargoDocReport {
    pub success: bool,
    pub index_path: Option<String>,
    pub output: String,
}

/// Runs `cargo doc --no-deps` and locates the generated `index.html`.
pub async fn build_cargo_doc(root: &Path) -> CargoDocReport {
    let fut = Command::new("cargo")
        .args(["doc", "--no-deps"])
        .current_dir(root)
        .output();
    match tokio::time::timeout(Duration::from_secs(60), fut).await {
        Ok(Ok(out)) => {
            let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
            let doc_dir = root.join("target").join("doc");
            let mut index_path = None;
            if doc_dir.is_dir()
                && let Ok(entries) = std::fs::read_dir(&doc_dir)
            {
                for e in entries.flatten() {
                    let cand = e.path().join("index.html");
                    if cand.is_file() {
                        index_path = Some(cand.to_string_lossy().to_string());
                        break;
                    }
                }
            }
            CargoDocReport {
                success: out.status.success(),
                index_path,
                output: truncate_bounded(&stderr, MAX_DEEP_OUT),
            }
        }
        Ok(Err(e)) => CargoDocReport {
            success: false,
            index_path: None,
            output: format!("Failed to invoke cargo doc: {e}"),
        },
        Err(_) => CargoDocReport {
            success: false,
            index_path: None,
            output: "cargo doc timed out after 60s.".to_string(),
        },
    }
}

/// Scaffolds a real Cargo project from curated templates (`cli-clap`, `axum-api`, `lib-crate`, `bevy-ecs`, `embedded-nostd`).
pub fn scaffold_rust_project(
    parent_dir: &Path,
    project_name: &str,
    template: &str,
) -> Result<String, String> {
    let clean_name: String = project_name
        .trim()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect();
    if clean_name.is_empty() {
        return Err("Project name cannot be empty.".to_string());
    }
    let root = parent_dir.join(&clean_name);
    if root.exists() {
        return Err(format!("Directory already exists: {}", root.display()));
    }
    let src_dir = root.join("src");
    std::fs::create_dir_all(&src_dir).map_err(|e| e.to_string())?;

    let (cargo_toml, main_rs, is_lib) = match template {
        "axum-api" => (
            format!(
                "[package]\nname = \"{clean_name}\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[dependencies]\naxum = \"0.8\"\ntokio = {{ version = \"1\", features = [\"full\"] }}\n"
            ),
            "use axum::{routing::get, Router};\n\n#[tokio::main]\nasync fn main() {\n    let app = Router::new().route(\"/\", get(|| async { \"Ave, Angeronia!\" }));\n    let listener = tokio::net::TcpListener::bind(\"127.0.0.1:3000\").await.unwrap();\n    axum::serve(listener, app).await.unwrap();\n}\n".to_string(),
            false,
        ),
        "cli-clap" => (
            format!(
                "[package]\nname = \"{clean_name}\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[dependencies]\nclap = {{ version = \"4\", features = [\"derive\"] }}\n"
            ),
            "use clap::Parser;\n\n#[derive(Parser)]\n#[command(version, about)]\nstruct Cli {\n    #[arg(short, long, default_value = \"World\")]\n    name: String,\n}\n\nfn main() {\n    let cli = Cli::parse();\n    println!(\"Hello, {}!\", cli.name);\n}\n".to_string(),
            false,
        ),
        "lib-crate" => (
            format!("[package]\nname = \"{clean_name}\"\nversion = \"0.1.0\"\nedition = \"2024\"\n"),
            "pub fn add(left: u64, right: u64) -> u64 {\n    left + right\n}\n\n#[cfg(test)]\nmod tests {\n    use super::*;\n    #[test]\n    fn it_works() { assert_eq!(add(2, 2), 4); }\n}\n".to_string(),
            true,
        ),
        "embedded-nostd" => (
            format!(
                "[package]\nname = \"{clean_name}\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[dependencies]\ncortex-m = \"0.7\"\ncortex-m-rt = \"0.7\"\npanic-halt = \"1.0\"\n"
            ),
            "#![no_std]\n#![no_main]\nuse panic_halt as _;\nuse cortex_m_rt::entry;\n\n#[entry]\nfn main() -> ! {\n    loop {}\n}\n".to_string(),
            false,
        ),
        _ => (
            format!("[package]\nname = \"{clean_name}\"\nversion = \"0.1.0\"\nedition = \"2024\"\n"),
            "fn main() {\n    println!(\"Salve, Angeronia!\");\n}\n".to_string(),
            false,
        ),
    };

    std::fs::write(root.join("Cargo.toml"), cargo_toml).map_err(|e| e.to_string())?;
    let entry_file = if is_lib { "lib.rs" } else { "main.rs" };
    std::fs::write(src_dir.join(entry_file), main_rs).map_err(|e| e.to_string())?;

    Ok(PathBuf::from(&root).to_string_lossy().to_string())
}

/// Executes a GraphQL query via HTTP POST.
pub async fn run_graphql_query(
    url: &str,
    query: &str,
    variables_json: Option<&str>,
) -> Result<String, String> {
    let vars: serde_json::Value = match variables_json.map(str::trim).filter(|s| !s.is_empty()) {
        Some(v) => serde_json::from_str(v).map_err(|e| format!("Invalid variables JSON: {e}"))?,
        None => serde_json::json!({}),
    };
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(15))
        .build()
        .map_err(|e| e.to_string())?;
    let resp = client
        .post(url.trim())
        .json(&serde_json::json!({ "query": query, "variables": vars }))
        .send()
        .await
        .map_err(|e| format!("GraphQL request failed: {e}"))?;
    let text = resp.text().await.unwrap_or_default();
    if let Ok(val) = serde_json::from_str::<serde_json::Value>(&text) {
        Ok(serde_json::to_string_pretty(&val).unwrap_or(text))
    } else {
        Ok(text)
    }
}

/// Invokes `grpcurl` for gRPC endpoint inspection or RPC calls.
pub async fn run_grpcurl(
    endpoint: &str,
    method: Option<&str>,
    payload_json: Option<&str>,
) -> ToolCommandReport {
    let mut args = vec!["-plaintext".to_string()];
    if let Some(p) = payload_json.map(str::trim).filter(|s| !s.is_empty()) {
        args.push("-d".to_string());
        args.push(p.to_string());
    }
    args.push(endpoint.trim().to_string());
    if let Some(m) = method.map(str::trim).filter(|s| !s.is_empty()) {
        args.push(m.to_string());
    } else {
        args.push("list".to_string());
    }

    let fut = Command::new("grpcurl").args(&args).output();
    match tokio::time::timeout(Duration::from_secs(15), fut).await {
        Ok(Ok(out)) => ToolCommandReport {
            available: true,
            success: out.status.success(),
            output: truncate_bounded(
                format!(
                    "{}\n{}",
                    String::from_utf8_lossy(&out.stdout),
                    String::from_utf8_lossy(&out.stderr)
                )
                .trim(),
                MAX_DEEP_OUT,
            ),
        },
        Ok(Err(e)) => ToolCommandReport {
            available: false,
            success: false,
            output: if e.kind() == std::io::ErrorKind::NotFound {
                "grpcurl not installed. Install from https://github.com/fullstorydev/grpcurl"
                    .to_string()
            } else {
                format!("Failed to invoke grpcurl: {e}")
            },
        },
        Err(_) => ToolCommandReport {
            available: true,
            success: false,
            output: "grpcurl timed out.".to_string(),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_rust_structs_from_json_and_sql() {
        let json = r#"{"userId": 42, "displayName": "Abhishek", "tags": ["rust"]}"#;
        let out = generate_rust_structs(json, "json", "Profile").unwrap();
        assert!(out.contains("pub struct Profile"));
        assert!(out.contains("#[serde(rename = \"userId\")]"));
        assert!(out.contains("pub user_id: i64"));

        let sql = "CREATE TABLE users (id BIGINT PRIMARY KEY, bio TEXT);";
        let sql_out = generate_rust_structs(sql, "sql", "Users").unwrap();
        assert!(sql_out.contains("pub id: i64"));
        assert!(sql_out.contains("pub bio: Option<String>"));
    }

    #[test]
    fn tests_rust_regex_and_tracing() {
        let rep = test_rust_regex(r"(\w+)=(\d+)", "a=10 b=20");
        assert!(rep.valid);
        assert_eq!(rep.match_count, 2);

        let logs = parse_tracing_ndjson(
            r#"{"timestamp":"2026-01-01","level":"INFO","target":"app","fields":{"message":"started"}}"#,
        );
        assert_eq!(logs.len(), 1);
        assert_eq!(logs[0].message, "started");
    }
}
