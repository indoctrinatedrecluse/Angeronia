<div align="center">

# 🏛️ ANGERONIA 🦀
### *The Imperial Rust IDE — Unlocking the Secrets of Systems Code*

[![Rust](https://img.shields.io/badge/Built_With-Rust-B7410E?style=for-the-badge&logo=rust&logoColor=white)](https://www.rust-lang.org/)
[![Tauri v2](https://img.shields.io/badge/Shell-Tauri_v2-FFC131?style=for-the-badge&logo=tauri&logoColor=black)](https://v2.tauri.app/)
[![SolidJS](https://img.shields.io/badge/Frontend-SolidJS-2C4F7C?style=for-the-badge&logo=solid&logoColor=white)](https://www.solidjs.com/)
[![CodeMirror 6](https://img.shields.io/badge/Editor-CodeMirror_6-D30707?style=for-the-badge)](https://codemirror.net/)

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

* 🧠 **Deep Rust Intelligence** — `rust-analyzer` LSP diagnostics, inlay hints, go-to-definition, and `tree-sitter-rust` structural parsing.
* ⚡ **Live Snippet Previews (*Oracles*)** — run and preview contained Rust snippets, doc-tests, and `#[test]` blocks inline right inside the editor.
* 📦 **Graphical Crates Browser (*The Forum*)** — visual `crates.io` search, dependency graph inspection, feature-flag toggles, `docs.rs` links, and safe `Cargo.toml` installation.
* 🛠️ **Effortless Build & Run (*The Forge*)** — structured `cargo` builds, one-click execution, and an embedded interactive terminal.

---

## ⚙️ Tech Stack

| Layer | Choice | Purpose |
| :--- | :--- | :--- |
| **Desktop Shell** | 🦀 **Tauri v2 (Monolith)** | Native OS window, Tokio async runtime, streaming IPC `Channel<T>` |
| **Frontend UI** | 💠 **SolidJS + TypeScript + Tailwind CSS** | Fine-grained reactive UI with zero Virtual DOM overhead |
| **Code Editor** | 📜 **CodeMirror 6** | Modular editor with inline `Decoration.widget` live-preview cards |
| **Terminal** | 💻 **`xterm.js` + `portable-pty`** | Full interactive PTY terminal for Cargo & CLI workflows |
| **Core Engine** | ⚙️ **`angeronia-core` (Rust)** | `rust-analyzer`, `tree-sitter-rust`, `cargo_metadata`, `toml_edit`, `tame-index` / `crates_io_api` |

---

## 🏛️ Planned Architecture

Angeronia starts as a **Tauri v2 Monolith** with core IDE logic isolated in a dedicated workspace crate (`angeronia-core`), making it trivial to split into background daemons or LSP proxies as features grow:

```text
Angeronia/
├── src/                    # 💠 SolidJS frontend (CodeMirror 6, Crates Forum, Oracle Previews, xterm.js)
├── crates/
│   └── angeronia-core/     # ⚙️ Pure Rust IDE engine (LSP, Cargo, PTY, Snippet Runner, Crates.io)
├── src-tauri/              # 🦀 Thin Tauri v2 shell exposing angeronia-core via Commands & Channels
├── ROADMAP.md              # 🗺️ Planned features & milestones
└── CHANGELOG.md            # 📜 Release history (Keep a Changelog)
```

---

## 📜 Project Docs

* 🗺️ **[ROADMAP.md](./ROADMAP.md)** — Upcoming features & milestones
* 📖 **[CHANGELOG.md](./CHANGELOG.md)** — Version history (*Keep a Changelog* format)
