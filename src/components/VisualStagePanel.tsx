import { createEffect, createSignal, For, Show } from "solid-js";
import { invoke } from "@tauri-apps/api/core";
import { Activity, Cpu, GitFork, Layers, Network } from "lucide-solid";

interface OutlineSymbol {
  kind: string;
  name: string;
  visibility: string;
  is_async: boolean;
  is_unsafe: boolean;
  line: number;
  depth: number;
}

interface CallGraphNode {
  id: string;
  label: string;
  line: number;
  is_unsafe: boolean;
  is_async: boolean;
  has_mut_borrow: boolean;
}

interface CallGraphEdge {
  from: string;
  to: string;
  kind: string;
}

interface CallOwnershipGraph {
  nodes: CallGraphNode[];
  edges: CallGraphEdge[];
}

interface StructFieldLayout {
  name: string;
  ty: string;
  offset: number;
  size: number;
  align: number;
  padding_before: number;
}

interface StructLayoutReport {
  name: string;
  repr: string;
  total_size: number;
  align: number;
  tail_padding: number;
  fields: StructFieldLayout[];
}

interface ModuleGraph {
  modules: string[];
  edges: { from: string; to: string }[];
}

interface VisualStagePanelProps {
  workspaceRoot: string;
  activePath: string;
  activeCode: string;
  diagCount: number;
  errorCount: number;
  onJumpToLine: (line: number) => void;
}

type VisualTab = "outline" | "callgraph" | "memmap" | "modules" | "hud";

