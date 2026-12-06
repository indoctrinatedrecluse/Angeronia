import { createEffect, createSignal, For, Show } from "solid-js";
import { invoke } from "@tauri-apps/api/core";
import { ShieldAlert, Sparkles, Gauge, Maximize2 } from "lucide-solid";

interface RustTraitImplItem {
  kind: string;
  label: string;
  line: number;
}

interface UnsafeAuditItem {
  kind: string;
  snippet: string;
  line: number;
}

interface RustStructureReport {
  traits_and_impls: RustTraitImplItem[];
  unsafe_items: UnsafeAuditItem[];
}

interface ToolCommandReport {
  available: boolean;
  success: boolean;
  output: string;
}

interface RustToolsPanelProps {
  workspaceRoot: string;
  activeCode: string;
  isRustFile: boolean;
  onJumpToLine: (line: number) => void;
}

export function RustToolsPanel(props: RustToolsPanelProps) {
  const [structure, setStructure] = createSignal<RustStructureReport | null>(null);
  const [expandItem, setExpandItem] = createSignal("");
  const [toolOut, setToolOut] = createSignal<ToolCommandReport | null>(null);
  const [toolTitle, setToolTitle] = createSignal("");
  const [running, setRunning] = createSignal(false);

  createEffect(() => {
    if (!props.isRustFile || !props.activeCode) {
      setStructure(null);
      return;
    }
    invoke<RustStructureReport>("rust_analyze_structure", {
      source: props.activeCode,
    })
      .then(setStructure)
      .catch(() => setStructure(null));
  });

  const runTool = async (title: string, cmd: string, extra?: Record<string, unknown>) => {
    if (!props.workspaceRoot) return;
    setRunning(true);
    setToolTitle(title);
    try {
      const res = await invoke<ToolCommandReport>(cmd, {
        root: props.workspaceRoot,
        ...(extra ?? {}),
      });
      setToolOut(res);
    } catch (e) {
      setToolOut({ available: false, success: false, output: String(e) });
    } finally {
      setRunning(false);
    }
  };

  return (
    <div class="side-panel-stack">
      <div class="ornate-card">
        <h3>🔬 Deep Rust Tooling</h3>
        <div class="forum-add-source">
          <input
            class="imperial-input"
            value={expandItem()}
            onInput={(e) => setExpandItem(e.currentTarget.value)}
            placeholder="Optional item path for cargo expand..."
          />
          <div class="badge-row">
            <button
              type="button"
              class="imperial-btn"
              disabled={!props.workspaceRoot || running()}
              onClick={() =>
                runTool("cargo expand", "rust_cargo_expand", {
                  itemPath: expandItem() || null,
                })
              }
            >
              <Maximize2 size={12} /> Expand
            </button>
            <button
              type="button"
              class="imperial-btn"
              disabled={!props.workspaceRoot || running()}
              onClick={() => runTool("cargo audit", "rust_cargo_audit")}
            >
              <ShieldAlert size={12} /> Audit
            </button>
            <button
              type="button"
              class="imperial-btn"
              disabled={!props.workspaceRoot || running()}
              onClick={() => runTool("cargo bench", "rust_cargo_bench")}
            >
              <Gauge size={12} /> Bench
            </button>
          </div>
        </div>
      </div>

      <Show when={toolOut()}>
        {(out) => (
          <div class="ornate-card">
            <h3>
              <Sparkles size={12} /> {toolTitle()}
            </h3>
            <pre class={out().success ? "oracle-stdout" : "oracle-stderr"}>
              {out().output}
            </pre>
          </div>
        )}
      </Show>

      <Show when={structure()}>
        {(st) => (
          <>
            <div class="ornate-card">
              <h3>🧬 Traits &amp; Impls ({st().traits_and_impls.length})</h3>
              <div class="installed-list">
                <For each={st().traits_and_impls}>
                  {(item) => (
                    <button
                      type="button"
                      class="diag-item"
                      onClick={() => props.onJumpToLine(item.line)}
                    >
                      <span>
                        <span class="gold-badge">{item.kind}</span> {item.label}
                      </span>
                      <span class="crest-subtitle">L{item.line}</span>
                    </button>
                  )}
                </For>
              </div>
            </div>

            <div class="ornate-card">
              <h3>⚠️ Unsafe Audit ({st().unsafe_items.length})</h3>
              <div class="installed-list">
                <For each={st().unsafe_items}>
                  {(u) => (
                    <button
                      type="button"
                      class="diag-item"
                      onClick={() => props.onJumpToLine(u.line)}
                    >
                      <span>
                        <span class="diag-level warning">{u.kind}</span>{" "}
                        <code>{u.snippet}</code>
                      </span>
                      <span class="crest-subtitle">L{u.line}</span>
                    </button>
                  )}
                </For>
              </div>
            </div>
          </>
        )}
      </Show>
    </div>
  );
}
