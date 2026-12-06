# Changelog

All notable changes to **Angeronia** will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.1.0] - 2026-12-06
### Added
- **Sanctum & Scriptorium:** Tauri v2 Monolith + `angeronia-core` workspace architecture, SolidJS + CodeMirror 6 Rust editor, Codex file explorer, and `rust-analyzer` LSP integration (diagnostics, inline `@codemirror/lint` markers, hover docs, autocompletion, and `F12` go-to-definition).
- **The Forge:** Unified `cargo check`, `clippy`, `test`, `build`, and `run` pipeline with `--message-format=json` diagnostics, `Debug`/`Release` & target selector (`native`, `wasm32-unknown-unknown`), and WebGL `xterm.js` + `portable-pty` terminal with **TUI Capture Mode** (`xterm-256color`, `truecolor`).
- **The Oracle:** `tree-sitter-rust` contained snippet detection, timeout-protected execution, inline CodeMirror 6 `Decoration.widget` preview cards, sandboxed SVG/HTML visual previews, and `wasm32-unknown-unknown` (`// @oracle:wasm`) compilation.
- **The Forum:** Graphical Cargo crates browser with pre-configured official `crates.io` + `docs.rs` channels, custom registry support, feature-flag toggles, and comment-preserving `toml_edit` installation/removal.
- **The Pantheon:** Extension Manager (Tauri v2, Leptos, Dioxus, Axum, SQLx, Bevy, plus `.angeronia/extensions/*.json`), Conflict Resolution Engine, and Compiler/Toolchain Registration Scanner with specific/generic download links.
- **The Tribunal (DAP):** Debug Adapter Protocol client (`lldb-dap` / `codelldb`) with breakpoints, stepping, call stack, and variables inspection.
- **Imperial UI & Tooling:** Custom Angeronia Imperial crest icon suite (`src-tauri/icons/`), Cinematic/Still backdrop toggle, bounded ring-buffer & panic logger, and `scripts/run.*` + `scripts/package.*` scripts for PowerShell and Cygwin/Bash.
