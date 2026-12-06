import { createSignal, For, Show } from "solid-js";
import {
  Play,
  Sparkles,
  Clock,
  AlertCircle,
  CheckCircle2,
  ChevronDown,
  ChevronRight,
} from "lucide-solid";

export interface OracleSnippet {
  id: string;
  name: string;
  kind: "main" | "test" | "function";
  start_line: number;
  end_line: number;
  has_params: boolean;
  is_async: boolean;
  code: string;
}

export interface OracleDiagnostic {
  level: string;
  message: string;
  line?: number;
  column?: number;
}

export interface OracleRunResult {
  snippet_id: string;
  success: boolean;
  timed_out: boolean;
  stdout: string;
  stderr: string;
  visual_html?: string | null;
  wasm_base64?: string | null;
  diagnostics: OracleDiagnostic[];
  duration_ms: number;
}

interface OraclePanelProps {
  snippets: OracleSnippet[];
  results: Record<string, OracleRunResult>;
  runningId: string | null;
  autoRunOnSave: boolean;
  onToggleAutoRun: () => void;
  onRunSnippet: (snippet: OracleSnippet) => void;
  onJumpToLine: (line: number, column?: number) => void;
}

export function OraclePanel(props: OraclePanelProps) {
  const [selectedId, setSelectedId] = createSignal<string | null>(null);
  const [helpersOpen, setHelpersOpen] = createSignal(true);

  const entryPoints = () =>
    props.snippets.filter((s) => s.kind === "main" || s.kind === "test");
  const helpers = () => props.snippets.filter((s) => s.kind === "function");

  const activeResult = (): { snippet: OracleSnippet; result: OracleRunResult } | null => {
    const id = selectedId();
    if (id) {
      const s = props.snippets.find((x) => x.id === id);
      const r = props.results[id];
      if (s && r) return { snippet: s, result: r };
    }
    for (const s of props.snippets) {
      if (props.results[s.id]) {
        return { snippet: s, result: props.results[s.id] };
      }
    }
    return null;
  };

  const invoke = (snippet: OracleSnippet) => {
    setSelectedId(snippet.id);
    props.onRunSnippet(snippet);
  };

  const renderRow = (snippet: OracleSnippet) => {
    const res = () => props.results[snippet.id];
    const isRunning = () => props.runningId === snippet.id;
    const isSelected = () => activeResult()?.snippet.id === snippet.id;

    return (
      <div class={`oracle-row ${isSelected() ? "selected" : ""}`}>
        <button
          type="button"
          class="oracle-row-main"
          onClick={() => {
            setSelectedId(snippet.id);
            props.onJumpToLine(snippet.start_line);
          }}
          title={`Jump to ${snippet.name} (L${snippet.start_line}-${snippet.end_line})`}
        >
          <span class={`oracle-pill ${snippet.kind}`}>
            {snippet.kind === "main"
              ? "MAIN"
              : snippet.kind === "test"
                ? "TEST"
                : "FN"}
          </span>
          <span class="oracle-row-name">{snippet.name}()</span>
          <span class="oracle-row-lines">L{snippet.start_line}</span>
        </button>

        <div class="oracle-row-actions">
          <Show when={res()}>
            {(r) => (
              <span class={r().success ? "status-ok" : "status-err"}>
                {r().success ? (
                  <CheckCircle2 size={13} />
                ) : (
                  <AlertCircle size={13} />
                )}
              </span>
            )}
          </Show>
          <button
            type="button"
            class="oracle-run-btn"
            disabled={isRunning()}
            onClick={() => invoke(snippet)}
            title="Compile & Run snippet"
          >
            <Play size={11} />
            {isRunning() ? "..." : "Run"}
          </button>
        </div>
      </div>
    );
  };

  return (
    <div class="side-panel-stack">
      <div class="side-panel-toolbar">
        <span class="crest-subtitle">
          {props.snippets.length} snippet{props.snippets.length === 1 ? "" : "s"}
        </span>
        <button
          type="button"
          class={`imperial-btn ${props.autoRunOnSave ? "active-toggle" : ""}`}
          onClick={props.onToggleAutoRun}
          data-tip="Automatically re-run primary snippet on Save (Ctrl+S)"
        >
          <Sparkles size={12} />
          Auto-Run: {props.autoRunOnSave ? "ON" : "OFF"}
        </button>
      </div>

      <Show
        when={props.snippets.length > 0}
        fallback={
          <div class="ornate-card">
            <h3>🔮 No Contained Snippets</h3>
            <p>
              Open a <code>.rs</code> file with <code>fn main()</code>,{" "}
              <code>#[test]</code>, or top-level functions.
            </p>
          </div>
        }
      >
        <Show when={entryPoints().length > 0}>
          <div class="ornate-card oracle-section-card">
            <div class="oracle-section-title">⚡ Entry Points &amp; Tests</div>
            <div class="oracle-list">
              <For each={entryPoints()}>{renderRow}</For>
            </div>
          </div>
        </Show>

        <Show when={helpers().length > 0}>
          <div class="ornate-card oracle-section-card">
            <button
              type="button"
              class="oracle-collapse-head"
              onClick={() => setHelpersOpen((v) => !v)}
            >
              <span>
                {helpersOpen() ? (
                  <ChevronDown size={13} />
                ) : (
                  <ChevronRight size={13} />
                )}{" "}
                Helper Functions ({helpers().length})
              </span>
            </button>
            <Show when={helpersOpen()}>
              <div class="oracle-list">
                <For each={helpers()}>{renderRow}</For>
              </div>
            </Show>
          </div>
        </Show>
      </Show>

      <Show when={activeResult()}>
        {(entry) => (
          <div class="ornate-card">
            <div class="oracle-result-meta">
              <span
                class={entry().result.success ? "status-ok" : "status-err"}
              >
                {entry().result.success ? (
                  <CheckCircle2 size={13} />
                ) : (
                  <AlertCircle size={13} />
                )}
                <strong>{entry().snippet.name}()</strong> •{" "}
                {entry().result.timed_out
                  ? "Timed Out"
                  : entry().result.success
                    ? "Success"
                    : "Failed"}
              </span>
              <span class="crest-subtitle">
                <Clock size={11} /> {entry().result.duration_ms} ms
              </span>
            </div>

            <Show when={entry().result.visual_html}>
              <iframe
                class="oracle-visual-frame"
                sandbox="allow-scripts"
                srcdoc={entry().result.visual_html!}
              />
            </Show>

            <Show when={entry().result.stdout.trim().length > 0}>
              <pre class="oracle-stdout">{entry().result.stdout}</pre>
            </Show>

            <Show when={entry().result.stderr.trim().length > 0}>
              <pre class="oracle-stderr">{entry().result.stderr}</pre>
            </Show>

            <Show when={entry().result.diagnostics.length > 0}>
              <div class="oracle-diag-links">
                <For each={entry().result.diagnostics}>
                  {(d) => (
                    <button
                      type="button"
                      class="diag-mini-btn"
                      onClick={() =>
                        d.line && props.onJumpToLine(d.line, d.column)
                      }
                    >
                      {d.level}: {d.message}
                      {d.line ? ` (L${d.line})` : ""}
                    </button>
                  )}
                </For>
              </div>
            </Show>
          </div>
        )}
      </Show>
    </div>
  );
}
