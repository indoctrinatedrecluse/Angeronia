import { createEffect, createSignal, For, onMount, Show } from "solid-js";
import { invoke } from "@tauri-apps/api/core";
import { openUrl } from "@tauri-apps/plugin-opener";
import {
  AlertTriangle,
  CheckCircle2,
  ExternalLink,
  Puzzle,
  RotateCw,
  ShieldAlert,
  Wrench,
} from "lucide-solid";

export interface ToolchainRequirement {
  id: string;
  name: string;
  kind: "binary" | "rustup_target" | "crate";
}

export interface ExtensionManifest {
  id: string;
  name: string;
  version: string;
  category: string;
  description: string;
  enabled: boolean;
  builtin: boolean;
  keybindings: string[];
  snippet_hooks: string[];
  requirements: ToolchainRequirement[];
}

export interface ScannedRequirement {
  extension_id: string;
  requirement_id: string;
  name: string;
  kind: "binary" | "rustup_target" | "crate";
  installed: boolean;
  resolved_path?: string | null;
  version_output?: string | null;
  download_url: string;
  is_specific_url: boolean;
}

export interface ExtensionConflict {
  id: string;
  kind: "keybinding" | "snippet_hook" | "crate_constraint";
  resource: string;
  extension_a: string;
  extension_b: string;
  resolved_winner?: string | null;
}

export interface ConflictResolution {
  conflict_id: string;
  winner_extension_id: string;
}

export interface PantheonStateReport {
  extensions: ExtensionManifest[];
  requirements: ScannedRequirement[];
  conflicts: ExtensionConflict[];
}

export interface FrameworkSnippet {
  extension_id: string;
  title: string;
  description: string;
  code: string;
}

export interface FrameworkInsight {
  framework: string;
  kind: string;
  label: string;
  line: number;
}

interface PantheonPanelProps {
  workspaceRoot: string;
  activeCode?: string;
  isRustFile?: boolean;
  onInsertSnippet?: (code: string) => void;
  onJumpToLine?: (line: number) => void;
  onReportUpdated?: (report: PantheonStateReport) => void;
}

