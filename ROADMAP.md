# 🗺️ ANGERONIA ROADMAP

> *“Silentium et Ferrum”* — Planned milestones and capabilities for **Angeronia**, the Imperial Rust IDE.

---

## 🏛️ Phase 1 — The Sanctum & Scriptorium (Foundation)
- [x] **Tauri v2 Monolith + `angeronia-core`** workspace architecture
- [x] **SolidJS + CodeMirror 6** shell with Imperial Roman theme (Tyrian purple, burnished gold, obsidian marble)
- [x] **Codex File Explorer** — workspace tree, multi-tab management, and file I/O
- [x] **Deep Rust LSP (`rust-analyzer`)** — live diagnostics, hover docs, autocompletion, and go-to-definition (`F12`)
- [x] **Structural Parsing (`tree-sitter-rust`)** — accurate AST extraction of `fn`, `#[test]`, and `fn main()` blocks

---

## ⚒️ Phase 2 — The Forge (Unified Build, Run & Terminal)
- [x] **Unified Run / Build Pipeline** — one-click `cargo check`, `build`, `run`, `test`, and `clippy` with structured `--message-format=json` diagnostics
- [x] **Embedded Interactive Terminal** — `xterm.js` (WebGL) backed by `portable-pty` with `xterm-256color` / `truecolor` and TUI key-passthrough for interactive CLI/TUI apps (`ir`, `vim`, `ratatui`, etc.)
- [x] **Target & Profile Selector** — switch seamlessly between `debug`, `release`, targets (native, `wasm32-unknown-unknown`), and workspace binaries

---

## 🔮 Phase 3 — The Oracle (Live Contained Snippet Preview)
- [x] **Side-Pane Snippet Runner** — run isolated `fn main()`, `#[test]`, and helper `fn` blocks extracted via `tree-sitter-rust` (with optional auto-run on save)
- [x] **Inline CodeMirror 6 Preview Widgets** — render live output cards directly inline via `Decoration.widget`
- [x] **Pre-Warmed Scratch Workspace** — shared temp sandbox for fast `rustc` / `cargo test` execution
- [x] **Proper Error & Panic Handling** — structured compiler error spans, execution timeouts, and bounded stdout/stderr truncation
- [x] **Interactive Visual Previews** — sandboxed `<iframe>` SVG/HTML visual output and `wasm32-unknown-unknown` (`// @oracle:wasm`) compilation support

---

## 📦 Phase 4 — The Forum (Graphical Crates Browser & Installer)
- [x] **Official Channels Pre-Configured** — built-in support for `crates.io` and `docs.rs`
- [x] **Configurable Crate Sources** — add/toggle custom HTTPS/localhost registries
- [x] **Visual Crate Inspector** — version picker, `docs.rs` / `crates.io` links, download stats, and feature-flag toggles
- [x] **Safe `Cargo.toml` Installer** — feature-flag toggles and dependency installation/removal via `toml_edit` without breaking comments or formatting

---

## 🧩 Phase 5 — The Pantheon (Extension Manager, Conflict Resolution & Toolchain Engine)
- [x] **Extension Manager & Loaded Extensions** — modular plugin/extension architecture supporting popular Rust ecosystems (Tauri, Leptos, Dioxus, Bevy, Axum, SQLx) plus custom `.angeronia/extensions/*.json` manifests
- [x] **Conflict Resolution Engine** — detect and resolve overlapping keybindings, snippet hooks, and crate version constraints
- [x] **Compiler & Toolchain Registration Engine**:
  - Extensions declaratively register required compilers, system packages, CLI tools, `rustup` targets, and crates
  - Automatic environment scanning on startup/load
  - **UI Missing-Dependency Notifier** with direct download links (specific URLs when matched, or generic official fallback links when unspecified)
  - Automatic path/location resolution when tools are already installed

---

## 🛡️ Phase 6 — Polish, Debugging & Releases
- [x] **Cinematic Animated Background** — atmospheric Roman-mythology animated backdrop (ready for Google Flow video asset) with an optional **Still Background** alternative for low-power/focus mode
- [x] **DAP Debugging (`lldb-dap` / `CodeLLDB`)** — breakpoints, call stacks, and variable inspection
- [x] **Release Packaging Scripts** — automated MSI/NSIS, DMG, AppImage/DEB installers via `scripts/package.ps1` and `scripts/package.sh`, using the custom Angeronia Imperial crest icon (`src-tauri/icons/`) for installer branding, shortcuts, and file associations
- [x] **Versioned Releases** — tracked in [CHANGELOG.md](./CHANGELOG.md) following Keep a Changelog
