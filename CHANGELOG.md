# Changelog

All notable changes to **Angeronia** will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.2.0] - 2026-12-15
### Added
- **Text Editor Quality-of-Life Suite (`src/components/CodeEditor.tsx`, `src/App.tsx`):**
  - **Live Status Bar Telemetry:** Displays `Ln X, Col Y` (with selection character count), `LF`/`CRLF`, `UTF-8`, and quick `Wrap` / `WS` toggles in the bottom status bar.
  - **Go to Line / Column (`Ctrl+G`):** Floating `Go to Line[:Col]` popover (`42` or `42:10`), also clickable from the status bar and Command Palette.
  - **Line Manipulation & Commenting:** `Ctrl+/` (`toggleComment`), `Alt+Up`/`Alt+Down` (`moveLineUp`/`moveLineDown`), and `Shift+Alt+Down` (`copyLineDown`).
  - **Word Wrap (`Alt+Z`) & Render Whitespace:** Powered by CodeMirror 6 `Compartment`s so toggling preserves undo history and cursor position.
  - **Editor Font Zoom (`Ctrl+=` / `Ctrl+-` / `Ctrl+0`):** Live-scales `editorFontSize` (`10–24px`, reset to `14px`).
  - **Minimap Viewport Lens & Drag-Scrubbing:** Highlighted viewport lens tracking `.cm-scroller` with click-and-drag scrubbing plus `scrollPastEnd()`.
  - **Sticky Scroll Header & Reopen Closed Tab (`Ctrl+Shift+T`):** Pins enclosing Rust `mod`/`impl`/`fn` scopes (`rust_breadcrumbs`) when scrolled down, and restores recently closed tabs from a stack.
- **Pro Rust Extensions & Split Right Visual Stage:** Added **Serde & Schema Codegen** (JSON/SQL to Rust `struct`s + `sqlx::FromRow`), **Criterion Benchmark Runner**, **Tracing / Structured Log Visualizer**, **WebSocket / GraphQL / gRPC Tester**, **WGSL / GLSL Shader Studio**, and **Binary / ELF / PE Hex & Section Inspector**, alongside a 1-click **Forum** Cargo crate installer/remover and split vertical right visual stage.
- **Industry-Standard Editor Enhancements:** Added gutter breakpoints & bookmarks, git diff hunks, `rust-analyzer` inlay hints, hover docs, `F2` rename, `Ctrl+.` quick-fixes, and `cargo-llvm-cov` coverage markers.

### Fixed
- **Rust Syntax Highlighting & Bounded Pane Resizing (`src/App.tsx`, `src/App.css`):** Fixed CodeMirror 6 Rust highlighting, enforced strict ±30% / viewport-aware bounds on all pane resizers (including on window resize), and ensured toolbars, tabs, and buttons wrap cleanly inside narrowed panes without overflowing out of bounds.

## [0.1.3] - 2026-12-07
### Fixed
- **Editor & Bottom Forge/Diagnostics Containment (`src/App.css`):** Changed `.scriptorium-stage` and `.split-pane-col` to `minmax(0, 1fr)` with `overflow: hidden` and constrained `.code-editor-wrap` / `.editor-panes-grid` with `min-height: 0; overflow: hidden` so long files scroll cleanly inside CodeMirror 6 without overlapping or obscuring the bottom Forge, Diagnostics, or Refs & Marks panes.
- **Bottom Forge & Terminal Toolbar Spacing (`src/App.css`):** Changed `.forge-deck` from fixed `38px 1fr` to `auto minmax(0, 1fr)` and added `flex-wrap: wrap` with compact button sizing on `.forge-bar` / `.terminal-toolbar` so multi-tab terminal buttons never overlap the upper terminal surface.

## [0.1.2] - 2026-12-07
### Added
- **LSP Navigation & Refactoring Pro (`F2`, `Shift+F12`, Breadcrumbs):** Added `textDocument/rename` inline rename popover with atomic multi-file `lsp_apply_edits`, `textDocument/references` panel (`Refs & Marks`), and live `tree-sitter-rust` clickable symbol breadcrumbs above CodeMirror 6.
- **Polyglot Active-File Runner (`F5`) & Multi-LSP Bridge:** Added `polyglot_run_file` executing Rust, Python, Go, Zig, TypeScript/JS, C/C++, Lua, Haskell, Elixir, Nim, Fortran, Perl, Bash, and PowerShell files directly, plus `lsp_start_for_file` to attach `rust-analyzer`, `zls`, `gopls`, `clangd`, `pyright-langserver`, or `typescript-language-server` per file type.
- **Multi-Tab Terminal Profiles & Split PTY:** Upgraded `PtyManager` to support named concurrent sessions with `+ Shell`, `+ Bash`, and `+ WSL2` profiles and side-by-side split terminal view.
- **Cargo Feature Matrix & Outdated Crate Auditor:** Added `--all-features`, `--no-default-features`, and `--features` controls to The Forge bar, plus `Check Outdated` (`cargo outdated` / `cargo update --dry-run`) in The Forum.
- **Workspace `TODO` / `SAFETY:` Radar & Gutter Bookmarks (`Ctrl+Alt+K`):** Added project-wide `.gitignore`-aware `TODO`/`FIXME`/`HACK`/`BUG`/`SAFETY:` scanner in SearchPanel and persistent line bookmarks.
- **Docker & DevContainer Studio:** Added `Dockerfile`/`Compose`/`.devcontainer` detection, container list (`docker ps`), image build, `compose up/down`, container logs, and stop controls in Domain Studios.
- **Release Checksums & One-Click Diff Apply:** Added `Apply Change to Editor` button in `DiffView` and automated `SHA256SUMS-*.txt` generation across Windows, macOS, and Linux jobs in `.github/workflows/release.yml`.

