use crate::forum::list_installed_crates;
use crate::logging::log_event;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::Path;
use std::process::Command;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ExtensionCategory {
    Frontend,
    Backend,
    Fullstack,
    Gamedev,
    Embedded,
    Database,
    Cli,
    Core,
    Studio,
    Language,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum RequirementKind {
    Binary,
    RustupTarget,
    Crate,
}

/// A compiler, CLI tool, rustup target, or crate registered by an extension.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolchainRequirement {
    pub id: String,
    pub name: String,
    pub kind: RequirementKind,
    pub check_cmd: Option<String>,
    pub version_args: Vec<String>,
    pub rustup_target: Option<String>,
    pub crate_name: Option<String>,
    pub specific_url: Option<String>,
    pub generic_url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CrateConstraint {
    pub crate_name: String,
    pub major_version: String,
}

/// An Angeronia extension manifest (built-in or loaded from `.angeronia/extensions/*.json`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExtensionManifest {
    pub id: String,
    pub name: String,
    pub version: String,
    pub category: ExtensionCategory,
    pub description: String,
    pub enabled: bool,
    pub builtin: bool,
    pub keybindings: Vec<String>,
    pub snippet_hooks: Vec<String>,
    #[serde(default)]
    pub file_extensions: Vec<String>,
    pub crate_constraints: Vec<CrateConstraint>,
    pub requirements: Vec<ToolchainRequirement>,
}

