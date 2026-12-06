# 🗺️ ANGERONIA ROADMAP

> *“Silentium et Ferrum”* — Planned milestones and capabilities for **Angeronia**, the Imperial Rust IDE.

---

## 🏛️ Phase 1 — The Sanctum & Scriptorium (Foundation)
- [x] **Tauri v2 Monolith + `angeronia-core`** workspace architecture
- [x] **SolidJS + CodeMirror 6** shell with Imperial Roman theme (Tyrian purple, burnished gold, obsidian marble)
- [ ] **Codex File Explorer** — workspace tree, multi-tab management, file watching (`notify`), and quick open
- [ ] **Deep Rust LSP (`rust-analyzer`)** — inline diagnostics, inlay hints, go-to-definition, hover docs, and code actions
- [ ] **Structural Parsing (`tree-sitter-rust`)** — accurate AST extraction of `fn`, `#[test]`, and doc-test blocks

---

## ⚒️ Phase 2 — The Forge (Unified Build, Run & Terminal)
- [x] **Unified Run / Build Pipeline** — one-click `cargo check`, `build`, `run`, `test`, and `clippy` with structured `--message-format=json` diagnostics
- [x] **Embedded Interactive Terminal** — `xterm.js` (WebGL) backed by `portable-pty` with `xterm-256color` / `truecolor` and TUI key-passthrough for interactive CLI/TUI apps (`ir`, `vim`, `ratatui`, etc.)
- [ ] **Target & Profile Selector** — switch seamlessly between `debug`, `release`, targets (native, `wasm32-unknown-unknown`, embedded), and workspace binaries

---

## 🔮 Phase 3 — The Oracle (Live Contained Snippet Preview)
- [ ] **Inline & Side-Pane Snippet Runner** — run isolated `fn main()`, `#[test]`, and doc-test blocks right inside CodeMirror 6 via `Decoration.widget`
- [ ] **Pre-Warmed Scratch Workspace** — shared target cache + fast linker (`rust-lld` / `mold` / `lld`) for near-instant snippet execution
- [ ] **Proper Error & Panic Handling** — structured compiler error spans, panic backtraces, timeout/infinite-loop guards, and clean stdout/stderr rendering
- [ ] **Interactive Visual Previews** — WASM / canvas / HTML sandbox support for UI and graphics snippets

---

## 📦 Phase 4 — The Forum (Graphical Crates Browser & Installer)
- [ ] **Official Channels Pre-Configured** — built-in support for `crates.io` (sparse index + API), `docs.rs`, and RustSec advisories
- [ ] **Configurable Crate Sources** — add custom/private Cargo registries and alternate mirrors
- [ ] **Visual Crate Inspector** — version history, README/docs links, download stats, security badges, and interactive dependency tree
- [ ] **Safe `Cargo.toml` Installer** — feature-flag toggles and dependency installation via `toml_edit` + `cargo_metadata` without breaking comments or formatting

---

## 🧩 Phase 5 — The Pantheon (Extension Manager, Conflict Resolution & Toolchain Engine)
- [ ] **Extension Manager & Loaded Extensions** — modular plugin/extension architecture supporting popular Rust ecosystems (frontend & backend frameworks like Tauri, Leptos, Dioxus, Bevy, Axum, Actix, Tokio, SQLx, etc.)
- [ ] **Conflict Resolution Engine** — detect and resolve overlapping keybindings, LSP providers, snippet runners, crate version constraints, and extension hook priorities
- [ ] **Compiler & Toolchain Registration Engine**:
  - Extensions declaratively register required compilers, system packages, CLI tools, and crates (e.g., `wasm-pack`, `trunk`, `lld`, `sqlx-cli`, `rustup` targets)
  - Automatic environment scanning on startup/load
  - **UI Missing-Dependency Notifier** with direct download links (specific versioned/platform URLs when matched, or generic official fallback links when lookup fails)
  - Automatic path/location injection into the requesting extension when tools are already installed

---

## 🛡️ Phase 6 — Polish, Debugging & Releases
- [ ] **Cinematic Animated Background (Google Flow)** — atmospheric Roman-mythology animated backdrop with an optional **Still Background** alternative for low-power/focus mode
- [ ] **DAP Debugging (`lldb-dap` / `CodeLLDB`)** — breakpoints, call stacks, and variable inspection
- [ ] **Release Packaging Scripts** — automated MSI/NSIS, DMG, AppImage/DEB installers via `scripts/`, using the custom Angeronia Imperial crest icon (`src-tauri/icons/`) for installer branding, shortcuts, and file associations
- [ ] **Versioned Releases** — tracked in [CHANGELOG.md](./CHANGELOG.md) following Keep a Changelog