## [0.1.1] - 2026-12-07
### Fixed
- **Modal Backdrop Layout Collapse (`src/App.css`):** Fixed `.imperial-shell > *:not(.imperial-backdrop-layer)` overriding `.palette-backdrop` from `position: fixed` to `position: relative` inside the root CSS Grid, which collapsed the main workspace when opening **License**, **Updater**, **Help**, **API Keys**, or **Command Palette** modals.
- **Responsive Title Bar, Header, Status Bar & Overflow Guards (`src/App.css`):** Made `.imperial-header`, `.header-actions`, `.header-group`, `.forge-bar`, `.forge-tabs`, `.studio-subtabs`, and `.imperial-statusbar` wrap cleanly downwards when resizing the window, keeping custom minimize/maximize/close controls and license badges strictly in-bounds.
- **Bounded Draggable Pane Resizers (`src/App.tsx`, `src/App.css`):** Added smooth drag resizers for the Codex sidebar, Right Pillar column, and Forge/Terminal deck, strictly bounded to ±30% of base dimensions and viewport-safe limits, with `min-width: 0` and `overflow-wrap: anywhere` on cards/panels.

## [0.1.0] - 2026-12-07
### Added
- **Sanctum & Scriptorium:** Tauri v2 Monolith + `angeronia-core` workspace architecture, SolidJS + CodeMirror 6 editor, Codex file explorer, custom Imperial Roman title bar & window controls, and `rust-analyzer` LSP integration (diagnostics, inline `@codemirror/lint` markers, hover docs, autocompletion, inlay hints, `F12` go-to-definition, and `Ctrl+.` Quick-Fixes).
- **The Forge & PTY:** Unified `cargo check`, `clippy`, `test`, `build`, and `run` pipeline with `--message-format=json` diagnostics, `Debug`/`Release` & target selector (`native`, `wasm32-unknown-unknown`), and WebGL `xterm.js` + `portable-pty` terminal with **TUI Capture Mode** (`xterm-256color`, `truecolor`) and clean exit/orphan cleanup.
- **The Oracle & Forum:** `tree-sitter-rust` contained snippet detection, timeout-protected execution, inline CodeMirror 6 preview cards, sandboxed SVG/HTML visual previews, `wasm32-unknown-unknown` compilation, and graphical Cargo crates browser with dependency graph.
- **The Pantheon & Multi-Language Support:** Extension Manager & Conflict Resolution Engine (keybindings, snippet hooks, crate constraints, and file-extension conflicts) with 25+ language packs (Rust, TypeScript/JS, Python, C/C++, Go, Zig, Nim, Gleam, Elixir, Haskell, OCaml, Erlang, Clojure, Lua, Fortran, Perl, SQL, HTML/CSS/YAML/TOML/JSON, Dockerfile, Protobuf, Assembly/WAT, Diff) and Command Palette syntax switcher.
- **Deep Rust, Crucible & Domain Studios:** Assembly/MIR/LLVM-IR emitter, `rustc --explain E0xxx`, borrow-checker analyzer, `cargo-bloat`, `cargo-machete` (with built-in AST fallback), `cargo-semver-checks`, `cargo-llvm-cov` gutter coverage markers, `cargo-insta`, `cargo-fuzz`, `cargo-flamegraph` SVG viewer, Embedded (`probe-rs`), SQLite/SQLx Studio, Live Rustdoc & Markdown Previewer, Systems Bitfield & `#[repr(C)]` Layout Inspector, **The Scribe** OS-synced Clipboard History, WSL2/SSH Remote Runner, and Theme & Keymap Studio.
- **BYOK AI Chat & Antigravity (`agy acp`):** Multi-provider `genai` + `keyring` streaming chat with `@file` context, workspace-scoped history/archiving, YOLO/Turbo modes, and `agy acp` client integration.
- **Sovereign Licensing & Extension Gating:** Integrated with `Licensor` (`/activate`, `/validate`, `/deactivate`) with Win32 HWID node-locking, DPAPI-encrypted Windows Registry persistence (`HKCU\Software\Angeronia\License`), 60-day Evaluation Trial, Paid gating for UI extensions/studios (excluding language support & terminal), progressive tier badges (`TRIAL` -> `USER` -> `DEV` -> `ADMIN`), **Help -> License...** modal with Reveal/Remove & proprietary `LICENSE` agreement, and lockout enforcement on expiration.
- **Auto-Updater & Imperial Installer:** GitHub Releases auto-updater (`Help -> Check for Updates...` + startup check) with Markdown release notes, live download progress bar, and temp artifact cleanup; plus theme-consistent `AngeroniaSetup` self-extracting installer (Desktop shortcut, Start Menu pin, custom install directory, silent `--update` mode) and portable ZIP release workflow.
