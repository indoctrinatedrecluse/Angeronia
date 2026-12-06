import { createSignal, For, onMount, Show } from "solid-js";
import { Channel, invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";
import {
  FolderOpen,
  Save,
  Play,
  Hammer,
  CheckCircle2,
  FlaskConical,
  Sparkles,
  Square,
  Terminal as TerminalIcon,
  AlertTriangle,
  ScrollText,
  FileCode2,
  X,
  RotateCw,
  ShieldCheck,
} from "lucide-solid";
import angeroniaIcon from "./assets/angeronia-icon.png";
import { CodeEditor, JumpTarget } from "./components/CodeEditor";
import { FileTree, WorkspaceNode } from "./components/FileTree";
import { TerminalPanel } from "./components/TerminalPanel";
import "./App.css";

interface SanctumStatus {
  app_name: string;
  motto: string;
  rust_edition: string;
  modules: string[];
}

interface CargoWorkspaceInfo {
  workspace_root: string;
  packages: string[];
  binaries: string[];
  has_cargo_toml: boolean;
}

interface OpenTab {
  path: string;
  name: string;
  content: string;
  savedContent: string;
}

interface ForgeDiagnostic {
  level: string;
  message: string;
  file?: string;
  line?: number;
  column?: number;
  rendered?: string;
}

interface LogLine {
  text: string;
  kind: "stdout" | "stderr" | "cmd" | "ok" | "err";
}

type ForgeEvent =
  | { kind: "started"; command: string }
  | {
      kind: "diagnostic";
      level: string;
      message: string;
      file?: string;
      line?: number;
      column?: number;
      rendered?: string;
    }
  | { kind: "stdout"; line: string }
  | { kind: "stderr"; line: string }
  | { kind: "finished"; success: boolean; code: number; duration_ms: number };

type ForgeTab = "terminal" | "diagnostics" | "output";

export function App() {
  const [status, setStatus] = createSignal<SanctumStatus>({
    app_name: "Angeronia",
    motto: "Silentium et Ferrum — Secrets of Rust Revealed",
    rust_edition: "2024",
    modules: [],
  });

  const [workspaceRoot, setWorkspaceRoot] = createSignal<string>("");
  const [tree, setTree] = createSignal<WorkspaceNode[]>([]);
  const [cargoInfo, setCargoInfo] = createSignal<CargoWorkspaceInfo | null>(null);
  const [selectedBin, setSelectedBin] = createSignal<string>("");
  const [releaseMode, setReleaseMode] = createSignal(false);

  const [tabs, setTabs] = createSignal<OpenTab[]>([]);
  const [activeTabPath, setActiveTabPath] = createSignal<string | null>(null);
  const [jumpTarget, setJumpTarget] = createSignal<JumpTarget | undefined>();

  const [forgeTab, setForgeTab] = createSignal<ForgeTab>("diagnostics");
  const [forgeRunning, setForgeRunning] = createSignal(false);
  const [logs, setLogs] = createSignal<LogLine[]>([]);
  const [diagnostics, setDiagnostics] = createSignal<ForgeDiagnostic[]>([]);
  const [ptyNonce, setPtyNonce] = createSignal(0);
  const [ptyClearNonce, setPtyClearNonce] = createSignal(0);
  const [tuiCapture, setTuiCapture] = createSignal(true);
  const [ptySize, setPtySize] = createSignal<{ cols: number; rows: number }>({
    cols: 80,
    rows: 24,
  });

  onMount(async () => {
    try {
      const res = await invoke<SanctumStatus>("sanctum_status");
      setStatus(res);
    } catch {
      // Standalone browser preview fallback
    }
  });

  const activeTab = () => tabs().find((t) => t.path === activeTabPath()) ?? null;

  const loadWorkspace = async (root: string) => {
    setWorkspaceRoot(root);
    setTabs([]);
    setActiveTabPath(null);
    setDiagnostics([]);
    setLogs([]);

    const [nodes, info] = await Promise.all([
      invoke<WorkspaceNode[]>("open_workspace_tree", { root }),
      invoke<CargoWorkspaceInfo>("inspect_workspace", { root }),
    ]);

    setTree(nodes);
    setCargoInfo(info);
    setSelectedBin(info.binaries[0] ?? "");
    setPtyNonce((n) => n + 1);
  };

  const handleOpenFolder = async () => {
    const selected = await open({
      directory: true,
      multiple: false,
      title: "Open Rust Sanctum (Workspace Folder)",
    });
    if (typeof selected === "string" && selected.length > 0) {
      await loadWorkspace(selected);
    }
  };

  const openFileInTab = async (path: string, name: string, jump?: { line: number; column?: number }) => {
    const existing = tabs().find((t) => t.path === path);
    if (existing) {
      setActiveTabPath(path);
      if (jump) {
        setJumpTarget({ line: jump.line, column: jump.column, nonce: Date.now() });
      }
      return;
    }

    const content = await invoke<string>("read_file", { path });
    setTabs((prev) => [...prev, { path, name, content, savedContent: content }]);
    setActiveTabPath(path);
    if (jump) {
      setJumpTarget({ line: jump.line, column: jump.column, nonce: Date.now() });
    }
  };

  const handleSelectNode = (node: WorkspaceNode) => {
    if (!node.is_dir) {
      openFileInTab(node.path, node.name).catch((err) => {
        setLogs((prev) => [...prev, { text: `Failed to open ${node.name}: ${err}`, kind: "err" }]);
      });
    }
  };

  const updateActiveContent = (next: string) => {
    const current = activeTabPath();
    if (!current) return;
    setTabs((prev) =>
      prev.map((t) => (t.path === current ? { ...t, content: next } : t))
    );
  };

  const saveActiveTab = async () => {
    const tab = activeTab();
    if (!tab) return;
    await invoke("save_file", { path: tab.path, content: tab.content });
    setTabs((prev) =>
      prev.map((t) =>
        t.path === tab.path ? { ...t, savedContent: tab.content } : t
      )
    );
  };

  const closeTab = (path: string, e: MouseEvent) => {
    e.stopPropagation();
    const nextTabs = tabs().filter((t) => t.path !== path);
    setTabs(nextTabs);
    if (activeTabPath() === path) {
      setActiveTabPath(nextTabs.length ? nextTabs[nextTabs.length - 1].path : null);
    }
  };

  const triggerForge = async (action: "check" | "build" | "run" | "test" | "clippy") => {
    const root = workspaceRoot();
    if (!root || forgeRunning()) return;

    // Auto-save dirty tabs before invoking Cargo
    for (const tab of tabs()) {
      if (tab.content !== tab.savedContent) {
        await invoke("save_file", { path: tab.path, content: tab.content });
        setTabs((prev) =>
          prev.map((t) =>
            t.path === tab.path ? { ...t, savedContent: tab.content } : t
          )
        );
      }
    }

    setForgeRunning(true);
    setDiagnostics([]);
    setLogs([]);
    setForgeTab(action === "run" || action === "test" ? "output" : "diagnostics");

    const channel = new Channel<ForgeEvent>();
    channel.onmessage = (ev) => {
      if (ev.kind === "started") {
        setLogs((prev) => [...prev, { text: `$ ${ev.command}`, kind: "cmd" }]);
      } else if (ev.kind === "diagnostic") {
        setDiagnostics((prev) => [
          ...prev,
          {
            level: ev.level,
            message: ev.message,
            file: ev.file,
            line: ev.line,
            column: ev.column,
            rendered: ev.rendered,
          },
        ]);
        if (ev.rendered) {
          setLogs((prev) => [...prev, { text: ev.rendered!, kind: "stderr" }]);
        }
      } else if (ev.kind === "stdout") {
        setLogs((prev) => [...prev, { text: ev.line, kind: "stdout" }]);
      } else if (ev.kind === "stderr") {
        setLogs((prev) => [...prev, { text: ev.line, kind: "stderr" }]);
      } else if (ev.kind === "finished") {
        setForgeRunning(false);
        const summary = `Process exited with code ${ev.code} in ${(ev.duration_ms / 1000).toFixed(2)}s`;
        setLogs((prev) => [
          ...prev,
          { text: summary, kind: ev.success ? "ok" : "err" },
        ]);
      }
    };

    try {
      await invoke("run_forge", {
        root,
        action,
        release: releaseMode(),
        bin: selectedBin() || null,
        onEvent: channel,
      });
    } catch (err) {
      setForgeRunning(false);
      setLogs((prev) => [...prev, { text: String(err), kind: "err" }]);
    }
  };

  const stopForge = async () => {
    await invoke("stop_forge").catch(() => {});
    setForgeRunning(false);
  };

  const jumpToDiagnostic = (diag: ForgeDiagnostic) => {
    if (!diag.file) return;
    const parts = diag.file.split(/[/\\]/);
    const name = parts[parts.length - 1] || diag.file;
    openFileInTab(diag.file, name, {
      line: diag.line ?? 1,
      column: diag.column,
    }).catch(() => {});
  };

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
            onClick={handleOpenFolder}
            data-tip="Open Sanctum — Select any local Rust/Cargo project folder"
          >
            <FolderOpen size={14} />
            Open Sanctum
          </button>

          <button
            class="imperial-btn"
            disabled={!activeTab() || activeTab()!.content === activeTab()!.savedContent}
            onClick={saveActiveTab}
            data-tip="Seal Scroll (Ctrl+S) — Save active file changes to disk"
          >
            <Save size={14} />
            Save
          </button>

          <Show when={(cargoInfo()?.binaries.length ?? 0) > 1}>
            <select
              class="imperial-select"
              value={selectedBin()}
              onChange={(e) => setSelectedBin(e.currentTarget.value)}
              data-tip="Select target binary crate for Cargo build & run"
            >
              <For each={cargoInfo()?.binaries ?? []}>
                {(bin) => <option value={bin}>{bin}</option>}
              </For>
            </select>
          </Show>

          <button
            class={`imperial-btn ${releaseMode() ? "active-toggle" : ""}`}
            onClick={() => setReleaseMode((r) => !r)}
            data-tip="Toggle Debug vs --release optimization profile"
          >
            {releaseMode() ? "Release" : "Debug"}
          </button>

          <button
            class="imperial-btn"
            disabled={!workspaceRoot() || forgeRunning()}
            onClick={() => triggerForge("check")}
            data-tip="Augury (cargo check) — Fast type & borrow-checker verification"
          >
            <CheckCircle2 size={14} />
            Check
          </button>

          <button
            class="imperial-btn"
            disabled={!workspaceRoot() || forgeRunning()}
            onClick={() => triggerForge("clippy")}
            data-tip="Censor (cargo clippy) — Run Rust lints & idiomatic checks"
          >
            <Sparkles size={14} />
            Clippy
          </button>

          <button
            class="imperial-btn"
            disabled={!workspaceRoot() || forgeRunning()}
            onClick={() => triggerForge("test")}
            data-tip="Trial (cargo test) — Execute unit & integration tests"
          >
            <FlaskConical size={14} />
            Test
          </button>

          <button
            class="imperial-btn"
            disabled={!workspaceRoot() || forgeRunning()}
            onClick={() => triggerForge("build")}
            data-tip="The Forge (cargo build) — Compile workspace artifacts"
          >
            <Hammer size={14} />
            Build
          </button>

          <Show
            when={!forgeRunning()}
            fallback={
              <button
                class="imperial-btn danger"
                onClick={stopForge}
                data-tip="Halt The Forge — Terminate active Cargo process"
              >
                <Square size={14} />
                Stop
              </button>
            }
          >
            <button
              class="imperial-btn primary"
              disabled={!workspaceRoot()}
              onClick={() => triggerForge("run")}
              data-tip="Ignite (cargo run) — Compile and execute the active binary"
            >
              <Play size={14} />
              Run
            </button>
          </Show>
        </div>
      </header>

      {/* Main 3-Column Sanctum Body */}
      <main class="sanctum-body">
        {/* Left Pillar Rail */}
        <nav class="pillar-rail" aria-label="Sanctum Pillars">
          <button
            class="pillar-tab active"
            data-tip="Scriptorium — File Codex & CodeMirror 6 Rust Editor"
          >
            <ScrollText size={20} />
          </button>
          <button
            class={`pillar-tab ${forgeTab() === "diagnostics" ? "active" : ""}`}
            onClick={() => setForgeTab("diagnostics")}
            data-tip="The Forge Diagnostics — Clickable compiler errors & warnings"
          >
            <AlertTriangle size={20} />
          </button>
          <button
            class={`pillar-tab ${forgeTab() === "terminal" ? "active" : ""}`}
            onClick={() => setForgeTab("terminal")}
            data-tip="The Forge PTY — Interactive PowerShell/Bash terminal"
          >
            <TerminalIcon size={20} />
          </button>
        </nav>

        {/* Codex File Explorer */}
        <aside class="sanctum-sidebar">
          <div class="panel-heading">
            <span>Codex</span>
            <span>{cargoInfo()?.packages[0] ?? "No Project"}</span>
          </div>
          <div class="codex-scroll">
            <Show
              when={tree().length > 0}
              fallback={
                <div class="codex-empty">
                  Open a Rust project folder using <strong>Open Sanctum</strong> to inspect files, edit code, and run Cargo.
                </div>
              }
            >
              <FileTree
                nodes={tree()}
                activePath={activeTabPath()}
                onSelectFile={handleSelectNode}
              />
            </Show>
          </div>
        </aside>

        {/* Center Scriptorium + Bottom Forge Split */}
        <div class="workspace-main">
          <section class="scriptorium-stage">
            <div class="editor-tabs">
              <For each={tabs()}>
                {(tab) => {
                  const isDirty = () => tab.content !== tab.savedContent;
                  return (
                    <div
                      class={`editor-tab ${activeTabPath() === tab.path ? "active" : ""}`}
                      onClick={() => setActiveTabPath(tab.path)}
                    >
                      <FileCode2 size={13} />
                      <span>{tab.name}</span>
                      <Show when={isDirty()}>
                        <span class="dirty-dot">•</span>
                      </Show>
                      <button
                        type="button"
                        class="tab-close"
                        onClick={(e) => closeTab(tab.path, e)}
                        title="Close tab"
                      >
                        <X size={12} />
                      </button>
                    </div>
                  );
                }}
              </For>
            </div>

            <Show
              when={activeTab()}
              fallback={
                <div class="scriptorium-empty">
                  <div class="ornate-welcome">
                    <h2>🏛️ The Scriptorium Awaits</h2>
                    <p>
                      Open any Rust workspace on disk to browse its Codex, edit
                      with CodeMirror 6, inspect Cargo diagnostics, and run an
                      interactive Forge terminal.
                    </p>
                    <button class="imperial-btn primary" onClick={handleOpenFolder}>
                      <FolderOpen size={15} />
                      Open Rust Workspace
                    </button>
                  </div>
                </div>
              }
            >
              {(tab) => (
                <CodeEditor
                  filePath={tab().path}
                  value={tab().content}
                  jumpTo={jumpTarget()}
                  onChange={updateActiveContent}
                  onSave={saveActiveTab}
                />
              )}
            </Show>
          </section>

          {/* The Forge Bottom Deck */}
          <section class="forge-deck">
            <div class="forge-bar">
              <div class="forge-tabs">
                <button
                  class={`forge-tab ${forgeTab() === "diagnostics" ? "active" : ""}`}
                  onClick={() => setForgeTab("diagnostics")}
                  data-tip="Structured compiler diagnostics — click any item to jump to source"
                >
                  <AlertTriangle size={13} />
                  Diagnostics ({diagnostics().length})
                </button>
                <button
                  class={`forge-tab ${forgeTab() === "output" ? "active" : ""}`}
                  onClick={() => setForgeTab("output")}
                  data-tip="Raw Cargo build & execution stdout/stderr stream"
                >
                  <Hammer size={13} />
                  Forge Output
                </button>
                <button
                  class={`forge-tab ${forgeTab() === "terminal" ? "active" : ""}`}
                  onClick={() => setForgeTab("terminal")}
                  data-tip="Interactive shell bound to your workspace directory"
                >
                  <TerminalIcon size={13} />
                  Terminal
                </button>
              </div>

              <Show when={forgeTab() === "terminal" && workspaceRoot()}>
                <div class="terminal-toolbar">
                  <span class="term-spec-badge">
                    xterm-256color • {ptySize().cols}×{ptySize().rows}
                  </span>
                  <button
                    class={`imperial-btn ${tuiCapture() ? "active-toggle" : ""}`}
                    onClick={() => setTuiCapture((v) => !v)}
                    data-tip="TUI Capture Mode — Forwards Tab, Ctrl+*, Alt+*, and F1-F12 directly to running TUI apps (ir edit, ir pmon, vim)"
                  >
                    TUI Capture: {tuiCapture() ? "ON" : "OFF"}
                  </button>
                  <button
                    class="imperial-btn"
                    onClick={() => setPtyClearNonce((n) => n + 1)}
                    data-tip="Clear terminal scrollback buffer"
                  >
                    Clear
                  </button>
                  <button
                    class="imperial-btn"
                    onClick={() => setPtyNonce((n) => n + 1)}
                    data-tip="Respawn interactive shell in workspace root"
                  >
                    <RotateCw size={12} />
                    Respawn
                  </button>
                </div>
              </Show>
            </div>

            <div class="forge-body">
              <Show when={forgeTab() === "diagnostics"}>
                <div class="diag-list">
                  <Show
                    when={diagnostics().length > 0}
                    fallback={
                      <div class="codex-empty">
                        No compiler diagnostics yet. Run <strong>Check</strong>,{" "}
                        <strong>Clippy</strong>, or <strong>Build</strong>.
                      </div>
                    }
                  >
                    <For each={diagnostics()}>
                      {(diag) => (
                        <button
                          type="button"
                          class="diag-item"
                          onClick={() => jumpToDiagnostic(diag)}
                        >
                          <div>
                            <span
                              class={`diag-level ${
                                diag.level === "error" ? "error" : "warning"
                              }`}
                            >
                              {diag.level}
                            </span>{" "}
                            <span>{diag.message}</span>
                          </div>
                          <Show when={diag.file}>
                            <span class="crest-subtitle">
                              {diag.file!.split(/[/\\]/).pop()}:{diag.line ?? 1}
                            </span>
                          </Show>
                        </button>
                      )}
                    </For>
                  </Show>
                </div>
              </Show>

              <Show when={forgeTab() === "output"}>
                <div class="forge-log">
                  <Show
                    when={logs().length > 0}
                    fallback={
                      <span class="crest-subtitle">
                        Forge output will stream here when you run Cargo.
                      </span>
                    }
                  >
                    <For each={logs()}>
                      {(line) => (
                        <div
                          class={
                            line.kind === "stderr"
                              ? "log-stderr"
                              : line.kind === "cmd"
                                ? "log-cmd"
                                : line.kind === "ok"
                                  ? "log-done-ok"
                                  : line.kind === "err"
                                    ? "log-done-err"
                                    : ""
                          }
                        >
                          {line.text}
                        </div>
                      )}
                    </For>
                  </Show>
                </div>
              </Show>

              <Show when={forgeTab() === "terminal"}>
                <Show
                  when={workspaceRoot()}
                  fallback={
                    <div class="codex-empty">
                      Open a workspace folder to launch an interactive Forge terminal.
                    </div>
                  }
                >
                  <TerminalPanel
                    cwd={workspaceRoot()}
                    respawnNonce={ptyNonce()}
                    clearNonce={ptyClearNonce()}
                    tuiCapture={tuiCapture()}
                    onSizeChange={(cols, rows) => setPtySize({ cols, rows })}
                  />
                </Show>
              </Show>
            </div>
          </section>
        </div>
      </main>

      {/* Bottom Status Bar */}
      <footer class="imperial-statusbar">
        <span class="status-pill">
          <ShieldCheck size={13} />
          {workspaceRoot()
            ? `Sanctum: ${workspaceRoot()}`
            : `Tauri v2 Monolith • Edition ${status().rust_edition}`}
        </span>
        <span>
          {forgeRunning() ? "⚒️ The Forge is burning..." : "SolidJS + CodeMirror 6 + xterm.js"}
        </span>
      </footer>
    </div>
  );
}

export default App;