/// Live scan result for a single registered requirement.
#[derive(Debug, Clone, Serialize)]
pub struct ScannedRequirement {
    pub extension_id: String,
    pub requirement_id: String,
    pub name: String,
    pub kind: RequirementKind,
    pub installed: bool,
    pub resolved_path: Option<String>,
    pub version_output: Option<String>,
    pub download_url: String,
    pub is_specific_url: bool,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ConflictKind {
    Keybinding,
    SnippetHook,
    CrateConstraint,
    FileExtension,
}

/// A detected conflict between two enabled extensions.
#[derive(Debug, Clone, Serialize)]
pub struct ExtensionConflict {
    pub id: String,
    pub kind: ConflictKind,
    pub resource: String,
    pub extension_a: String,
    pub extension_b: String,
    pub resolved_winner: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConflictResolution {
    pub conflict_id: String,
    pub winner_extension_id: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct PantheonStateReport {
    pub extensions: Vec<ExtensionManifest>,
    pub requirements: Vec<ScannedRequirement>,
    pub conflicts: Vec<ExtensionConflict>,
}

#[derive(Debug, Clone, Serialize)]
pub struct FrameworkSnippet {
    pub extension_id: String,
    pub title: String,
    pub description: String,
    pub code: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct FrameworkInsight {
    pub framework: String,
    pub kind: String,
    pub label: String,
    pub line: u32,
}

/// Returns ready-to-insert framework snippets provided by active Pantheon extensions.
pub fn framework_snippets() -> Vec<FrameworkSnippet> {
    vec![
        FrameworkSnippet {
            extension_id: "ext-axum".to_string(),
            title: "Axum Router + Handler".to_string(),
            description: "Async HTTP GET endpoint with JSON response".to_string(),
            code: "use axum::{routing::get, Json, Router};\n\nasync fn health() -> Json<serde_json::Value> {\n    Json(serde_json::json!({ \"status\": \"ok\" }))\n}\n\npub fn app() -> Router {\n    Router::new().route(\"/health\", get(health))\n}\n".to_string(),
        },
        FrameworkSnippet {
            extension_id: "ext-leptos".to_string(),
            title: "Leptos Reactive Component".to_string(),
            description: "Signal-driven #[component] counter".to_string(),
            code: "use leptos::prelude::*;\n\n#[component]\npub fn Counter() -> impl IntoView {\n    let (count, set_count) = signal(0);\n    view! {\n        <button on:click=move |_| *set_count.write() += 1>\n            \"Count: \" {count}\n        </button>\n    }\n}\n".to_string(),
        },
        FrameworkSnippet {
            extension_id: "ext-dioxus".to_string(),
            title: "Dioxus RSX Component".to_string(),
            description: "Reactive rsx! UI component".to_string(),
            code: "use dioxus::prelude::*;\n\n#[component]\npub fn App() -> Element {\n    let mut count = use_signal(|| 0);\n    rsx! {\n        button { onclick: move |_| count += 1, \"Clicks: {count}\" }\n    }\n}\n".to_string(),
        },
        FrameworkSnippet {
            extension_id: "ext-bevy".to_string(),
            title: "Bevy ECS System".to_string(),
            description: "Component + Query system for Bevy".to_string(),
            code: "use bevy::prelude::*;\n\n#[derive(Component)]\npub struct Velocity(pub Vec2);\n\npub fn move_entities(mut query: Query<(&mut Transform, &Velocity)>, time: Res<Time>) {\n    for (mut tf, vel) in &mut query {\n        tf.translation += (vel.0 * time.delta_secs()).extend(0.0);\n    }\n}\n".to_string(),
        },
        FrameworkSnippet {
            extension_id: "ext-sqlx".to_string(),
            title: "SQLx Typed Query".to_string(),
            description: "Compile-time checked PostgreSQL/SQLite query".to_string(),
            code: "pub async fn fetch_user_count(pool: &sqlx::PgPool) -> Result<i64, sqlx::Error> {\n    let row: (i64,) = sqlx::query_as(\"SELECT COUNT(*) FROM users\")\n        .fetch_one(pool)\n        .await?;\n    Ok(row.0)\n}\n".to_string(),
        },
        FrameworkSnippet {
            extension_id: "ext-tauri".to_string(),
            title: "Tauri v2 Command".to_string(),
            description: "Async #[tauri::command] handler".to_string(),
            code: "#[tauri::command]\npub async fn greet_sanctum(name: String) -> Result<String, String> {\n    Ok(format!(\"Ave, {name}!\"))\n}\n".to_string(),
        },
        FrameworkSnippet {
            extension_id: "ext-ratatui".to_string(),
            title: "Ratatui Frame Renderer".to_string(),
            description: "Bordered Paragraph widget layout".to_string(),
            code: "use ratatui::{widgets::{Block, Borders, Paragraph}, Frame};\n\npub fn draw_ui(frame: &mut Frame) {\n    let block = Block::default().title(\"Angeronia TUI\").borders(Borders::ALL);\n    frame.render_widget(Paragraph::new(\"Ave, Rust!\").block(block), frame.area());\n}\n".to_string(),
        },
        FrameworkSnippet {
            extension_id: "ext-serde".to_string(),
            title: "Serde Struct Derive".to_string(),
            description: "JSON-ready Serialize/Deserialize model".to_string(),
            code: "use serde::{Deserialize, Serialize};\n\n#[derive(Debug, Clone, Serialize, Deserialize)]\n#[serde(rename_all = \"camelCase\")]\npub struct SanctumConfig {\n    pub workspace_name: String,\n    pub edition: u16,\n}\n".to_string(),
        },
        FrameworkSnippet {
            extension_id: "ext-clap".to_string(),
            title: "Clap v4 Derive CLI".to_string(),
            description: "Typed CLI parser with subcommands".to_string(),
            code: "use clap::{Parser, Subcommand};\n\n#[derive(Parser)]\n#[command(version, about)]\npub struct Cli {\n    #[command(subcommand)]\n    pub command: Commands,\n}\n\n#[derive(Subcommand)]\npub enum Commands {\n    Forge { #[arg(short, long)] release: bool },\n}\n".to_string(),
        },
        FrameworkSnippet {
            extension_id: "ext-tokio".to_string(),
            title: "Tokio mpsc Channel Worker".to_string(),
            description: "Spawned async background worker".to_string(),
            code: "pub async fn run_worker() {\n    let (tx, mut rx) = tokio::sync::mpsc::channel::<String>(32);\n    tokio::spawn(async move { let _ = tx.send(\"Ignis\".into()).await; });\n    if let Some(msg) = rx.recv().await { println!(\"{msg}\"); }\n}\n".to_string(),
        },
        FrameworkSnippet {
            extension_id: "ext-wasm".to_string(),
            title: "wasm-bindgen Export".to_string(),
            description: "Exported Rust function for JS/WebAssembly".to_string(),
            code: "use wasm_bindgen::prelude::*;\n\n#[wasm_bindgen]\npub fn fib(n: u32) -> u32 {\n    match n { 0 | 1 => n, _ => fib(n - 1) + fib(n - 2) }\n}\n".to_string(),
        },
    ]
}

/// Scans Rust source for framework-specific patterns (Axum routes, Leptos/Dioxus components, Bevy systems, Tauri commands).
pub fn analyze_framework_patterns(source: &str) -> Vec<FrameworkInsight> {
    let mut insights = Vec::new();
    for (idx, line) in source.lines().enumerate() {
        let trimmed = line.trim();
        let ln = (idx + 1) as u32;
        if trimmed.contains(".route(") {
            insights.push(FrameworkInsight {
                framework: "Axum".to_string(),
                kind: "Route".to_string(),
                label: trimmed.chars().take(80).collect(),
                line: ln,
            });
        } else if trimmed.starts_with("#[component]") {
            insights.push(FrameworkInsight {
                framework: "Leptos/Dioxus".to_string(),
                kind: "Component".to_string(),
                label: trimmed.to_string(),
                line: ln,
            });
        } else if trimmed.starts_with("#[tauri::command]") {
            insights.push(FrameworkInsight {
                framework: "Tauri".to_string(),
                kind: "Command".to_string(),
                label: trimmed.to_string(),
                line: ln,
            });
        } else if trimmed.contains("Query<") && trimmed.contains("fn ") {
            insights.push(FrameworkInsight {
                framework: "Bevy".to_string(),
                kind: "ECS System".to_string(),
                label: trimmed.chars().take(80).collect(),
                line: ln,
            });
        } else if trimmed.contains("sqlx::query") {
            insights.push(FrameworkInsight {
                framework: "SQLx".to_string(),
                kind: "Query".to_string(),
                label: trimmed.chars().take(80).collect(),
                line: ln,
            });
        }
    }
    insights
}

/// Built-in ecosystem extensions for popular Rust frontend & backend stacks.
pub fn builtin_extensions() -> Vec<ExtensionManifest> {
    vec![
        ExtensionManifest {
            id: "ext-tauri".to_string(),
            name: "Tauri v2 Desktop".to_string(),
            version: "2.0.0".to_string(),
            category: ExtensionCategory::Fullstack,
            description: "Desktop WebView shell, IPC channels, and native bundling.".to_string(),
            enabled: true,
            builtin: true,
            keybindings: vec!["Ctrl+Shift+B".to_string()],
            snippet_hooks: vec!["webview-preview".to_string()],
            file_extensions: vec![],
            crate_constraints: vec![CrateConstraint {
                crate_name: "tauri".to_string(),
                major_version: "2".to_string(),
            }],
            requirements: vec![
                ToolchainRequirement {
                    id: "req-cargo".to_string(),
                    name: "cargo".to_string(),
                    kind: RequirementKind::Binary,
                    check_cmd: Some("cargo".to_string()),
                    version_args: vec!["--version".to_string()],
                    rustup_target: None,
                    crate_name: None,
                    specific_url: Some("https://rustup.rs/".to_string()),
                    generic_url: "https://www.rust-lang.org/tools/install".to_string(),
                },
                ToolchainRequirement {
                    id: "req-node".to_string(),
                    name: "node".to_string(),
                    kind: RequirementKind::Binary,
                    check_cmd: Some("node".to_string()),
                    version_args: vec!["--version".to_string()],
                    rustup_target: None,
                    crate_name: None,
                    specific_url: Some("https://nodejs.org/en/download".to_string()),
                    generic_url: "https://nodejs.org/".to_string(),
                },
            ],
        },
        ExtensionManifest {
            id: "ext-leptos".to_string(),
            name: "Leptos WASM".to_string(),
            version: "0.7.0".to_string(),
            category: ExtensionCategory::Frontend,
            description: "Fine-grained reactive Rust web & WASM framework.".to_string(),
            enabled: false,
            builtin: true,
            keybindings: vec!["Ctrl+Shift+W".to_string()],
            snippet_hooks: vec!["wasm-preview".to_string()],
            file_extensions: vec![],
            crate_constraints: vec![CrateConstraint {
                crate_name: "leptos".to_string(),
                major_version: "0.7".to_string(),
            }],
            requirements: vec![
                ToolchainRequirement {
                    id: "req-wasm-target".to_string(),
                    name: "wasm32-unknown-unknown".to_string(),
                    kind: RequirementKind::RustupTarget,
                    check_cmd: None,
                    version_args: vec![],
                    rustup_target: Some("wasm32-unknown-unknown".to_string()),
                    crate_name: None,
                    specific_url: Some("https://rustwasm.github.io/docs/book/".to_string()),
                    generic_url: "https://rustup.rs/".to_string(),
                },
                ToolchainRequirement {
                    id: "req-trunk".to_string(),
                    name: "trunk".to_string(),
                    kind: RequirementKind::Binary,
                    check_cmd: Some("trunk".to_string()),
                    version_args: vec!["--version".to_string()],
                    rustup_target: None,
                    crate_name: None,
                    specific_url: Some("https://trunkrs.dev/#install".to_string()),
                    generic_url: "https://crates.io/crates/trunk".to_string(),
                },
            ],
        },
        ExtensionManifest {
            id: "ext-dioxus".to_string(),
            name: "Dioxus UI".to_string(),
            version: "0.6.0".to_string(),
            category: ExtensionCategory::Frontend,
            description: "Cross-platform RSX UI framework for desktop, web, and mobile."
                .to_string(),
            enabled: false,
            builtin: true,
            keybindings: vec!["Ctrl+Shift+W".to_string()],
            snippet_hooks: vec!["wasm-preview".to_string()],
            file_extensions: vec![],
            crate_constraints: vec![CrateConstraint {
                crate_name: "dioxus".to_string(),
                major_version: "0.6".to_string(),
            }],
            requirements: vec![ToolchainRequirement {
                id: "req-dx".to_string(),
                name: "dx (dioxus-cli)".to_string(),
                kind: RequirementKind::Binary,
                check_cmd: Some("dx".to_string()),
                version_args: vec!["--version".to_string()],
                rustup_target: None,
                crate_name: None,
                specific_url: Some("https://dioxuslabs.com/learn/0.6/getting_started".to_string()),
                generic_url: "https://crates.io/crates/dioxus-cli".to_string(),
            }],
        },
        ExtensionManifest {
            id: "ext-axum".to_string(),
            name: "Axum & Tokio Backend".to_string(),
            version: "0.8.0".to_string(),
            category: ExtensionCategory::Backend,
            description: "Ergonomic async HTTP/WebSocket backend stack on Tokio.".to_string(),
            enabled: true,
            builtin: true,
            keybindings: vec!["Ctrl+Shift+S".to_string()],
            snippet_hooks: vec!["http-probe".to_string()],
            file_extensions: vec![],
            crate_constraints: vec![CrateConstraint {
                crate_name: "tokio".to_string(),
                major_version: "1".to_string(),
            }],
            requirements: vec![ToolchainRequirement {
                id: "req-tokio-crate".to_string(),
                name: "tokio crate".to_string(),
                kind: RequirementKind::Crate,
                check_cmd: None,
                version_args: vec![],
                rustup_target: None,
                crate_name: Some("tokio".to_string()),
                specific_url: Some("https://crates.io/crates/tokio".to_string()),
                generic_url: "https://crates.io/".to_string(),
            }],
        },
        ExtensionManifest {
            id: "ext-sqlx".to_string(),
            name: "SQLx Database".to_string(),
            version: "0.8.0".to_string(),
            category: ExtensionCategory::Database,
            description: "Async, compile-time checked SQL queries without an ORM.".to_string(),
            enabled: false,
            builtin: true,
            keybindings: vec![],
            snippet_hooks: vec![],
            file_extensions: vec![],
            crate_constraints: vec![CrateConstraint {
                crate_name: "tokio".to_string(),
                major_version: "1".to_string(),
            }],
            requirements: vec![ToolchainRequirement {
                id: "req-sqlx-cli".to_string(),
                name: "sqlx-cli".to_string(),
                kind: RequirementKind::Binary,
                check_cmd: Some("sqlx".to_string()),
                version_args: vec!["--version".to_string()],
                rustup_target: None,
                crate_name: None,
                specific_url: None,
                generic_url: "https://crates.io/crates/sqlx-cli".to_string(),
            }],
        },
        ExtensionManifest {
            id: "ext-bevy".to_string(),
            name: "Bevy Engine".to_string(),
            version: "0.15.0".to_string(),
            category: ExtensionCategory::Gamedev,
            description: "Data-driven ECS game & graphics engine in Rust.".to_string(),
            enabled: false,
            builtin: true,
            keybindings: vec![],
            snippet_hooks: vec!["canvas-preview".to_string()],
            file_extensions: vec![],
            crate_constraints: vec![CrateConstraint {
                crate_name: "bevy".to_string(),
                major_version: "0.15".to_string(),
            }],
            requirements: vec![ToolchainRequirement {
                id: "req-rust-lld".to_string(),
                name: "rustup".to_string(),
                kind: RequirementKind::Binary,
                check_cmd: Some("rustup".to_string()),
                version_args: vec!["--version".to_string()],
                rustup_target: None,
                crate_name: None,
                specific_url: Some(
                    "https://bevyengine.org/learn/quick-start/getting-started/setup/".to_string(),
                ),
                generic_url: "https://rustup.rs/".to_string(),
            }],
        },
        ExtensionManifest {
            id: "ext-ratatui".to_string(),
            name: "Ratatui TUI".to_string(),
            version: "0.29.0".to_string(),
            category: ExtensionCategory::Cli,
            description: "Immediate-mode terminal user interfaces paired with Forge PTY."
                .to_string(),
            enabled: false,
            builtin: true,
            keybindings: vec![],
            snippet_hooks: vec!["tui-pty".to_string()],
            file_extensions: vec![],
            crate_constraints: vec![CrateConstraint {
                crate_name: "ratatui".to_string(),
                major_version: "0.29".to_string(),
            }],
            requirements: vec![ToolchainRequirement {
                id: "req-ratatui-crate".to_string(),
                name: "ratatui crate".to_string(),
                kind: RequirementKind::Crate,
                check_cmd: None,
                version_args: vec![],
                rustup_target: None,
                crate_name: Some("ratatui".to_string()),
                specific_url: Some("https://ratatui.rs/installation/".to_string()),
                generic_url: "https://crates.io/crates/ratatui".to_string(),
            }],
        },
        ExtensionManifest {
            id: "ext-serde".to_string(),
            name: "Serde Serialization".to_string(),
            version: "1.0.0".to_string(),
            category: ExtensionCategory::Core,
            description: "Zero-overhead Serialize/Deserialize derive macros & JSON/TOML tooling."
                .to_string(),
            enabled: true,
            builtin: true,
            keybindings: vec![],
            snippet_hooks: vec![],
            file_extensions: vec![],
            crate_constraints: vec![CrateConstraint {
                crate_name: "serde".to_string(),
                major_version: "1".to_string(),
            }],
            requirements: vec![ToolchainRequirement {
                id: "req-serde-crate".to_string(),
                name: "serde crate".to_string(),
                kind: RequirementKind::Crate,
                check_cmd: None,
                version_args: vec![],
                rustup_target: None,
                crate_name: Some("serde".to_string()),
                specific_url: Some("https://serde.rs/".to_string()),
                generic_url: "https://crates.io/crates/serde".to_string(),
            }],
        },
        ExtensionManifest {
            id: "ext-clap".to_string(),
            name: "Clap v4 CLI".to_string(),
            version: "4.5.0".to_string(),
            category: ExtensionCategory::Cli,
            description: "Derive-based command-line argument parser & subcommand generator."
                .to_string(),
            enabled: false,
            builtin: true,
            keybindings: vec![],
            snippet_hooks: vec![],
            file_extensions: vec![],
            crate_constraints: vec![CrateConstraint {
                crate_name: "clap".to_string(),
                major_version: "4".to_string(),
            }],
            requirements: vec![ToolchainRequirement {
                id: "req-clap-crate".to_string(),
                name: "clap crate".to_string(),
                kind: RequirementKind::Crate,
                check_cmd: None,
                version_args: vec![],
                rustup_target: None,
                crate_name: Some("clap".to_string()),
                specific_url: Some("https://docs.rs/clap/latest/clap/_derive/".to_string()),
                generic_url: "https://crates.io/crates/clap".to_string(),
            }],
        },
        ExtensionManifest {
            id: "ext-tokio".to_string(),
            name: "Tokio Async Runtime".to_string(),
            version: "1.0.0".to_string(),
            category: ExtensionCategory::Core,
            description: "Async tasks, channels, select! macros, and concurrency primitives."
                .to_string(),
            enabled: true,
            builtin: true,
            keybindings: vec![],
            snippet_hooks: vec![],
            file_extensions: vec![],
            crate_constraints: vec![CrateConstraint {
                crate_name: "tokio".to_string(),
                major_version: "1".to_string(),
            }],
            requirements: vec![],
        },
        ExtensionManifest {
            id: "ext-wasm".to_string(),
            name: "WASM & wasm-bindgen".to_string(),
            version: "0.2.0".to_string(),
            category: ExtensionCategory::Frontend,
            description: "Compile Rust libraries to WebAssembly with JS/DOM bindings.".to_string(),
            enabled: false,
            builtin: true,
            keybindings: vec![],
            snippet_hooks: vec!["wasm-preview".to_string()],
            file_extensions: vec![],
            crate_constraints: vec![],
            requirements: vec![ToolchainRequirement {
                id: "req-wasm-pack".to_string(),
                name: "wasm-pack".to_string(),
                kind: RequirementKind::Binary,
                check_cmd: Some("wasm-pack".to_string()),
                version_args: vec!["--version".to_string()],
                rustup_target: None,
                crate_name: None,
                specific_url: Some("https://rustwasm.github.io/wasm-pack/installer/".to_string()),
                generic_url: "https://crates.io/crates/wasm-pack".to_string(),
            }],
        },
        ExtensionManifest {
            id: "ext-studio-courier".to_string(),
            name: "The Courier (REST Client)".to_string(),
            version: "1.0.0".to_string(),
            category: ExtensionCategory::Studio,
            description: "Built-in HTTP/REST API tester with headers, JSON body, and timing."
                .to_string(),
            enabled: true,
            builtin: true,
            keybindings: vec![],
            snippet_hooks: vec![],
            file_extensions: vec![],
            crate_constraints: vec![],
            requirements: vec![],
        },
        ExtensionManifest {
            id: "ext-studio-alchemist".to_string(),
            name: "The Alchemist (JSON/TOML/Regex)".to_string(),
            version: "1.0.0".to_string(),
            category: ExtensionCategory::Studio,
            description: "Interactive JSON/TOML formatter, validator, and live Regex tester."
                .to_string(),
            enabled: true,
            builtin: true,
            keybindings: vec![],
            snippet_hooks: vec![],
            file_extensions: vec![],
            crate_constraints: vec![],
            requirements: vec![],
        },
        ExtensionManifest {
            id: "ext-studio-tablet".to_string(),
            name: "The Tablet (Markdown Scratchpad)".to_string(),
            version: "1.0.0".to_string(),
            category: ExtensionCategory::Studio,
            description: "Persistent developer scratchpad and architecture notes inside the IDE."
                .to_string(),
            enabled: true,
            builtin: true,
            keybindings: vec![],
            snippet_hooks: vec![],
            file_extensions: vec![],
            crate_constraints: vec![],
            requirements: vec![],
        },
        ExtensionManifest {
            id: "ext-crucible-ir".to_string(),
            name: "The Crucible (ASM / MIR / LLVM-IR & Explain)".to_string(),
            version: "1.0.0".to_string(),
            category: ExtensionCategory::Core,
            description: "Inspect generated Assembly, MIR, LLVM-IR, rustc --explain E0xxx, and borrow-checker spans."
                .to_string(),
            enabled: true,
            builtin: true,
            keybindings: vec!["Ctrl+Alt+I".to_string()],
            snippet_hooks: vec!["ir-inspector".to_string()],
            file_extensions: vec![],
            crate_constraints: vec![],
            requirements: vec![
                ToolchainRequirement {
                    id: "req-rustc".to_string(),
                    name: "rustc".to_string(),
                    kind: RequirementKind::Binary,
                    check_cmd: Some("rustc".to_string()),
                    version_args: vec!["--version".to_string()],
                    rustup_target: None,
                    crate_name: None,
                    specific_url: Some("https://rustup.rs/".to_string()),
                    generic_url: "https://www.rust-lang.org/tools/install".to_string(),
                },
                ToolchainRequirement {
                    id: "req-cargo-asm".to_string(),
                    name: "cargo-show-asm (cargo-asm)".to_string(),
                    kind: RequirementKind::Binary,
                    check_cmd: Some("cargo-asm".to_string()),
                    version_args: vec!["--version".to_string()],
                    rustup_target: None,
                    crate_name: None,
                    specific_url: Some("https://crates.io/crates/cargo-show-asm".to_string()),
                    generic_url: "https://crates.io/".to_string(),
                },
            ],
        },
        ExtensionManifest {
            id: "ext-crucible-profiler".to_string(),
            name: "Deep Rust Quality (Coverage, Bloat, Machete, SemVer, Insta, Fuzz, Flamegraph)".to_string(),
            version: "1.0.0".to_string(),
            category: ExtensionCategory::Core,
            description: "Code coverage gutters, binary bloat, unused deps, SemVer API checks, snapshot/fuzzing, and flamegraphs."
                .to_string(),
            enabled: true,
            builtin: true,
            keybindings: vec!["Ctrl+.".to_string()],
            snippet_hooks: vec![],
            file_extensions: vec![],
            crate_constraints: vec![],
            requirements: vec![
                ToolchainRequirement {
                    id: "req-cargo-llvm-cov".to_string(),
                    name: "cargo-llvm-cov".to_string(),
                    kind: RequirementKind::Binary,
                    check_cmd: Some("cargo-llvm-cov".to_string()),
                    version_args: vec!["--version".to_string()],
                    rustup_target: None,
                    crate_name: None,
                    specific_url: Some("https://crates.io/crates/cargo-llvm-cov".to_string()),
                    generic_url: "https://crates.io/".to_string(),
                },
                ToolchainRequirement {
                    id: "req-cargo-bloat".to_string(),
                    name: "cargo-bloat".to_string(),
                    kind: RequirementKind::Binary,
                    check_cmd: Some("cargo-bloat".to_string()),
                    version_args: vec!["--version".to_string()],
                    rustup_target: None,
                    crate_name: None,
                    specific_url: Some("https://crates.io/crates/cargo-bloat".to_string()),
                    generic_url: "https://crates.io/".to_string(),
                },
                ToolchainRequirement {
                    id: "req-cargo-machete".to_string(),
                    name: "cargo-machete".to_string(),
                    kind: RequirementKind::Binary,
                    check_cmd: Some("cargo-machete".to_string()),
                    version_args: vec!["--version".to_string()],
                    rustup_target: None,
                    crate_name: None,
                    specific_url: Some("https://crates.io/crates/cargo-machete".to_string()),
                    generic_url: "https://crates.io/".to_string(),
                },
                ToolchainRequirement {
                    id: "req-cargo-semver-checks".to_string(),
                    name: "cargo-semver-checks".to_string(),
                    kind: RequirementKind::Binary,
                    check_cmd: Some("cargo-semver-checks".to_string()),
                    version_args: vec!["--version".to_string()],
                    rustup_target: None,
                    crate_name: None,
                    specific_url: Some("https://crates.io/crates/cargo-semver-checks".to_string()),
                    generic_url: "https://crates.io/".to_string(),
                },
                ToolchainRequirement {
                    id: "req-cargo-insta".to_string(),
                    name: "cargo-insta".to_string(),
                    kind: RequirementKind::Binary,
                    check_cmd: Some("cargo-insta".to_string()),
                    version_args: vec!["--version".to_string()],
                    rustup_target: None,
                    crate_name: None,
                    specific_url: Some("https://crates.io/crates/cargo-insta".to_string()),
                    generic_url: "https://crates.io/".to_string(),
                },
                ToolchainRequirement {
                    id: "req-cargo-fuzz".to_string(),
                    name: "cargo-fuzz".to_string(),
                    kind: RequirementKind::Binary,
                    check_cmd: Some("cargo-fuzz".to_string()),
                    version_args: vec!["--version".to_string()],
                    rustup_target: None,
                    crate_name: None,
                    specific_url: Some("https://crates.io/crates/cargo-fuzz".to_string()),
                    generic_url: "https://crates.io/".to_string(),
                },
                ToolchainRequirement {
                    id: "req-cargo-flamegraph".to_string(),
                    name: "cargo-flamegraph".to_string(),
                    kind: RequirementKind::Binary,
                    check_cmd: Some("cargo-flamegraph".to_string()),
                    version_args: vec!["--version".to_string()],
                    rustup_target: None,
                    crate_name: None,
                    specific_url: Some("https://crates.io/crates/flamegraph".to_string()),
                    generic_url: "https://crates.io/".to_string(),
                },
            ],
        },
        ExtensionManifest {
            id: "ext-embedded-probe".to_string(),
            name: "Embedded & Microcontroller Studio (probe-rs)".to_string(),
            version: "1.0.0".to_string(),
            category: ExtensionCategory::Embedded,
            description: "Probe discovery, firmware flashing, and Cortex-M/RISC-V target checks via probe-rs."
                .to_string(),
            enabled: false,
            builtin: true,
            keybindings: vec![],
            snippet_hooks: vec![],
            file_extensions: vec![],
            crate_constraints: vec![],
            requirements: vec![
                ToolchainRequirement {
                    id: "req-probe-rs".to_string(),
                    name: "probe-rs".to_string(),
                    kind: RequirementKind::Binary,
                    check_cmd: Some("probe-rs".to_string()),
                    version_args: vec!["--version".to_string()],
                    rustup_target: None,
                    crate_name: None,
                    specific_url: Some("https://probe.rs/docs/getting-started/installation/".to_string()),
                    generic_url: "https://crates.io/crates/probe-rs-tools".to_string(),
                },
                ToolchainRequirement {
                    id: "req-thumbv7em".to_string(),
                    name: "thumbv7em-none-eabihf".to_string(),
                    kind: RequirementKind::RustupTarget,
                    check_cmd: None,
                    version_args: vec![],
                    rustup_target: Some("thumbv7em-none-eabihf".to_string()),
                    crate_name: None,
                    specific_url: Some("https://docs.rust-embedded.org/book/".to_string()),
                    generic_url: "https://rust-lang.github.io/rustup/".to_string(),
                },
            ],
        },
        ExtensionManifest {
            id: "ext-studio-rustdoc".to_string(),
            name: "Live Rustdoc & Markdown Previewer".to_string(),
            version: "1.0.0".to_string(),
            category: ExtensionCategory::Studio,
            description: "Real-time rendering of /// doc-comments, //! crate docs, and Markdown files."
                .to_string(),
            enabled: true,
            builtin: true,
            keybindings: vec!["Ctrl+Alt+D".to_string()],
            snippet_hooks: vec![],
            file_extensions: vec![],
            crate_constraints: vec![],
            requirements: vec![],
        },
        ExtensionManifest {
            id: "ext-studio-bitfield".to_string(),
            name: "Systems Bitfield & #[repr(C)] Layout Inspector".to_string(),
            version: "1.0.0".to_string(),
            category: ExtensionCategory::Studio,
            description: "Interactive hex/binary/float decoder and #[repr(C)] struct offset/padding calculator."
                .to_string(),
            enabled: true,
            builtin: true,
            keybindings: vec!["Ctrl+Alt+B".to_string()],
            snippet_hooks: vec![],
            file_extensions: vec![],
            crate_constraints: vec![],
            requirements: vec![],
        },
        ExtensionManifest {
            id: "ext-studio-scribe".to_string(),
            name: "The Scribe (Clipboard History)".to_string(),
            version: "1.0.0".to_string(),
            category: ExtensionCategory::Studio,
            description: "Multi-entry OS-synced clipboard history with pinning, search, and one-click editor insertion."
                .to_string(),
            enabled: true,
            builtin: true,
            keybindings: vec!["Ctrl+Shift+V".to_string()],
            snippet_hooks: vec![],
            file_extensions: vec![],
            crate_constraints: vec![],
            requirements: vec![],
        },
        ExtensionManifest {
            id: "ext-studio-remote".to_string(),
            name: "WSL2 & Remote SSH Sanctum".to_string(),
            version: "1.0.0".to_string(),
            category: ExtensionCategory::Studio,
            description: "Detect WSL2 distros and run Cargo builds/tests inside WSL2 or over SSH."
                .to_string(),
            enabled: true,
            builtin: true,
            keybindings: vec![],
            snippet_hooks: vec![],
            file_extensions: vec![],
            crate_constraints: vec![],
            requirements: vec![
                ToolchainRequirement {
                    id: "req-wsl".to_string(),
                    name: "wsl".to_string(),
                    kind: RequirementKind::Binary,
                    check_cmd: Some("wsl".to_string()),
                    version_args: vec!["--version".to_string()],
                    rustup_target: None,
                    crate_name: None,
                    specific_url: Some("https://learn.microsoft.com/en-us/windows/wsl/install".to_string()),
                    generic_url: "https://learn.microsoft.com/en-us/windows/wsl/".to_string(),
                },
                ToolchainRequirement {
                    id: "req-ssh".to_string(),
                    name: "ssh".to_string(),
                    kind: RequirementKind::Binary,
                    check_cmd: Some("ssh".to_string()),
                    version_args: vec!["-V".to_string()],
                    rustup_target: None,
                    crate_name: None,
                    specific_url: None,
                    generic_url: "https://www.openssh.com/".to_string(),
                },
            ],
        },
        ExtensionManifest {
            id: "ext-studio-themes".to_string(),
            name: "Theme & Keymap Studio".to_string(),
            version: "1.0.0".to_string(),
            category: ExtensionCategory::Studio,
            description: "Live CSS palette themes, editor font sizing, and custom keyboard shortcut remapping."
                .to_string(),
            enabled: true,
            builtin: true,
            keybindings: vec![],
            snippet_hooks: vec![],
            file_extensions: vec![],
            crate_constraints: vec![],
            requirements: vec![],
        },
        ExtensionManifest {
            id: "ext-studio-visual-stage".to_string(),
            name: "Visual Stage (AST Outline, Call/Ownership SVG, Memory Map, Module Graph)".to_string(),
            version: "1.0.0".to_string(),
            category: ExtensionCategory::Studio,
            description: "Split right-pane live AST outline, call & ownership SVG, repr(C) memory map, and module dependency visualizer."
                .to_string(),
            enabled: true,
            builtin: true,
            keybindings: vec![],
            snippet_hooks: vec![],
            file_extensions: vec![],
            crate_constraints: vec![],
            requirements: vec![ToolchainRequirement {
                id: "req-rustfmt".to_string(),
                name: "rustfmt".to_string(),
                kind: RequirementKind::Binary,
                check_cmd: Some("rustfmt".to_string()),
                version_args: vec!["--version".to_string()],
                rustup_target: None,
                crate_name: None,
                specific_url: Some("https://rustup.rs/".to_string()),
                generic_url: "https://github.com/rust-lang/rustfmt".to_string(),
            }],
        },
        ExtensionManifest {
            id: "ext-studio-serde-gen".to_string(),
            name: "Serde, Criterion, Backtrace, Tracing & Regex Pro".to_string(),
            version: "1.0.0".to_string(),
            category: ExtensionCategory::Core,
            description: "JSON/TOML/SQL->Serde struct generator, Criterion benchmark charts, panic backtrace decoder, tracing NDJSON & regex sandbox."
                .to_string(),
            enabled: true,
            builtin: true,
            keybindings: vec![],
            snippet_hooks: vec![],
            file_extensions: vec![],
            crate_constraints: vec![],
            requirements: vec![],
        },
        ExtensionManifest {
            id: "ext-studio-net-pro".to_string(),
            name: "WebSocket, GraphQL & gRPC Studio".to_string(),
            version: "1.0.0".to_string(),
            category: ExtensionCategory::Studio,
            description: "Live WebSocket frame client, GraphQL query runner, and grpcurl gRPC inspector."
                .to_string(),
            enabled: true,
            builtin: true,
            keybindings: vec![],
            snippet_hooks: vec![],
            file_extensions: vec![],
            crate_constraints: vec![],
            requirements: vec![ToolchainRequirement {
                id: "req-grpcurl".to_string(),
                name: "grpcurl".to_string(),
                kind: RequirementKind::Binary,
                check_cmd: Some("grpcurl".to_string()),
                version_args: vec!["--version".to_string()],
                rustup_target: None,
                crate_name: None,
                specific_url: Some("https://github.com/fullstorydev/grpcurl/releases".to_string()),
                generic_url: "https://github.com/fullstorydev/grpcurl".to_string(),
            }],
        },
        ExtensionManifest {
            id: "ext-studio-shader-wasm".to_string(),
            name: "GLSL Shader & Binary ELF/PE Inspector".to_string(),
            version: "1.0.0".to_string(),
            category: ExtensionCategory::Studio,
            description: "Real-time WebGL2 fragment shader canvas, ELF/PE/Mach-O section & string inspector, local cargo doc, and project scaffolder."
                .to_string(),
            enabled: true,
            builtin: true,
            keybindings: vec![],
            snippet_hooks: vec![],
            file_extensions: vec![],
            crate_constraints: vec![],
            requirements: vec![ToolchainRequirement {
                id: "req-docker".to_string(),
                name: "docker".to_string(),
                kind: RequirementKind::Binary,
                check_cmd: Some("docker".to_string()),
                version_args: vec!["--version".to_string()],
                rustup_target: None,
                crate_name: None,
                specific_url: Some("https://www.docker.com/products/docker-desktop/".to_string()),
                generic_url: "https://www.docker.com/".to_string(),
            }],
        },
        lang_pack("lang-ts", "TypeScript & JavaScript", "ts,tsx,js,jsx,mjs", "tsc", "--version", "https://www.typescriptlang.org/"),
        lang_pack("lang-python", "Python", "py,pyi", "python", "--version", "https://www.python.org/downloads/"),
        lang_pack("lang-cpp", "C & C++ (GCC / Clang)", "c,h,cpp,hpp,cc,cxx", "g++", "--version", "https://clang.llvm.org/"),
        lang_pack("lang-go", "Go", "go", "go", "version", "https://go.dev/dl/"),
        lang_pack("lang-zig", "Zig", "zig", "zig", "version", "https://ziglang.org/download/"),
        lang_pack("lang-nim", "Nim", "nim,nims", "nim", "--version", "https://nim-lang.org/install.html"),
        lang_pack("lang-gleam", "Gleam", "gleam", "gleam", "--version", "https://gleam.run/getting-started/installing/"),
        lang_pack("lang-elixir", "Elixir", "ex,exs", "elixir", "--version", "https://elixir-lang.org/install.html"),
        lang_pack("lang-haskell", "Haskell (GHC)", "hs,lhs", "ghc", "--version", "https://www.haskell.org/ghcup/"),
        lang_pack("lang-ocaml", "OCaml", "ml,mli", "ocaml", "-version", "https://ocaml.org/install"),
        lang_pack("lang-erlang", "Erlang", "erl,hrl", "erl", "-version", "https://www.erlang.org/downloads"),
        lang_pack("lang-clojure", "Clojure", "clj,cljs,cljc", "clojure", "--version", "https://clojure.org/guides/install_clojure"),
        lang_pack("lang-lua", "Lua", "lua", "lua", "-v", "https://www.lua.org/download.html"),
        lang_pack("lang-fortran", "Fortran (GFortran)", "f90,f95,f03,f", "gfortran", "--version", "https://gcc.gnu.org/fortran/"),
        lang_pack("lang-perl", "Perl", "pl,pm", "perl", "-v", "https://www.perl.org/get.html"),
        lang_pack("lang-sql", "SQL & SQLite", "sql", "sqlite3", "--version", "https://www.sqlite.org/download.html"),
        lang_pack_no_bin("lang-web", "HTML, CSS, YAML, TOML & Markdown", "html,htm,css,scss,yaml,yml,toml,md,json"),
        lang_pack_no_bin("lang-systems", "Assembly (GAS/x86), WAT, Dockerfile & Protobuf", "s,asm,wat,dockerfile,proto"),
    ]
}

fn lang_pack(
    id: &str,
    name: &str,
    exts: &str,
    bin: &str,
    ver_arg: &str,
    url: &str,
) -> ExtensionManifest {
    ExtensionManifest {
        id: id.to_string(),
        name: format!("{name} Language Support"),
        version: "1.0.0".to_string(),
        category: ExtensionCategory::Language,
        description: format!(
            "Syntax highlighting, snippets, and compiler detection for {name} (included in Trial & Paid)."
        ),
        enabled: true,
        builtin: true,
        keybindings: vec![],
        snippet_hooks: vec![],
        file_extensions: exts.split(',').map(|s| s.trim().to_string()).collect(),
        crate_constraints: vec![],
        requirements: vec![ToolchainRequirement {
            id: format!("req-{id}"),
            name: bin.to_string(),
            kind: RequirementKind::Binary,
            check_cmd: Some(bin.to_string()),
            version_args: vec![ver_arg.to_string()],
            rustup_target: None,
            crate_name: None,
            specific_url: Some(url.to_string()),
            generic_url: url.to_string(),
        }],
    }
}

fn lang_pack_no_bin(id: &str, name: &str, exts: &str) -> ExtensionManifest {
    ExtensionManifest {
        id: id.to_string(),
        name: format!("{name} Language Support"),
        version: "1.0.0".to_string(),
        category: ExtensionCategory::Language,
        description: format!(
            "Syntax highlighting and snippets for {name} (included in Trial & Paid)."
        ),
        enabled: true,
        builtin: true,
        keybindings: vec![],
        snippet_hooks: vec![],
        file_extensions: exts.split(',').map(|s| s.trim().to_string()).collect(),
        crate_constraints: vec![],
        requirements: vec![],
    }
}

/// Loads custom extension manifests from `<workspace>/.angeronia/extensions/*.json`
/// and merges them with built-in extensions.
pub fn load_all_extensions(
    workspace_root: Option<&Path>,
    enabled_overrides: &HashMap<String, bool>,
) -> Vec<ExtensionManifest> {
    let mut list = builtin_extensions();

    if let Some(root) = workspace_root {
        let ext_dir = root.join(".angeronia").join("extensions");
        if ext_dir.is_dir()
            && let Ok(entries) = fs::read_dir(&ext_dir)
        {
            for entry in entries.flatten() {
                let p = entry.path();
                if p.extension().and_then(|e| e.to_str()) == Some("json")
                    && let Ok(raw) = fs::read_to_string(&p)
                {
                    match serde_json::from_str::<ExtensionManifest>(&raw) {
                        Ok(mut ext) => {
                            ext.builtin = false;
                            if !list.iter().any(|existing| existing.id == ext.id) {
                                list.push(ext);
                            }
                        }
                        Err(e) => {
                            log_event(
                                "WARN",
                                "pantheon",
                                &format!("Invalid extension manifest {}: {e}", p.display()),
                            );
                        }
                    }
                }
            }
        }
    }

    for ext in &mut list {
        if let Some(&enabled) = enabled_overrides.get(&ext.id) {
            ext.enabled = enabled;
        }
    }

    list
}

/// Evaluates all enabled extensions for requirements and conflicts.
pub fn evaluate_pantheon(
    extensions: &[ExtensionManifest],
    workspace_root: Option<&Path>,
    resolutions: &[ConflictResolution],
) -> PantheonStateReport {
    let installed_targets = query_rustup_targets();
    let installed_crates: HashSet<String> = workspace_root
        .and_then(|r| list_installed_crates(r).ok())
        .unwrap_or_default()
        .into_iter()
        .map(|c| c.name)
        .collect();

    let mut requirements = Vec::new();
    for ext in extensions.iter().filter(|e| e.enabled) {
        for req in &ext.requirements {
            let scanned = scan_requirement(ext, req, &installed_targets, &installed_crates);
            requirements.push(scanned);
        }
    }

    let conflicts = detect_conflicts(extensions, resolutions);

    PantheonStateReport {
        extensions: extensions.to_vec(),
        requirements,
        conflicts,
    }
}

fn scan_requirement(
    ext: &ExtensionManifest,
    req: &ToolchainRequirement,
    installed_targets: &HashSet<String>,
    installed_crates: &HashSet<String>,
) -> ScannedRequirement {
    let (download_url, is_specific_url) = match &req.specific_url {
        Some(url) if !url.trim().is_empty() => (url.clone(), true),
        _ => (req.generic_url.clone(), false),
    };

    match req.kind {
        RequirementKind::Binary => {
            let cmd_name = req.check_cmd.as_deref().unwrap_or(&req.name);
            let resolved_path = resolve_binary_path(cmd_name);
            let version_output = if resolved_path.is_some() {
                Command::new(cmd_name)
                    .args(&req.version_args)
                    .output()
                    .ok()
                    .filter(|o| o.status.success())
                    .map(|o| {
                        String::from_utf8_lossy(&o.stdout)
                            .lines()
                            .next()
                            .unwrap_or("")
                            .trim()
                            .to_string()
                    })
            } else {
                None
            };

            ScannedRequirement {
                extension_id: ext.id.clone(),
                requirement_id: req.id.clone(),
                name: req.name.clone(),
                kind: req.kind.clone(),
                installed: resolved_path.is_some(),
                resolved_path,
                version_output,
                download_url,
                is_specific_url,
            }
        }
        RequirementKind::RustupTarget => {
            let target = req.rustup_target.as_deref().unwrap_or(&req.name);
            let installed = installed_targets.contains(target);
            ScannedRequirement {
                extension_id: ext.id.clone(),
                requirement_id: req.id.clone(),
                name: req.name.clone(),
                kind: req.kind.clone(),
                installed,
                resolved_path: if installed {
                    Some(format!("rustup target:{target}"))
                } else {
                    None
                },
                version_output: None,
                download_url,
                is_specific_url,
            }
        }
        RequirementKind::Crate => {
            let crate_name = req.crate_name.as_deref().unwrap_or(&req.name);
            let installed = installed_crates.contains(crate_name);
            ScannedRequirement {
                extension_id: ext.id.clone(),
                requirement_id: req.id.clone(),
                name: req.name.clone(),
                kind: req.kind.clone(),
                installed,
                resolved_path: if installed {
                    Some(format!("Cargo.toml:{crate_name}"))
                } else {
                    None
                },
                version_output: None,
                download_url,
                is_specific_url,
            }
        }
    }
}

fn resolve_binary_path(cmd: &str) -> Option<String> {
    let finder = if cfg!(windows) { "where" } else { "which" };
    let out = Command::new(finder).arg(cmd).output().ok()?;
    if !out.status.success() {
        return None;
    }
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .next()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

fn query_rustup_targets() -> HashSet<String> {
    let Ok(out) = Command::new("rustup")
        .args(["target", "list", "--installed"])
        .output()
    else {
        return HashSet::new();
    };
    if !out.status.success() {
        return HashSet::new();
    }
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .map(|l| l.trim().to_string())
        .filter(|l| !l.is_empty())
        .collect()
}

/// Detects overlapping keybindings, snippet hooks, and incompatible crate constraints
/// across enabled extensions, applying any user-selected resolutions.
pub fn detect_conflicts(
    extensions: &[ExtensionManifest],
    resolutions: &[ConflictResolution],
) -> Vec<ExtensionConflict> {
    let enabled: Vec<&ExtensionManifest> = extensions.iter().filter(|e| e.enabled).collect();
    let res_map: HashMap<&str, &str> = resolutions
        .iter()
        .map(|r| (r.conflict_id.as_str(), r.winner_extension_id.as_str()))
        .collect();

    let mut conflicts = Vec::new();

    for i in 0..enabled.len() {
        for j in (i + 1)..enabled.len() {
            let a = enabled[i];
            let b = enabled[j];

            for kb in &a.keybindings {
                if b.keybindings.contains(kb) {
                    let id = format!("kb:{}:{}:{}", kb, a.id, b.id);
                    let winner = res_map.get(id.as_str()).map(|s| (*s).to_string());
                    conflicts.push(ExtensionConflict {
                        id,
                        kind: ConflictKind::Keybinding,
                        resource: kb.clone(),
                        extension_a: a.id.clone(),
                        extension_b: b.id.clone(),
                        resolved_winner: winner,
                    });
                }
            }

            for hook in &a.snippet_hooks {
                if b.snippet_hooks.contains(hook) {
                    let id = format!("hook:{}:{}:{}", hook, a.id, b.id);
                    let winner = res_map.get(id.as_str()).map(|s| (*s).to_string());
                    conflicts.push(ExtensionConflict {
                        id,
                        kind: ConflictKind::SnippetHook,
                        resource: hook.clone(),
                        extension_a: a.id.clone(),
                        extension_b: b.id.clone(),
                        resolved_winner: winner,
                    });
                }
            }

            for ext in &a.file_extensions {
                if b.file_extensions.contains(ext) {
                    let id = format!("ext:{}:{}:{}", ext, a.id, b.id);
                    let winner = res_map.get(id.as_str()).map(|s| (*s).to_string());
                    conflicts.push(ExtensionConflict {
                        id,
                        kind: ConflictKind::FileExtension,
                        resource: format!(".{ext}"),
                        extension_a: a.id.clone(),
                        extension_b: b.id.clone(),
                        resolved_winner: winner,
                    });
                }
            }

            for ca in &a.crate_constraints {
                for cb in &b.crate_constraints {
                    if ca.crate_name == cb.crate_name && ca.major_version != cb.major_version {
                        let id = format!("crate:{}:{}:{}", ca.crate_name, a.id, b.id);
                        let winner = res_map.get(id.as_str()).map(|s| (*s).to_string());
                        conflicts.push(ExtensionConflict {
                            id,
                            kind: ConflictKind::CrateConstraint,
                            resource: format!(
                                "{} ({} vs {})",
                                ca.crate_name, ca.major_version, cb.major_version
                            ),
                            extension_a: a.id.clone(),
                            extension_b: b.id.clone(),
                            resolved_winner: winner,
                        });
                    }
                }
            }
        }
    }

    conflicts
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_and_resolves_overlapping_keybindings_and_hooks() {
        let mut exts = builtin_extensions();
        for ext in &mut exts {
            if ext.id == "ext-leptos" || ext.id == "ext-dioxus" {
                ext.enabled = true;
            }
        }
        let conflicts = detect_conflicts(&exts, &[]);
        assert!(
            conflicts
                .iter()
                .any(|c| c.kind == ConflictKind::Keybinding && c.resource == "Ctrl+Shift+W")
        );
        assert!(
            conflicts
                .iter()
                .any(|c| c.kind == ConflictKind::SnippetHook && c.resource == "wasm-preview")
        );

        let kb_id = conflicts[0].id.clone();
        let resolved = detect_conflicts(
            &exts,
            &[ConflictResolution {
                conflict_id: kb_id.clone(),
                winner_extension_id: "ext-leptos".to_string(),
            }],
        );
        let target = resolved.into_iter().find(|c| c.id == kb_id).unwrap();
        assert_eq!(target.resolved_winner.as_deref(), Some("ext-leptos"));
    }

    #[test]
    fn scans_cargo_binary_with_resolved_path() {
        let exts = builtin_extensions();
        let report = evaluate_pantheon(&exts, None, &[]);
        let cargo_req = report
            .requirements
            .iter()
            .find(|r| r.requirement_id == "req-cargo")
            .expect("req-cargo should be scanned for enabled Tauri extension");
        assert!(cargo_req.installed);
        assert!(cargo_req.resolved_path.is_some());
    }
}
