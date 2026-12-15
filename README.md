<div align="center">

# 🏛️ ANGERONIA 🦀
### *The Imperial Rust IDE — Unlocking the Secrets of Systems Code*

[![Rust](https://img.shields.io/badge/Built_With-Rust-B7410E?style=for-the-badge&logo=rust&logoColor=white)](https://www.rust-lang.org/)
[![Tauri v2](https://img.shields.io/badge/Shell-Tauri_v2-FFC131?style=for-the-badge&logo=tauri&logoColor=black)](https://v2.tauri.app/)
[![SolidJS](https://img.shields.io/badge/Frontend-SolidJS-2C4F7C?style=for-the-badge&logo=solid&logoColor=white)](https://www.solidjs.com/)
[![CodeMirror 6](https://img.shields.io/badge/Editor-CodeMirror_6-D30707?style=for-the-badge)](https://codemirror.net/)
[![Version](https://img.shields.io/badge/Release-v0.2.0-8B5CF6?style=for-the-badge)](./CHANGELOG.md)

</div>

---

## 🕯️ Why *Angeronia*?

In ancient Roman religion, **Angerona (Angeronia)** is the enigmatic goddess of **secrets, mysteries, and the winter solstice** — famously depicted with a bound mouth and a finger to her lips (*silentium*), guarding the sacred, unspoken name of Rome. Crucially, **Angeronia has no Greek mythos equivalent**; she is purely, fiercely Roman.

**Angeronia** the IDE embodies that same spirit for **Rust** 🦀:
* ⚡ **Unapologetically Original** — built from the ground up *for* Rust, *in* Rust, rather than bolted onto a generic editor.
* 🏛️ **Flashy Roman Nomenclature & Aesthetics** — marble, Imperial Tyrian purple, burnished gold, and temple-grade tooling instead of sterile minimalism.
* 🔮 **Revealing Hidden Internals** — turning compiler mysteries, crate graphs, and live snippet execution into immediate visual clarity.

---

## 🎯 Scope

* 🧠 **Deep Rust & Polyglot Intelligence** — `rust-analyzer` LSP diagnostics, inlay hints, hover docs, `F12` go-to-definition, `Shift+F12` references, `F2` workspace rename, `Ctrl+.` quick-fixes, `tree-sitter-rust` sticky scroll & breadcrumbs, plus Multi-LSP (`zls`, `gopls`, `clangd`, `pyright`, `typescript-language-server`) and `F5` polyglot execution.
* 📜 **Industry-Standard CodeMirror 6 Editor** — interactive minimap with viewport lens & drag-scrubbing, `Ctrl+G` Go to Line/Col, `Alt+Z` word wrap, whitespace rendering, font zoom (`Ctrl+=`/`-`/`0`), line manipulation/commenting, split panes, gutter breakpoints/bookmarks, git diff hunks, `cargo-llvm-cov` coverage markers, and `Ctrl+Shift+T` tab restore.
* ⚡ **Live Snippet Previews (*Oracles*) & Split Visual Stage** — run and preview contained Rust snippets, doc-tests, `#[test]` blocks, and sandboxed SVG/HTML visual output inline right inside the editor or in the split right visual stage.
* 📦 **Graphical Crates Browser (*The Forum*)** — `crates.io` search, dependency graph inspection, feature-flag matrix, outdated crate auditor, `docs.rs` links, and 1-click `Cargo.toml` installation/removal.
* 🛠️ **Build, Debug & Terminal (*The Forge* & *The Tribunal*)** — structured `cargo` check/clippy/test/build/run with JSON diagnostics, DAP debugger, multi-tab PTY terminal (`PowerShell`, `Bash`, `WSL2`) with split view and **TUI Capture Mode**, and clean process/orphan cleanup.
* 🔬 **Crucible, Pro & Domain Studios** — Assembly/MIR/LLVM-IR emitter, `rustc --explain`, borrow-checker analyzer, `cargo-bloat`/`machete`/`semver-checks`/`insta`/`fuzz`/`flamegraph`, Serde/SQLx codegen, Criterion benchmarks, Tracing visualizer, WS/GraphQL/gRPC tester, WGSL/GLSL Shader Studio, Binary ELF/PE hex inspector, SQLite/SQLx, Rustdoc/Markdown previewer, `#[repr(C)]` layout inspector, `probe-rs` embedded, Docker/DevContainer, WSL2/SSH remote runner, **The Scribe** clipboard history, and Theme & Keymap Studio.
* 🧩 **Pantheon Extensions & AI** — Extension Manager & Conflict Resolution Engine with 25+ language packs, plus **BYOK AI Chat** (`genai` + `keyring` with `@file` context & workspace history) and **Antigravity (`agy acp`)** client integration.
* 🛡️ **Sovereign Licensing & Auto-Updater** — `Licensor`-backed Win32 HWID node-locking with DPAPI Registry vault, 60-day Evaluation Trial, paid extension gating, GitHub Releases auto-updater, and the `AngeroniaSetup` self-extracting installer.

---

## ⚙️ Tech Stack

| Layer | Choice | Purpose |
| :--- | :--- | :--- |
| **Desktop Shell** | 🦀 **Tauri v2 (Monolith)** | Native OS window, custom title bar, Tokio async runtime, streaming IPC `Channel<T>` |
| **Frontend UI** | 💠 **SolidJS + TypeScript + Imperial CSS** | Fine-grained reactive UI, bounded ±30% pane resizers, zero Virtual DOM overhead |
| **Code Editor** | 📜 **CodeMirror 6** | Modular editor with `Compartment`s, inline `Decoration.widget` Oracles, minimap, and sticky scroll |
| **Terminal** | 💻 **`xterm.js` (WebGL) + `portable-pty`** | Multi-tab interactive PTY terminal with split panes and TUI Capture Mode |
| **AI & Vault** | 🤖 **`genai` + `keyring` + Win32 DPAPI** | Multi-provider BYOK streaming AI, `agy acp` client, OS keychain, and encrypted Registry license storage |
| **Core Engine & Setup** | ⚙️ **`angeronia-core` + `angeronia-setup`** | `rust-analyzer`, `tree-sitter-rust`, `cargo_metadata`, `toml_edit`, `reqwest`, and self-extracting GUI installer |

---

## 🏛️ Planned Architecture

Angeronia is built as a **Tauri v2 Monolith** with core IDE logic isolated in a dedicated workspace crate (`angeronia-core`) and a standalone self-extracting installer (`angeronia-setup`), keeping the shell thin and modular:

```text
Angeronia/
├── src/                    # 💠 SolidJS frontend (CodeMirror 6, Crates Forum, Oracle Previews, Pro/Domain Studios, xterm.js)
├── crates/
│   ├── angeronia-core/     # ⚙️ Pure Rust IDE engine (LSP, Cargo, PTY, Oracles, Forum, Crucible, AI, Licensing, Updater)
│   └── angeronia-setup/    # 🛡️ Theme-consistent GUI installer & uninstaller (Desktop/Start shortcuts, silent --update)
├── src-tauri/              # 🦀 Thin Tauri v2 shell exposing angeronia-core via Commands & Channels
├── LICENSE                 # 📜 Proprietary license & usage terms
├── ROADMAP.md              # 🗺️ Planned features & milestones
└── CHANGELOG.md            # 📜 Release history (Keep a Changelog)
```

---

## 📜 Project Docs

* 🗺️ **[ROADMAP.md](./ROADMAP.md)** — Features, milestones, and roadmap
* 📖 **[CHANGELOG.md](./CHANGELOG.md)** — Version history (*Keep a Changelog* format)
* 📜 **[LICENSE](./LICENSE)** — Proprietary software license & terms
