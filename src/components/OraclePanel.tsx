import { For, Show } from "solid-js";
import { Play, Sparkles, Clock, AlertCircle, CheckCircle2 } from "lucide-solid";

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
  return (
    <div class="side-panel-stack">
      <div class="side-panel-toolbar">
        <span class="crest-subtitle">
          {props.snippets.length} snippet{props.snippets.length === 1 ? "" : "s"} detected
        </span>
        <button
          type="button"
          class={`imperial-btn ${props.autoRunOnSave ? "active-toggle" : ""}`}
          onClick={props.onToggleAutoRun}
          data-tip="Automatically re-run active Oracle snippets whenever you save (Ctrl+S)"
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
              Open a <code>.rs</code> file containing <code>fn main()</code>,{" "}
              <code>#[test]</code>, or top-level functions.{" "}
              <code>tree-sitter-rust</code> will detect them automatically.
            </p>
          </div>
        }
      >
        <For each={props.snippets}>
          {(snippet) => {
            const res = () => props.results[snippet.id];
            const isRunning = () => props.runningId === snippet.id;
            return (
              <div class="ornate-card">
                <div class="oracle-card-head">
                  <button
                    type="button"
                    class="oracle-fn-link"
                    onClick={() => props.onJumpToLine(snippet.start_line)}
                    title={`Jump to line ${snippet.start_line}`}
                  >
                    <span class={`gold-badge kind-${snippet.kind}`}>
                      {snippet.kind.toUpperCase()}
                    </span>
                    <strong>{snippet.name}()</strong>
                    <span class="crest-subtitle">
                      L{snippet.start_line}–{snippet.end_line}
                    </span>
                  </button>

                  <button
                    type="button"
                    class="imperial-btn primary"
                    disabled={isRunning()}
                    onClick={() => props.onRunSnippet(snippet)}
                    data-tip="Compile & execute this contained snippet with timeout protection"
                  >
                    <Play size={12} />
                    {isRunning() ? "Running..." : "Invoke"}
                  </button>
                </div>

                <Show when={res()}>
                  {(r) => (
                    <div class="oracle-result">
                      <div class="oracle-result-meta">
                        <span class={r().success ? "status-ok" : "status-err"}>
                          {r().success ? (
                            <CheckCircle2 size={13} />
                          ) : (
                            <AlertCircle size={13} />
                          )}
                          {r().timed_out
                            ? "Timed Out"
                            : r().success
                              ? "Success"
                              : "Failed"}
                        </span>
                        <span class="crest-subtitle">
                          <Clock size={11} /> {r().duration_ms} ms
                        </span>
                      </div>

                      <Show when={r().visual_html}>
                        <iframe
                          class="oracle-visual-frame"
                          sandbox="allow-scripts"
                          srcdoc={r().visual_html!}
                        />
                      </Show>

                      <Show when={r().stdout.trim().length > 0}>
                        <pre class="oracle-stdout">{r().stdout}</pre>
                      </Show>

                      <Show when={r().stderr.trim().length > 0}>
                        <pre class="oracle-stderr">{r().stderr}</pre>
                      </Show>

                      <Show when={r().diagnostics.length > 0}>
                        <div class="oracle-diag-links">
                          <For each={r().diagnostics}>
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
          }}
        </For>
      </Show>
    </div>
  );
}
