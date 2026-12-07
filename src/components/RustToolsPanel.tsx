import { createEffect, createSignal, For, Show } from "solid-js";
import { invoke } from "@tauri-apps/api/core";
import {
  Activity,
  Cpu,
  Flame,
  Gauge,
  HelpCircle,
  Maximize2,
  PackageMinus,
  Scale,
  ShieldAlert,
  Sparkles,
  TestTube2,
} from "lucide-solid";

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

interface BorrowExplanation {
  error_code?: string;
  category: string;
  guidance: string;
  rustc_explain: string;
}

interface UnusedDepsReport {
  available: boolean;
  success: boolean;
  method: string;
  unused: string[];
  used: string[];
  output: string;
}

interface FileCoverage {
  file: string;
  percent: number;
  covered_lines: number[];
  uncovered_lines: number[];
}

interface CoverageReport {
  available: boolean;
  success: boolean;
  total_percent: number;
  files: FileCoverage[];
  output: string;
}

interface FlamegraphReport {
  available: boolean;
  success: boolean;
  svg_path?: string;
  svg_content?: string;
  output: string;
}

interface RustToolsPanelProps {
  workspaceRoot: string;
  activeCode: string;
  isRustFile: boolean;
  onJumpToLine: (line: number) => void;
  onCoverageMapChange?: (
    map: Record<string, { covered: number[]; uncovered: number[] }>,
  ) => void;
}

type CrucibleTab = "structure" | "ir" | "deps" | "quality";