export function PantheonPanel(props: PantheonPanelProps) {
  const [overrides, setOverrides] = createSignal<Record<string, boolean>>({});
  const [resolutions, setResolutions] = createSignal<ConflictResolution[]>([]);
  const [report, setReport] = createSignal<PantheonStateReport | null>(null);
  const [snippets, setSnippets] = createSignal<FrameworkSnippet[]>([]);
  const [insights, setInsights] = createSignal<FrameworkInsight[]>([]);
  const [scanning, setScanning] = createSignal(false);
  const [errorMsg, setErrorMsg] = createSignal<string | null>(null);

  const evaluate = async () => {
    setScanning(true);
    setErrorMsg(null);
    try {
      const res = await invoke<PantheonStateReport>("pantheon_evaluate", {
        workspaceRoot: props.workspaceRoot || null,
        enabledOverrides: overrides(),
        resolutions: resolutions(),
      });
      setReport(res);
      props.onReportUpdated?.(res);
    } catch (err) {
      setErrorMsg(String(err));
    } finally {
      setScanning(false);
    }
  };

  onMount(() => {
    evaluate();
    invoke<FrameworkSnippet[]>("pantheon_snippets")
      .then(setSnippets)
      .catch(() => {});
  });

  createEffect(() => {
    if (!props.isRustFile || !props.activeCode) {
      setInsights([]);
      return;
    }
    invoke<FrameworkInsight[]>("pantheon_analyze_source", {
      source: props.activeCode,
    })
      .then(setInsights)
      .catch(() => setInsights([]));
  });

  createEffect(() => {
    // Re-scan when workspace root changes
    void props.workspaceRoot;
    evaluate();
  });

  const toggleExtension = async (ext: ExtensionManifest) => {
    setOverrides((prev) => ({ ...prev, [ext.id]: !ext.enabled }));
    await evaluate();
  };

  const resolveConflict = async (conflictId: string, winnerId: string) => {
    setResolutions((prev) => [
      ...prev.filter((r) => r.conflict_id !== conflictId),
      { conflict_id: conflictId, winner_extension_id: winnerId },
    ]);
    await evaluate();
  };

  const missingCount = () =>
    report()?.requirements.filter((r) => !r.installed).length ?? 0;
  const unresolvedCount = () =>
    report()?.conflicts.filter((c) => !c.resolved_winner).length ?? 0;

  return (
    <div class="side-panel-stack">
      <div class="side-panel-toolbar">
        <span class="crest-subtitle">
          {report()?.extensions.filter((e) => e.enabled).length ?? 0} active •{" "}
          {missingCount()} missing • {unresolvedCount()} conflicts
        </span>
        <button
          type="button"
          class="imperial-btn"
          disabled={scanning()}
          onClick={evaluate}
          data-tip="Re-scan system PATH, rustup targets, and Cargo.toml for registered requirements"
        >
          <RotateCw size={12} />
          {scanning() ? "Scanning..." : "Scan"}
        </button>
      </div>

      <Show when={errorMsg()}>
        <div class="forum-banner error">{errorMsg()}</div>
      </Show>

      {/* Conflict Resolution Engine */}
      <Show when={(report()?.conflicts.length ?? 0) > 0}>
        <div class="ornate-card">
          <h3>
            <ShieldAlert size={13} /> Conflict Resolution Engine
          </h3>
          <div class="installed-list">
            <For each={report()?.conflicts ?? []}>
              {(c) => (
                <div class="conflict-card">
                  <div class="oracle-card-head">
                    <span class="diag-level warning">{c.kind}</span>
                    <strong>{c.resource}</strong>
                  </div>
                  <div class="badge-row">
                    <button
                      type="button"
                      class={`imperial-btn ${
                        c.resolved_winner === c.extension_a ? "active-toggle" : ""
                      }`}
                      onClick={() => resolveConflict(c.id, c.extension_a)}
                    >
                      Prefer {c.extension_a.replace("ext-", "")}
                    </button>
                    <button
                      type="button"
                      class={`imperial-btn ${
                        c.resolved_winner === c.extension_b ? "active-toggle" : ""
                      }`}
                      onClick={() => resolveConflict(c.id, c.extension_b)}
                    >
                      Prefer {c.extension_b.replace("ext-", "")}
                    </button>
                  </div>
                </div>
              )}
            </For>
          </div>
        </div>
      </Show>

      {/* Compiler & Toolchain Registration Scanner */}
      <div class="ornate-card">
        <h3>
          <Wrench size={13} /> Registered Toolchains &amp; Crates
        </h3>
        <div class="installed-list">
          <For each={report()?.requirements ?? []}>
            {(req) => (
              <div class="req-row">
                <div class="oracle-card-head">
                  <span class={req.installed ? "status-ok" : "status-err"}>
                    {req.installed ? (
                      <CheckCircle2 size={13} />
                    ) : (
                      <AlertTriangle size={13} />
                    )}
                    <strong>{req.name}</strong>
                  </span>
                  <span class="gold-badge">{req.kind}</span>
                </div>

                <Show
                  when={req.installed}
                  fallback={
                    <div class="req-missing-bar">
                      <span class="crest-subtitle">
                        Missing ({req.is_specific_url ? "Specific" : "Generic"} link)
                      </span>
                      <button
                        type="button"
                        class="imperial-btn primary"
                        onClick={() => openUrl(req.download_url).catch(() => {})}
                      >
                        <ExternalLink size={11} /> Download
                      </button>
                    </div>
                  }
                >
                  <div class="req-path" title={req.resolved_path ?? ""}>
                    {req.resolved_path}
                    {req.version_output ? ` • ${req.version_output}` : ""}
                  </div>
                </Show>
              </div>
            )}
          </For>
        </div>
      </div>

      {/* Active Framework Snippets & Insights */}
      <Show when={insights().length > 0}>
        <div class="ornate-card">
          <h3>✨ Framework Patterns Detected ({insights().length})</h3>
          <div class="installed-list">
            <For each={insights()}>
              {(ins) => (
                <button
                  type="button"
                  class="diag-item"
                  onClick={() => props.onJumpToLine?.(ins.line)}
                >
                  <span>
                    <span class="gold-badge">{ins.framework}</span> {ins.kind}:{" "}
                    <code>{ins.label}</code>
                  </span>
                  <span class="crest-subtitle">L{ins.line}</span>
                </button>
              )}
            </For>
          </div>
        </div>
      </Show>

      <Show when={snippets().length > 0}>
        <div class="ornate-card">
          <h3>📜 Framework Snippet Generators</h3>
          <div class="installed-list">
            <For each={snippets()}>
              {(snip) => {
                const enabledIds = () =>
                  new Set(
                    (report()?.extensions ?? [])
                      .filter((e) => e.enabled)
                      .map((e) => e.id)
                  );
                return (
                  <Show when={enabledIds().has(snip.extension_id)}>
                    <div class="ext-row">
                      <div class="oracle-card-head">
                        <strong>{snip.title}</strong>
                        <button
                          type="button"
                          class="imperial-btn"
                          onClick={() => props.onInsertSnippet?.(snip.code)}
                        >
                          Insert
                        </button>
                      </div>
                      <p>{snip.description}</p>
                    </div>
                  </Show>
                );
              }}
            </For>
          </div>
        </div>
      </Show>

      {/* Loaded Extensions */}
      <div class="ornate-card">
        <h3>
          <Puzzle size={13} /> Loaded Extensions
        </h3>
        <p>
          Built-in ecosystems plus custom{" "}
          <code>.angeronia/extensions/*.json</code> manifests.
        </p>
        <div class="installed-list">
          <For each={report()?.extensions ?? []}>
            {(ext) => (
              <div class="ext-row">
                <div class="oracle-card-head">
                  <div>
                    <strong>{ext.name}</strong>{" "}
                    <span class="gold-badge">{ext.category}</span>
                  </div>
                  <button
                    type="button"
                    class={`imperial-btn ${ext.enabled ? "active-toggle" : ""}`}
                    onClick={() => toggleExtension(ext)}
                  >
                    {ext.enabled ? "Enabled" : "Disabled"}
                  </button>
                </div>
                <p>{ext.description}</p>
              </div>
            )}
          </For>
        </div>
      </div>
    </div>
  );
}