export function VisualStagePanel(props: VisualStagePanelProps) {
  const [tab, setTab] = createSignal<VisualTab>("outline");
  const [outline, setOutline] = createSignal<OutlineSymbol[]>([]);
  const [callGraph, setCallGraph] = createSignal<CallOwnershipGraph | null>(null);
  const [layouts, setLayouts] = createSignal<StructLayoutReport[]>([]);
  const [modGraph, setModGraph] = createSignal<ModuleGraph | null>(null);

  createEffect(() => {
    const code = props.activeCode;
    const isRs = props.activePath.endsWith(".rs");
    if (!isRs || !code) {
      setOutline([]);
      setCallGraph(null);
      setLayouts([]);
      return;
    }
    const cur = tab();
    if (cur === "outline") {
      invoke<OutlineSymbol[]>("rust_outline", { source: code })
        .then(setOutline)
        .catch(() => setOutline([]));
    } else if (cur === "callgraph") {
      invoke<CallOwnershipGraph>("rust_call_graph", { source: code })
        .then(setCallGraph)
        .catch(() => setCallGraph(null));
    } else if (cur === "memmap") {
      invoke<StructLayoutReport[]>("domain_repr_c_layout", { source: code })
        .then(setLayouts)
        .catch(() => setLayouts([]));
    }
  });

  createEffect(() => {
    if (tab() === "modules" && props.workspaceRoot) {
      invoke<ModuleGraph>("rust_module_graph", { root: props.workspaceRoot })
        .then(setModGraph)
        .catch(() => setModGraph(null));
    }
  });

  const callLayoutPositions = (nodes: CallGraphNode[]) => {
    const map = new Map<string, { x: number; y: number }>();
    const cols = 2;
    nodes.slice(0, 16).forEach((n, idx) => {
      const col = idx % cols;
      const row = Math.floor(idx / cols);
      map.set(n.id, { x: 24 + col * 155, y: 24 + row * 48 });
    });
    return map;
  };

  return (
    <div class="visual-stage-root">
      <div class="visual-stage-bar">
        <span class="visual-stage-title">👁️ Visual Stage</span>
        <div class="studio-subtabs">
          <button type="button" class={tab() === "outline" ? "active" : ""} onClick={() => setTab("outline")}>
            <Layers size={10} /> Outline
          </button>
          <button type="button" class={tab() === "callgraph" ? "active" : ""} onClick={() => setTab("callgraph")}>
            <GitFork size={10} /> Call/Own
          </button>
          <button type="button" class={tab() === "memmap" ? "active" : ""} onClick={() => setTab("memmap")}>
            <Cpu size={10} /> Memory
          </button>
          <button type="button" class={tab() === "modules" ? "active" : ""} onClick={() => setTab("modules")}>
            <Network size={10} /> Modules
          </button>
          <button type="button" class={tab() === "hud" ? "active" : ""} onClick={() => setTab("hud")}>
            <Activity size={10} /> HUD
          </button>
        </div>
      </div>

      <div class="visual-stage-body">
        <Show when={tab() === "outline"}>
          <Show
            when={outline().length > 0}
            fallback={<p class="muted">Open a `.rs` file to view live AST symbol outline.</p>}
          >
            <div class="installed-list">
              <For each={outline()}>
                {(sym) => (
                  <button
                    type="button"
                    class="diag-item"
                    style={{ "padding-left": `${8 + sym.depth * 12}px` }}
                    onClick={() => props.onJumpToLine(sym.line)}
                  >
                    <span>
                      <span class="gold-badge">{sym.kind}</span>{" "}
                      {sym.visibility !== "priv" && (
                        <span class="tag">{sym.visibility}</span>
                      )}{" "}
                      {sym.is_async && <span class="tag">async</span>}{" "}
                      {sym.is_unsafe && <span class="diag-level warning">unsafe</span>}{" "}
                      <code>{sym.name}</code>
                    </span>
                    <span class="crest-subtitle">L{sym.line}</span>
                  </button>
                )}
              </For>
            </div>
          </Show>
        </Show>

        <Show when={tab() === "callgraph"}>
          <Show
            when={callGraph() && callGraph()!.nodes.length > 0}
            fallback={<p class="muted">Open a `.rs` file with functions to render Call &amp; Ownership SVG.</p>}
          >
            {(() => {
              const g = callGraph()!;
              const pos = callLayoutPositions(g.nodes);
              const rows = Math.ceil(Math.min(g.nodes.length, 16) / 2);
              const h = Math.max(120, rows * 48 + 32);
              return (
                <svg class="visual-svg" viewBox={`0 0 340 ${h}`} width="100%" height={h}>
                  <For each={g.edges}>
                    {(e) => {
                      const a = pos.get(e.from);
                      const b = pos.get(e.to);
                      if (!a || !b) return null;
                      const stroke =
                        e.kind === "mut_borrow"
                          ? "#f472b6"
                          : e.kind === "borrow"
                            ? "#38bdf8"
                            : "#e5b84b";
                      return (
                        <line
                          x1={a.x + 60}
                          y1={a.y + 14}
                          x2={b.x + 60}
                          y2={b.y + 14}
                          stroke={stroke}
                          stroke-width="1.5"
                          stroke-opacity="0.7"
                        />
                      );
                    }}
                  </For>
                  <For each={g.nodes.slice(0, 16)}>
                    {(n) => {
                      const p = pos.get(n.id)!;
                      return (
                        <g
                          style={{ cursor: "pointer" }}
                          onClick={() => props.onJumpToLine(n.line)}
                        >
                          <rect
                            x={p.x}
                            y={p.y}
                            width="124"
                            height="26"
                            rx="6"
                            fill={n.is_unsafe ? "rgba(153,27,27,0.75)" : "rgba(32,18,56,0.9)"}
                            stroke={n.has_mut_borrow ? "#f472b6" : "#e5b84b"}
                            stroke-width="1.2"
                          />
                          <text x={p.x + 8} y={p.y + 17} fill="#f3ead8" font-size="10.5">
                            {n.label.slice(0, 16)}
                          </text>
                        </g>
                      );
                    }}
                  </For>
                </svg>
              );
            })()}
          </Show>
        </Show>

        <Show when={tab() === "memmap"}>
          <Show
            when={layouts().length > 0}
            fallback={<p class="muted">Open a `.rs` file with structs to view visual byte memory maps.</p>}
          >
            <For each={layouts()}>
              {(st) => (
                <div class="struct-layout-card">
                  <div class="badge-row" style={{ "justify-content": "space-between", margin: "0 0 6px" }}>
                    <strong>{st.name}</strong>
                    <span class="gold-badge">{st.total_size}B (align {st.align})</span>
                  </div>
                  <div class="memmap-bar">
                    <For each={st.fields}>
                      {(f) => (
                        <>
                          <Show when={f.padding_before > 0}>
                            <div
                              class="memmap-pad"
                              style={{ flex: f.padding_before }}
                              title={`Padding: ${f.padding_before}B`}
                            />
                          </Show>
                          <div
                            class="memmap-field"
                            style={{ flex: Math.max(1, f.size) }}
                            title={`${f.name}: ${f.ty} (${f.size}B @ +${f.offset})`}
                          >
                            {f.name} ({f.size}B)
                          </div>
                        </>
                      )}
                    </For>
                    <Show when={st.tail_padding > 0}>
                      <div
                        class="memmap-pad"
                        style={{ flex: st.tail_padding }}
                        title={`Tail padding: ${st.tail_padding}B`}
                      />
                    </Show>
                  </div>
                </div>
              )}
            </For>
          </Show>
        </Show>

        <Show when={tab() === "modules"}>
          <Show
            when={modGraph() && modGraph()!.modules.length > 0}
            fallback={<p class="muted">Open a Rust workspace to visualize module &amp; `use crate::` links.</p>}
          >
            <div class="installed-list">
              <For each={modGraph()!.edges}>
                {(e) => (
                  <div class="diag-item" style={{ "font-size": "11.5px" }}>
                    <span>
                      <code>{e.from}</code> → <code>{e.to}</code>
                    </span>
                    <span class="gold-badge">use</span>
                  </div>
                )}
              </For>
              <Show when={modGraph()!.edges.length === 0}>
                <p class="muted">Modules detected: {modGraph()!.modules.join(", ")}</p>
              </Show>
            </div>
          </Show>
        </Show>

        <Show when={tab() === "hud"}>
          <div class="hud-grid">
            <div class="hud-metric">
              <span class="hud-val">{props.diagCount}</span>
              <span class="hud-lbl">Diagnostics</span>
            </div>
            <div class="hud-metric">
              <span class="hud-val" style={{ color: props.errorCount > 0 ? "#f87171" : "#4ade80" }}>
                {props.errorCount}
              </span>
              <span class="hud-lbl">Errors</span>
            </div>
            <div class="hud-metric">
              <span class="hud-val">{props.activeCode.split("\n").length}</span>
              <span class="hud-lbl">Active Lines</span>
            </div>
          </div>
        </Show>
      </div>
    </div>
  );
}