export function RustToolsPanel(props: RustToolsPanelProps) {
  const [tab, setTab] = createSignal<CrucibleTab>("structure");
  const [structure, setStructure] = createSignal<RustStructureReport | null>(null);
  const [expandItem, setExpandItem] = createSignal("");
  const [toolOut, setToolOut] = createSignal<ToolCommandReport | null>(null);
  const [toolTitle, setToolTitle] = createSignal("");
  const [running, setRunning] = createSignal(false);

  // Crucible IR & Explain state
  const [irKind, setIrKind] = createSignal<"asm" | "mir" | "llvm-ir">("mir");
  const [irSymbol, setIrSymbol] = createSignal("");
  const [errorCode, setErrorCode] = createSignal("E0382");
  const [borrowMsg, setBorrowMsg] = createSignal("");
  const [borrowExplain, setBorrowExplain] = createSignal<BorrowExplanation | null>(null);

  // Unused deps & coverage & flamegraph state
  const [unusedReport, setUnusedReport] = createSignal<UnusedDepsReport | null>(null);
  const [covReport, setCovReport] = createSignal<CoverageReport | null>(null);
  const [fuzzTarget, setFuzzTarget] = createSignal("");
  const [flameTarget, setFlameTarget] = createSignal("");
  const [flameReport, setFlameReport] = createSignal<FlamegraphReport | null>(null);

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

  const runEmitIr = async () => {
    if (!props.activeCode.trim()) {
      setToolTitle(`rustc --emit=${irKind()}`);
      setToolOut({
        available: true,
        success: false,
        output: "Open a Rust file in the editor to emit ASM / MIR / LLVM-IR.",
      });
      return;
    }
    setRunning(true);
    setToolTitle(`Crucible IR (${irKind().toUpperCase()})`);
    try {
      const res = await invoke<ToolCommandReport>("rust_emit_ir", {
        root: props.workspaceRoot || null,
        source: props.activeCode,
        symbol: irSymbol().trim() || null,
        kind: irKind(),
      });
      setToolOut(res);
    } catch (e) {
      setToolOut({ available: false, success: false, output: String(e) });
    } finally {
      setRunning(false);
    }
  };

  const runExplain = async () => {
    setRunning(true);
    setToolTitle(`rustc --explain ${errorCode()}`);
    try {
      const res = await invoke<ToolCommandReport>("rust_explain_error", {
        code: errorCode(),
      });
      setToolOut(res);
    } catch (e) {
      setToolOut({ available: false, success: false, output: String(e) });
    } finally {
      setRunning(false);
    }
  };

  const runBorrowAnalyze = async () => {
    if (!borrowMsg().trim()) return;
    setRunning(true);
    try {
      const res = await invoke<BorrowExplanation>("rust_analyze_borrow", {
        message: borrowMsg(),
      });
      setBorrowExplain(res);
    } catch (e) {
      setToolTitle("Borrow Analyzer");
      setToolOut({ available: false, success: false, output: String(e) });
    } finally {
      setRunning(false);
    }
  };

  const runUnusedScan = async () => {
    if (!props.workspaceRoot) return;
    setRunning(true);
    try {
      const res = await invoke<UnusedDepsReport>("rust_scan_unused_deps", {
        root: props.workspaceRoot,
      });
      setUnusedReport(res);
    } catch (e) {
      setToolTitle("Unused Deps");
      setToolOut({ available: false, success: false, output: String(e) });
    } finally {
      setRunning(false);
    }
  };

  const runCoverage = async () => {
    if (!props.workspaceRoot) return;
    setRunning(true);
    try {
      const res = await invoke<CoverageReport>("rust_cargo_llvm_cov", {
        root: props.workspaceRoot,
      });
      setCovReport(res);
      if (props.onCoverageMapChange) {
        const map: Record<string, { covered: number[]; uncovered: number[] }> = {};
        for (const f of res.files) {
          map[f.file.replace(/\\/g, "/").toLowerCase()] = {
            covered: f.covered_lines,
            uncovered: f.uncovered_lines,
          };
        }
        props.onCoverageMapChange(map);
      }
    } catch (e) {
      setToolTitle("cargo llvm-cov");
      setToolOut({ available: false, success: false, output: String(e) });
    } finally {
      setRunning(false);
    }
  };

  const runFlamegraph = async () => {
    if (!props.workspaceRoot) return;
    setRunning(true);
    try {
      const res = await invoke<FlamegraphReport>("rust_flamegraph", {
        root: props.workspaceRoot,
        binTarget: flameTarget().trim() || null,
      });
      setFlameReport(res);
    } catch (e) {
      setToolTitle("cargo flamegraph");
      setToolOut({ available: false, success: false, output: String(e) });
    } finally {
      setRunning(false);
    }
  };

  return (
    <div class="side-panel-stack">
      <div class="studio-subtabs">
        <button
          type="button"
          class={tab() === "structure" ? "active" : ""}
          onClick={() => setTab("structure")}
        >
          Structure
        </button>
        <button
          type="button"
          class={tab() === "ir" ? "active" : ""}
          onClick={() => setTab("ir")}
        >
          IR &amp; Explain
        </button>
        <button
          type="button"
          class={tab() === "deps" ? "active" : ""}
          onClick={() => setTab("deps")}
        >
          Bloat &amp; Deps
        </button>
        <button
          type="button"
          class={tab() === "quality" ? "active" : ""}
          onClick={() => setTab("quality")}
        >
          Cov &amp; Flame
        </button>
      </div>

      <Show when={tab() === "structure"}>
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
      </Show>

      <Show when={tab() === "ir"}>
        <div class="ornate-card">
          <h3>
            <Cpu size={13} /> Crucible IR Inspector
          </h3>
          <div class="badge-row" style={{ "margin-bottom": "8px" }}>
            <button
              type="button"
              class={`imperial-btn ${irKind() === "mir" ? "primary" : ""}`}
              onClick={() => setIrKind("mir")}
            >
              MIR
            </button>
            <button
              type="button"
              class={`imperial-btn ${irKind() === "llvm-ir" ? "primary" : ""}`}
              onClick={() => setIrKind("llvm-ir")}
            >
              LLVM-IR
            </button>
            <button
              type="button"
              class={`imperial-btn ${irKind() === "asm" ? "primary" : ""}`}
              onClick={() => setIrKind("asm")}
            >
              Assembly
            </button>
          </div>
          <div class="forum-add-source">
            <input
              class="imperial-input"
              value={irSymbol()}
              onInput={(e) => setIrSymbol(e.currentTarget.value)}
              placeholder="Optional function symbol for cargo-asm..."
            />
            <button
              type="button"
              class="imperial-btn primary"
              disabled={running()}
              onClick={runEmitIr}
            >
              Emit {irKind().toUpperCase()}
            </button>
          </div>
        </div>

        <div class="ornate-card">
          <h3>
            <HelpCircle size={13} /> Compiler Error &amp; Borrow Explainer
          </h3>
          <div class="forum-add-source" style={{ "margin-bottom": "8px" }}>
            <div style={{ display: "flex", gap: "6px" }}>
              <input
                class="imperial-input"
                value={errorCode()}
                onInput={(e) => setErrorCode(e.currentTarget.value)}
                placeholder="E0382"
              />
              <button
                type="button"
                class="imperial-btn"
                disabled={running()}
                onClick={runExplain}
              >
                Explain
              </button>
            </div>
            <textarea
              class="imperial-input"
              rows={3}
              value={borrowMsg()}
              onInput={(e) => setBorrowMsg(e.currentTarget.value)}
              placeholder="Paste a borrow-checker / lifetime error to analyze..."
            />
            <button
              type="button"
              class="imperial-btn"
              disabled={running() || !borrowMsg().trim()}
              onClick={runBorrowAnalyze}
            >
              Analyze Borrow Diagnostic
            </button>
          </div>
          <Show when={borrowExplain()}>
            {(bx) => (
              <div class="borrow-explain-box">
                <div class="gold-badge">{bx().category}</div>
                <p style={{ "font-size": "12px", margin: "6px 0" }}>{bx().guidance}</p>
                <Show when={bx().rustc_explain}>
                  <pre class="oracle-stdout">{bx().rustc_explain}</pre>
                </Show>
              </div>
            )}
          </Show>
        </div>
      </Show>

      <Show when={tab() === "deps"}>
        <div class="ornate-card">
          <h3>
            <PackageMinus size={13} /> Binary Bloat, Unused Deps &amp; SemVer
          </h3>
          <div class="badge-row">
            <button
              type="button"
              class="imperial-btn"
              disabled={!props.workspaceRoot || running()}
              onClick={() => runTool("cargo bloat --crates", "rust_cargo_bloat")}
            >
              Bloat
            </button>
            <button
              type="button"
              class="imperial-btn"
              disabled={!props.workspaceRoot || running()}
              onClick={runUnusedScan}
            >
              Unused Deps
            </button>
            <button
              type="button"
              class="imperial-btn"
              disabled={!props.workspaceRoot || running()}
              onClick={() =>
                runTool("cargo semver-checks", "rust_cargo_semver_checks")
              }
            >
              <Scale size={12} /> SemVer
            </button>
          </div>
        </div>

        <Show when={unusedReport()}>
          {(rep) => (
            <div class="ornate-card">
              <h3>Dependency Scan ({rep().method})</h3>
              <pre class={rep().success ? "oracle-stdout" : "oracle-stderr"}>
                {rep().output}
              </pre>
            </div>
          )}
        </Show>
      </Show>

      <Show when={tab() === "quality"}>
        <div class="ornate-card">
          <h3>
            <Activity size={13} /> Coverage (LLVM-Cov)
          </h3>
          <button
            type="button"
            class="imperial-btn primary"
            disabled={!props.workspaceRoot || running()}
            onClick={runCoverage}
          >
            Run Coverage &amp; Sync Gutters
          </button>
          <Show when={covReport()}>
            {(cov) => (
              <div style={{ "margin-top": "8px" }}>
                <p class="muted" style={{ "font-size": "12px" }}>
                  {cov().output}
                </p>
                <div class="installed-list">
                  <For each={cov().files.slice(0, 20)}>
                    {(f) => (
                      <div class="diag-item">
                        <span style={{ "font-size": "11px" }}>
                          {f.file.split(/[/\\]/).pop()}
                        </span>
                        <span class="gold-badge">{f.percent.toFixed(1)}%</span>
                      </div>
                    )}
                  </For>
                </div>
              </div>
            )}
          </Show>
        </div>

        <div class="ornate-card">
          <h3>
            <TestTube2 size={13} /> Snapshot (Insta) &amp; Fuzzing
          </h3>
          <div class="badge-row" style={{ "margin-bottom": "8px" }}>
            <button
              type="button"
              class="imperial-btn"
              disabled={!props.workspaceRoot || running()}
              onClick={() =>
                runTool("cargo insta test", "rust_insta_or_fuzz", {
                  mode: "insta",
                  target: null,
                })
              }
            >
              Insta Test
            </button>
            <button
              type="button"
              class="imperial-btn"
              disabled={!props.workspaceRoot || running()}
              onClick={() =>
                runTool("cargo insta accept", "rust_insta_or_fuzz", {
                  mode: "insta-accept",
                  target: null,
                })
              }
            >
              Accept
            </button>
            <button
              type="button"
              class="imperial-btn"
              disabled={!props.workspaceRoot || running()}
              onClick={() =>
                runTool("cargo insta reject", "rust_insta_or_fuzz", {
                  mode: "insta-reject",
                  target: null,
                })
              }
            >
              Reject
            </button>
          </div>
          <div style={{ display: "flex", gap: "6px" }}>
            <input
              class="imperial-input"
              value={fuzzTarget()}
              onInput={(e) => setFuzzTarget(e.currentTarget.value)}
              placeholder="Fuzz target (blank = list)"
            />
            <button
              type="button"
              class="imperial-btn"
              disabled={!props.workspaceRoot || running()}
              onClick={() =>
                runTool("cargo fuzz", "rust_insta_or_fuzz", {
                  mode: "fuzz",
                  target: fuzzTarget().trim() || null,
                })
              }
            >
              Fuzz
            </button>
          </div>
        </div>

        <div class="ornate-card">
          <h3>
            <Flame size={13} /> Flamegraph Profiler
          </h3>
          <div style={{ display: "flex", gap: "6px" }}>
            <input
              class="imperial-input"
              value={flameTarget()}
              onInput={(e) => setFlameTarget(e.currentTarget.value)}
              placeholder="Optional --bin target"
            />
            <button
              type="button"
              class="imperial-btn"
              disabled={!props.workspaceRoot || running()}
              onClick={runFlamegraph}
            >
              Profile
            </button>
          </div>
          <Show when={flameReport()}>
            {(fg) => (
              <div style={{ "margin-top": "8px" }}>
                <Show
                  when={fg().svg_content}
                  fallback={
                    <pre class={fg().success ? "oracle-stdout" : "oracle-stderr"}>
                      {fg().output}
                    </pre>
                  }
                >
                  {(svg) => (
                    <iframe
                      title="Flamegraph"
                      sandbox=""
                      srcdoc={svg()}
                      style={{
                        width: "100%",
                        height: "240px",
                        border: "1px solid rgba(229,184,75,0.3)",
                        "border-radius": "8px",
                        background: "#fff",
                      }}
                    />
                  )}
                </Show>
              </div>
            )}
          </Show>
        </div>
      </Show>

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
    </div>
  );
}
