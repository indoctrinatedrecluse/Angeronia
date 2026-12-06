import { createSignal, onMount, Show } from "solid-js";
import { invoke } from "@tauri-apps/api/core";
import {
  Sparkles,
  Package,
  ScrollText,
  Play,
  Hammer,
  FileCode2,
  ShieldCheck,
} from "lucide-solid";
import angeroniaIcon from "./assets/angeronia-icon.png";
import { CodeEditor } from "./components/CodeEditor";
import "./App.css";

interface SanctumStatus {
  app_name: string;
  motto: string;
  rust_edition: string;
  modules: string[];
}

type Pillar = "scriptorium" | "oracle" | "forum" | "forge";

const STARTER_RUST_SNIPPET = `//! Angeronia Sanctum — Sample Rust Oracle Snippet
use std::fmt;

#[derive(Debug)]
struct OracleProphecy {
    deity: &'static str,
    secret: &'static str,
}

impl fmt::Display for OracleProphecy {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "🏛️ {}: \\"{}\\"", self.deity, self.secret)
    }
}

fn main() {
    let prophecy = OracleProphecy {
        deity: "Angerona",
        secret: "Silentium et Ferrum — Rust without compromise",
    };
    println!("{prophecy}");
}
`;

export function App() {
  const [activePillar, setActivePillar] = createSignal<Pillar>("scriptorium");
  const [code, setCode] = createSignal(STARTER_RUST_SNIPPET);
  const [status, setStatus] = createSignal<SanctumStatus>({
    app_name: "Angeronia",
    motto: "Silentium et Ferrum — Secrets of Rust Revealed",
    rust_edition: "2024",
    modules: [
      "Scriptorium (Editor)",
      "The Oracle (Live Snippets)",
      "The Forum (Crates Browser)",
      "The Forge (Build & PTY)",
    ],
  });

  onMount(async () => {
    try {
      const res = await invoke<SanctumStatus>("sanctum_status");
      setStatus(res);
    } catch {
      // Running in standalone Vite browser preview without Tauri host
    }
  });

  return (
    <div class="imperial-shell">
      {/* Top Imperial Header */}
      <header class="imperial-header">
        <div class="crest-group">
          <div class="crest-emblem">
            <img src={angeroniaIcon} alt="Angeronia Crest" class="crest-icon-img" />
          </div>
          <div>
            <div class="crest-title">{status().app_name}</div>
            <div class="crest-subtitle">{status().motto}</div>
          </div>
        </div>

        <div class="header-actions">
          <button
            class="imperial-btn"
            onClick={() => setActivePillar("oracle")}
            title="Inspect live snippet preview"
          >
            <Sparkles size={14} />
            Invoke Oracle
          </button>
          <button
            class="imperial-btn"
            onClick={() => setActivePillar("forum")}
            title="Browse official crates.io registry"
          >
            <Package size={14} />
            The Forum
          </button>
          <button
            class="imperial-btn primary"
            onClick={() => setActivePillar("forge")}
            title="Build & Run via Cargo"
          >
            <Play size={14} />
            Forge & Run
          </button>
        </div>
      </header>

      {/* Main 4-Column Sanctum Layout */}
      <main class="sanctum-body">
        {/* Left Pillar Rail */}
        <nav class="pillar-rail" aria-label="Sanctum Pillars">
          <button
            class={`pillar-tab ${activePillar() === "scriptorium" ? "active" : ""}`}
            onClick={() => setActivePillar("scriptorium")}
            title="Scriptorium — Code Editor"
          >
            <ScrollText size={20} />
          </button>
          <button
            class={`pillar-tab ${activePillar() === "oracle" ? "active" : ""}`}
            onClick={() => setActivePillar("oracle")}
            title="The Oracle — Live Snippet Preview"
          >
            <Sparkles size={20} />
          </button>
          <button
            class={`pillar-tab ${activePillar() === "forum" ? "active" : ""}`}
            onClick={() => setActivePillar("forum")}
            title="The Forum — Crates Browser"
          >
            <Package size={20} />
          </button>
          <button
            class={`pillar-tab ${activePillar() === "forge" ? "active" : ""}`}
            onClick={() => setActivePillar("forge")}
            title="The Forge — Build & Terminal"
          >
            <Hammer size={20} />
          </button>
        </nav>

        {/* Left Sidebar */}
        <aside class="sanctum-sidebar">
          <div class="panel-heading">
            <span>Codex</span>
            <span>src/</span>
          </div>
          <div class="scroll-tree">
            <div class="tree-item active">
              <FileCode2 size={15} />
              <span>main.rs</span>
            </div>
            <div class="tree-item">
              <FileCode2 size={15} />
              <span>Cargo.toml</span>
            </div>
          </div>
        </aside>

        {/* Center CodeMirror 6 Scriptorium */}
        <section class="scriptorium-stage">
          <div class="editor-tabs">
            <div class="editor-tab">
              <FileCode2 size={14} />
              <span>main.rs</span>
            </div>
          </div>
          <CodeEditor initialCode={code()} onChange={setCode} />
        </section>

        {/* Right Imperial Context Column */}
        <aside class="oracle-column">
          <div class="panel-heading">
            <span>
              {activePillar() === "forum"
                ? "The Forum — Crates"
                : activePillar() === "forge"
                  ? "The Forge — Output"
                  : "The Oracle — Preview"}
            </span>
          </div>

          <div class="oracle-content">
            <Show when={activePillar() === "scriptorium" || activePillar() === "oracle"}>
              <div class="ornate-card">
                <h3>🔮 Contained Snippet Oracle</h3>
                <p>
                  Live inline previews for <code>fn main()</code>,{" "}
                  <code>#[test]</code>, and doc-tests will render here and
                  directly inside CodeMirror 6.
                </p>
                <div class="badge-row">
                  <span class="gold-badge">{code().split("\n").length} lines</span>
                  <span class="gold-badge">tree-sitter-rust</span>
                  <span class="gold-badge">Edition {status().rust_edition}</span>
                </div>
              </div>
            </Show>

            <Show when={activePillar() === "forum"}>
              <div class="ornate-card">
                <h3>🏛️ The Crates Forum</h3>
                <p>
                  Graphical browser for <strong>crates.io</strong>,{" "}
                  <strong>docs.rs</strong>, and feature-flag installation via{" "}
                  <code>toml_edit</code> &amp; <code>cargo_metadata</code>.
                </p>
              </div>
            </Show>

            <Show when={activePillar() === "forge"}>
              <div class="ornate-card">
                <h3>⚒️ The Cargo Forge</h3>
                <p>
                  Structured <code>cargo build/run</code> diagnostics and an
                  embedded <code>xterm.js</code> + <code>portable-pty</code>{" "}
                  terminal.
                </p>
              </div>
            </Show>

            <div class="ornate-card">
              <h3>🕯️ Sanctum Engine</h3>
              <p>
                Powered by <code>angeronia-core</code> inside a Tauri v2
                Monolith.
              </p>
              <div class="badge-row">
                {status().modules.map((mod) => (
                  <span class="gold-badge">{mod}</span>
                ))}
              </div>
            </div>
          </div>
        </aside>
      </main>

      {/* Bottom Status Bar */}
      <footer class="imperial-statusbar">
        <span class="status-pill">
          <ShieldCheck size={13} />
          Tauri v2 Monolith • Edition {status().rust_edition}
        </span>
        <span>SolidJS + CodeMirror 6 • Angeronia v0.1.0</span>
      </footer>
    </div>
  );
}

export default App;
