pub mod ai_antigravity;
pub mod ai_byok;
pub mod ai_history;
pub mod dap;
pub mod deep_rust;
pub mod domains;
pub mod forge;
pub mod forum;
pub mod fs;
pub mod git_studio;
pub mod licensing;
pub mod logging;
pub mod lsp;
pub mod oracle;
pub mod pantheon;
pub mod polyglot;
pub mod pty;
pub mod rust_tools;
pub mod search;
pub mod studio;
pub mod updater;

use serde::Serialize;

/// High-level status of the Angeronia Sanctum engine.
#[derive(Debug, Clone, Serialize)]
pub struct SanctumStatus {
    pub app_name: &'static str,
    pub motto: &'static str,
    pub rust_edition: &'static str,
    pub modules: Vec<&'static str>,
}

/// Returns the current Sanctum engine status for the frontend shell.
pub fn get_sanctum_status() -> SanctumStatus {
    SanctumStatus {
        app_name: "Angeronia",
        motto: "Silentium et Ferrum — Secrets of Rust Revealed",
        rust_edition: "2024",
        modules: vec![
            "Scriptorium (Editor)",
            "The Oracle (Live Snippets)",
            "The Forum (Crates Browser)",
            "The Forge (Build & PTY)",
            "Rust Analyzer (LSP)",
        ],
    }
}
