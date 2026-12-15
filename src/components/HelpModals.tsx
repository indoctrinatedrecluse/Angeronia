import { createSignal, For, Show } from "solid-js";
import { openUrl } from "@tauri-apps/plugin-opener";
import { BookOpen, ExternalLink, Keyboard, Info, X } from "lucide-solid";
import angeroniaIcon from "../assets/angeronia-icon.png";
import { PaletteCommand } from "./CommandPalette";

export type HelpModalKind = "about" | "docs" | "shortcuts" | null;

interface DocSection {
  id: string;
  title: string;
  summary: string;
  details: string[];
}

interface HelpModalsProps {
  active: HelpModalKind;
  appVersion: string;
  rustEdition: string;
  modules: string[];
  commands: PaletteCommand[];
  onClose: () => void;
}

export function HelpModals(props: HelpModalsProps) {
  const [docQuery, setDocQuery] = createSignal("");
  const [shortcutQuery, setShortcutQuery] = createSignal("");

  const dynamicDocs = (): DocSection[] => [
    {
      id: "sanctum",
      title: "🏛️ Sanctum & Scriptorium (Editor & LSP)",
      summary: "Multi-tab CodeMirror 6 Rust editor powered by rust-analyzer.",
      details: [
        "Open any Rust workspace via File → Open Sanctum; recent workspace & open tabs persist automatically.",
        "Live rust-analyzer diagnostics appear inline via @codemirror/lint and in the Forge Diagnostics deck.",
        "Press F12 for Go to Definition, hover any symbol for documentation, and Ctrl+S to save.",
      ],
    },
    {
      id: "forge",
      title: "⚒️ The Forge (Cargo & TUI Terminal)",
      summary: "Unified Cargo check/clippy/test/build/run and WebGL xterm.js PTY.",
      details: [
        "Switch between native and wasm32-unknown-unknown targets and Debug/Release profiles.",
        "TUI Capture Mode forwards Tab, Ctrl+*, Alt+*, and F1-F12 directly to interactive TUI apps like ir edit, ir pmon, and vim.",
        "Type 'exit' or click Close Terminal to cleanly terminate the shell and any child processes.",
      ],
    },
    {
      id: "oracle",
      title: "🔮 The Oracle (Live Contained Snippet Preview)",
      summary: "tree-sitter-rust extraction and sandboxed snippet execution.",
      details: [
        "Detects fn main(), #[test], and helper functions dynamically as you type.",
        "Displays live output inline inside CodeMirror 6 and in the dedicated Oracle stage.",
        "Supports SVG/HTML visual output (ANGERONIA_VISUAL_HTML:) and // @oracle:wasm compilation.",
      ],
    },
    {
      id: "forum",
      title: "📦 The Forum (Crates Browser & Installer)",
      summary: "Official crates.io + docs.rs browser with comment-preserving Cargo.toml edits.",
      details: [
        "Pre-configured with official crates.io and docs.rs channels; add custom HTTPS/localhost registries.",
        "Inspect versions and toggle feature flags before installing into [dependencies] or [dev-dependencies].",
      ],
    },
    {
      id: "pantheon",
      title: "🧩 The Pantheon (Extensions, Conflicts & Toolchains)",
      summary: "Modular Rust ecosystem extensions with conflict resolution and tool scanning.",
      details: [
        "Includes 14 Rust & Crucible extensions (Tauri, Leptos, Dioxus, Axum, SQLx, Bevy, Ratatui, Serde, Clap, Tokio, WASM, Crucible IR, Deep Rust Quality, Probe-RS) plus 8 IDE Studio extensions (Courier, Alchemist, Tablet, Rustdoc Preview, Bitfield/repr(C), Scribe Clipboard, WSL2/SSH Remote, Theme & Keymap Studio).",
        "Scans PATH, rustup targets, and Cargo.toml; surfaces missing dependencies with specific or generic download links and resolves overlapping keybindings, snippet hooks, and crate constraints.",
      ],
    },
    {
      id: "annals",
      title: "🌿 The Annals (Visual Git Studio & GitHub Actions)",
      summary: "Interactive SVG commit graph, staging/diff, push/pull, and gh workflow control.",
      details: [
        "Stage, unstage, discard, view unified diffs, commit, pull, push, and switch/create branches.",
        "Monitor GitHub Actions runs and trigger reruns directly via the gh CLI.",
      ],
    },
    {
      id: "tribunal",
      title: "🐞 The Tribunal, Deep Rust & The Crucible",
      summary: "DAP debugger, ASM/MIR/LLVM-IR emitter, rustc --explain, coverage gutters, bloat, and flamegraphs.",
      details: [
        "Click the editor gutter to toggle breakpoints, launch debugging, inspect call stacks, and watch variables.",
        "The Crucible emits Assembly, MIR, and LLVM-IR (rustc / cargo-show-asm), runs rustc --explain E0xxx, and analyzes borrow-checker spans.",
        "Run cargo bloat, unused dependency scanning (cargo-machete or built-in AST scan), cargo semver-checks, cargo-llvm-cov (syncing green/red gutter markers in CodeMirror), cargo-insta, cargo-fuzz, and cargo-flamegraph SVG previews.",
        "Press Ctrl+. inside a Rust file to trigger rust-analyzer Quick-Fixes and apply code action edits.",
      ],
    },
    {
      id: "domains",
      title: "⚙️ Domain Studios (Docs, Bitfield, SQLx/SQLite, Probe-RS, WSL2/SSH)",
      summary: "Specialized Rust domain studios for systems, embedded, database, and remote workflows.",
      details: [
        "Live Rustdoc & Markdown Previewer renders /// doc-comments, //! crate docs, and .md files in real time.",
        "Systems Bitfield & #[repr(C)] Layout Inspector decodes hex/binary/endianness/floats and computes struct offsets & padding via tree-sitter-rust.",
        "SQLite & SQLx Studio executes local SQLite queries and runs sqlx migrate info/run/revert.",
        "Embedded Studio (probe-rs) lists debug probes and flashes firmware; WSL2 & Remote SSH Sanctum detects WSL distros and runs remote Cargo commands.",
      ],
    },
    {
      id: "scribe-themes",
      title: "📋 The Scribe (Clipboard) & Theme / Keymap Studio",
      summary: "OS-synced multi-entry clipboard history, live CSS palettes, and custom keybindings.",
      details: [
        "The Scribe captures editor copies and syncs with the OS clipboard, supporting pinning, search, and one-click insertion at the cursor (Ctrl+Shift+V).",
        "Theme & Keymap Studio switches live CSS themes (Imperial Gold, Solstice Obsidian, Vulcan Crimson, Aurelian Emerald), editor font size, and custom keybindings.",
      ],
    },
    {
      id: "runtime",
      title: `⚙️ Active Sanctum Modules (${props.modules.length})`,
      summary: `Running Rust Edition ${props.rustEdition} • ${props.commands.length} registered commands`,
      details: props.modules.map((m) => `Loaded module: ${m}`),
    },
  ];

  const filteredDocs = () => {
    const q = docQuery().trim().toLowerCase();
    if (!q) return dynamicDocs();
    return dynamicDocs().filter(
      (d) =>
        d.title.toLowerCase().includes(q) ||
        d.summary.toLowerCase().includes(q) ||
        d.details.some((line) => line.toLowerCase().includes(q))
    );
  };

  const shortcutItems = () => {
    const base = [
      { keys: "Ctrl+Shift+P", label: "Open Command Palette (All Categories)", cat: "Navigation" },
      { keys: "Ctrl+P", label: "Quick Open File in Workspace", cat: "Navigation" },
      { keys: "Ctrl+Shift+F", label: "Global Search & Replace", cat: "Search" },
      { keys: "Ctrl+S", label: "Save Active File (and trigger Oracle Auto-Run)", cat: "Editor" },
      { keys: "F12", label: "Go to Definition (rust-analyzer)", cat: "Editor / LSP" },
      { keys: "Ctrl+.", label: "Rust-Analyzer Quick-Fixes & Code Actions", cat: "Editor / LSP" },
      { keys: "F2", label: "Rename Symbol Across Workspace", cat: "Editor / LSP" },
      { keys: "Shift+F12", label: "Find All References", cat: "Editor / LSP" },
      { keys: "Ctrl+D", label: "Select Next Occurrence (Multi-Cursor)", cat: "Editor" },
      { keys: "Ctrl+G", label: "Go to Line[:Column]", cat: "Editor" },
      { keys: "Ctrl+/", label: "Toggle Line / Block Comment", cat: "Editor" },
      { keys: "Alt+Up / Alt+Down", label: "Move Line Up / Down", cat: "Editor" },
      { keys: "Shift+Alt+Down", label: "Duplicate Line Down", cat: "Editor" },
      { keys: "Alt+Z", label: "Toggle Word Wrap", cat: "Editor" },
      { keys: "Ctrl+= / Ctrl+- / Ctrl+0", label: "Zoom Editor Font In / Out / Reset", cat: "Editor" },
      { keys: "Ctrl+Shift+T", label: "Reopen Last Closed Tab", cat: "Navigation" },
      { keys: "Ctrl+F / H", label: "In-Editor Find & Replace", cat: "Editor" },
      { keys: "Ctrl+Shift+I", label: "Format Active Rust File (rustfmt)", cat: "Editor" },
      { keys: "Ctrl+Alt+K", label: "Toggle Line Bookmark", cat: "Editor" },
      { keys: "F5", label: "Polyglot: Run Active File", cat: "Forge" },
      { keys: "Ctrl+Shift+V", label: "Open The Scribe (Clipboard History)", cat: "Edit" },
      { keys: "Ctrl+`", label: "Focus Interactive Terminal", cat: "Forge" },
      { keys: "Ctrl+Shift+C / V", label: "Terminal Copy / Paste (in TUI Capture Mode)", cat: "Terminal" },
    ];
    for (const cmd of props.commands) {
      if (cmd.shortcut && !base.some((b) => b.keys === cmd.shortcut)) {
        base.push({ keys: cmd.shortcut, label: cmd.label, cat: cmd.category });
      }
    }
    const q = shortcutQuery().trim().toLowerCase();
    if (!q) return base;
    return base.filter(
      (s) =>
        s.keys.toLowerCase().includes(q) ||
        s.label.toLowerCase().includes(q) ||
        s.cat.toLowerCase().includes(q)
    );
  };

  return (
    <Show when={props.active !== null}>
      <div class="palette-backdrop" onClick={props.onClose}>
        <div class="help-modal" onClick={(e) => e.stopPropagation()}>
          <div class="help-modal-head">
            <div class="help-modal-title">
              <Show when={props.active === "about"}>
                <Info size={16} /> About Angeronia
              </Show>
              <Show when={props.active === "docs"}>
                <BookOpen size={16} /> Sanctum Documentation
              </Show>
              <Show when={props.active === "shortcuts"}>
                <Keyboard size={16} /> Keyboard Shortcuts
              </Show>
            </div>
            <button type="button" class="tab-close" onClick={props.onClose}>
              <X size={16} />
            </button>
          </div>

          <div class="help-modal-body">
            {/* ABOUT MODAL */}
            <Show when={props.active === "about"}>
              <div class="about-hero">
                <img src={angeroniaIcon} alt="Angeronia" class="about-crest" />
                <div>
                  <h2>ANGERONIA v{props.appVersion}</h2>
                  <p class="crest-subtitle">
                    Silentium et Ferrum — The Imperial Rust IDE (Edition {props.rustEdition})
                  </p>
                </div>
              </div>

              <div class="ornate-card">
                <h3>🕯️ Product Brief</h3>
                <p>
                  Named after <strong>Angerona</strong>, the uniquely Roman goddess of secrets,
                  mysteries, and the winter solstice (with no Greek mythos equivalent),{" "}
                  <strong>Angeronia</strong> is a purpose-built Rust IDE combining a{" "}
                  <strong>Tauri v2 + SolidJS + CodeMirror 6</strong> shell with an in-process{" "}
                  <strong>Rust</strong> engine (<code>angeronia-core</code>). It brings together
                  live contained snippet previews, a graphical crates browser, TUI-ready terminal
                  execution, visual Git &amp; Actions control, DAP debugging, and an extensible
                  ecosystem manager.
                </p>
              </div>

              <div class="ornate-card">
                <h3>🏛️ Author</h3>
                <p>
                  Created by <strong>Abhishek Mitra</strong> (<code>indoctrinatedrecluse</code>).
                </p>
                <div class="badge-row">
                  <button
                    type="button"
                    class="imperial-btn primary"
                    onClick={() =>
                      openUrl("https://github.com/indoctrinatedrecluse/").catch(() => {})
                    }
                  >
                    <ExternalLink size={12} /> GitHub (indoctrinatedrecluse)
                  </button>
                  <button
                    type="button"
                    class="imperial-btn"
                    onClick={() =>
                      openUrl("https://portfolio-flutter-78bcf.web.app/").catch(() => {})
                    }
                  >
                    <ExternalLink size={12} /> Portfolio Website
                  </button>
                  <button
                    type="button"
                    class="imperial-btn"
                    onClick={() =>
                      openUrl("https://github.com/indoctrinatedrecluse/Angeronia").catch(() => {})
                    }
                  >
                    <ExternalLink size={12} /> Angeronia Repo
                  </button>
                </div>
              </div>
            </Show>

            {/* DOCUMENTATION MODAL */}
            <Show when={props.active === "docs"}>
              <input
                class="imperial-input"
                value={docQuery()}
                onInput={(e) => setDocQuery(e.currentTarget.value)}
                placeholder="Search documentation (e.g. Oracle, TUI, Forum, DAP, Pantheon)..."
              />
              <div class="side-panel-stack">
                <For each={filteredDocs()}>
                  {(sec) => (
                    <div class="ornate-card">
                      <h3>{sec.title}</h3>
                      <p>{sec.summary}</p>
                      <ul class="doc-list">
                        <For each={sec.details}>
                          {(d) => <li>{d}</li>}
                        </For>
                      </ul>
                    </div>
                  )}
                </For>
              </div>
            </Show>

            {/* SHORTCUTS MODAL */}
            <Show when={props.active === "shortcuts"}>
              <input
                class="imperial-input"
                value={shortcutQuery()}
                onInput={(e) => setShortcutQuery(e.currentTarget.value)}
                placeholder="Filter shortcuts..."
              />
              <div class="installed-list">
                <For each={shortcutItems()}>
                  {(s) => (
                    <div class="installed-row">
                      <div>
                        <strong>{s.label}</strong>{" "}
                        <span class="crest-subtitle">({s.cat})</span>
                      </div>
                      <span class="gold-badge">{s.keys}</span>
                    </div>
                  )}
                </For>
              </div>
            </Show>
          </div>
        </div>
      </div>
    </Show>
  );
}
