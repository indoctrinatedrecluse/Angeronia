import { createSignal, For, onCleanup, Show } from "solid-js";
import { invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";
import { openPath } from "@tauri-apps/plugin-opener";
import {
  Activity,
  Binary,
  BookOpen,
  Braces,
  FolderPlus,
  Globe,
  Sparkles,
} from "lucide-solid";

interface CriterionBenchItem {
  name: string;
  mean_ns: number;
  median_ns: number;
  change_pct?: number | null;
}

interface ToolCommandReport {
  available: boolean;
  success: boolean;
  output: string;
}

interface BacktraceFrame {
  symbol: string;
  file?: string | null;
  line?: number | null;
  is_workspace: boolean;
}

interface RegexTestReport {
  valid: boolean;
  error?: string | null;
  match_count: number;
  matches: string[];
}

interface TracingLogEvent {
  timestamp: string;
  level: string;
  target: string;
  message: string;
}

interface BinaryInspectReport {
  format: string;
  size_bytes: number;
  sections_output: string;
  strings_sample: string[];
}

interface CargoDocReport {
  success: boolean;
  index_path?: string | null;
  output: string;
}

interface ProExtensionsPanelProps {
  workspaceRoot: string;
  onInsertIntoEditor: (text: string) => void;
  onJumpToFile: (path: string, line: number) => void;
  onOpenWorkspace?: (root: string) => void;
}

type ProTab = "serde" | "bench" | "tracing" | "net" | "shader" | "binary";

export function ProExtensionsPanel(props: ProExtensionsPanelProps) {
  const [tab, setTab] = createSignal<ProTab>("serde");
  const [busy, setBusy] = createSignal(false);

  // 1. Serde & Derive Wizard
  const [schemaFormat, setSchemaFormat] = createSignal<"json" | "toml" | "sql">("json");
  const [schemaRoot, setSchemaRoot] = createSignal("Payload");
  const [schemaInput, setSchemaInput] = createSignal(
    '{\n  "userId": 1,\n  "username": "recluse",\n  "roles": ["admin"]\n}',
  );
  const [generatedStructs, setGeneratedStructs] = createSignal("");
  const [schemaErr, setSchemaErr] = createSignal("");

  const runStructGen = async () => {
    setSchemaErr("");
    try {
      const code = await invoke<string>("deep_generate_structs", {
        input: schemaInput(),
        format: schemaFormat(),
        rootName: schemaRoot(),
      });
      setGeneratedStructs(code);
    } catch (e) {
      setSchemaErr(String(e));
    }
  };

  // 2. Criterion, Tree Dups & Backtrace
  const [benches, setBenches] = createSignal<CriterionBenchItem[]>([]);
  const [treeDups, setTreeDups] = createSignal<ToolCommandReport | null>(null);
  const [traceText, setTraceText] = createSignal("");
  const [frames, setFrames] = createSignal<BacktraceFrame[]>([]);

  const loadBenches = async () => {
    if (!props.workspaceRoot) return;
    setBenches(
      await invoke<CriterionBenchItem[]>("deep_criterion_benches", {
        root: props.workspaceRoot,
      }),
    );
  };

  const runTreeDups = async () => {
    if (!props.workspaceRoot) return;
    setBusy(true);
    try {
      setTreeDups(
        await invoke<ToolCommandReport>("deep_cargo_tree_dups", {
          root: props.workspaceRoot,
        }),
      );
    } finally {
      setBusy(false);
    }
  };

  const decodeBacktrace = async () => {
    if (!traceText().trim()) return;
    setFrames(
      await invoke<BacktraceFrame[]>("deep_parse_backtrace", {
        root: props.workspaceRoot || null,
        trace: traceText(),
      }),
    );
  };

  // 3. Tracing NDJSON & Regex Sandbox
  const [regexPat, setRegexPat] = createSignal("(\\w+)=(\\d+)");
  const [regexSample, setRegexSample] = createSignal("alpha=42 beta=99");
  const [regexRep, setRegexRep] = createSignal<RegexTestReport | null>(null);
  const [ndjsonText, setNdjsonText] = createSignal("");
  const [tracingEvents, setTracingEvents] = createSignal<TracingLogEvent[]>([]);

  const runRegex = async () => {
    setRegexRep(
      await invoke<RegexTestReport>("deep_test_regex", {
        pattern: regexPat(),
        text: regexSample(),
      }),
    );
  };

  const parseTracing = async () => {
    setTracingEvents(
      await invoke<TracingLogEvent[]>("deep_parse_tracing", {
        ndjson: ndjsonText(),
      }),
    );
  };

  // 4. WebSocket, GraphQL & gRPC
  const [wsUrl, setWsUrl] = createSignal("wss://echo.websocket.events");
  const [wsMsg, setWsMsg] = createSignal("Salve, Angeronia!");
  const [wsLogs, setWsLogs] = createSignal<string[]>([]);
  const [wsConnected, setWsConnected] = createSignal(false);
  let wsSock: WebSocket | null = null;

  const toggleWs = () => {
    if (wsSock) {
      wsSock.close();
      wsSock = null;
      setWsConnected(false);
      return;
    }
    try {
      const s = new WebSocket(wsUrl().trim());
      wsSock = s;
      s.onopen = () => {
        setWsConnected(true);
        setWsLogs((p) => [...p, `[OPEN] ${wsUrl()}`]);
      };
      s.onmessage = (ev) => {
        setWsLogs((p) => [...p, `[RECV] ${String(ev.data)}`]);
      };
      s.onerror = () => {
        setWsLogs((p) => [...p, "[ERROR] WebSocket connection error"]);
      };
      s.onclose = () => {
        setWsConnected(false);
        wsSock = null;
        setWsLogs((p) => [...p, "[CLOSED]"]);
      };
    } catch (e) {
      setWsLogs((p) => [...p, `[ERR] ${String(e)}`]);
    }
  };

  const sendWs = () => {
    if (wsSock && wsSock.readyState === WebSocket.OPEN) {
      wsSock.send(wsMsg());
      setWsLogs((p) => [...p, `[SEND] ${wsMsg()}`]);
    }
  };

  const [gqlUrl, setGqlUrl] = createSignal("https://countries.trevorblades.com/graphql");
  const [gqlQuery, setGqlQuery] = createSignal("query { continents { code name } }");
  const [gqlOut, setGqlOut] = createSignal("");

  const runGraphql = async () => {
    setBusy(true);
    try {
      setGqlOut(
        await invoke<string>("deep_graphql_query", {
          url: gqlUrl(),
          query: gqlQuery(),
          variablesJson: null,
        }),
      );
    } catch (e) {
      setGqlOut(String(e));
    } finally {
      setBusy(false);
    }
  };

  const [grpcHost, setGrpcHost] = createSignal("localhost:50051");
  const [grpcMethod, setGrpcMethod] = createSignal("");
  const [grpcOut, setGrpcOut] = createSignal<ToolCommandReport | null>(null);

  const runGrpc = async () => {
    setBusy(true);
    try {
      setGrpcOut(
        await invoke<ToolCommandReport>("deep_grpcurl", {
          endpoint: grpcHost(),
          method: grpcMethod().trim() || null,
          payloadJson: null,
        }),
      );
    } finally {
      setBusy(false);
    }
  };

  // 5. WebGL2 Fragment Shader Playground
  let shaderCanvas: HTMLCanvasElement | undefined;
  let shaderRaf = 0;
  const [fragSrc, setFragSrc] = createSignal(
    `#version 300 es
precision highp float;
uniform float u_time;
uniform vec2 u_resolution;
out vec4 outColor;
void main() {
  vec2 uv = gl_FragCoord.xy / u_resolution;
  float glow = 0.5 + 0.5 * sin(u_time + uv.x * 6.2831 + uv.y * 4.0);
  outColor = vec4(0.55 * glow + 0.25, 0.15 + 0.45 * uv.y, 0.65 * (1.0 - uv.x) + 0.2, 1.0);
}`,
  );
  const [shaderErr, setShaderErr] = createSignal("");

  const runShader = () => {
    cancelAnimationFrame(shaderRaf);
    setShaderErr("");
    if (!shaderCanvas) return;
    const gl = shaderCanvas.getContext("webgl2");
    if (!gl) {
      setShaderErr("WebGL2 context unavailable.");
      return;
    }
    const vsSrc = `#version 300 es
in vec2 pos;
void main() { gl_Position = vec4(pos, 0.0, 1.0); }`;
    const compile = (type: number, src: string) => {
      const sh = gl.createShader(type)!;
      gl.shaderSource(sh, src);
      gl.compileShader(sh);
      if (!gl.getShaderParameter(sh, gl.COMPILE_STATUS)) {
        const log = gl.getShaderInfoLog(sh) || "Shader compile error";
        gl.deleteShader(sh);
        throw new Error(log);
      }
      return sh;
    };
    try {
      const vs = compile(gl.VERTEX_SHADER, vsSrc);
      const fs = compile(gl.FRAGMENT_SHADER, fragSrc());
      const prog = gl.createProgram()!;
      gl.attachShader(prog, vs);
      gl.attachShader(prog, fs);
      gl.linkProgram(prog);
      if (!gl.getProgramParameter(prog, gl.LINK_STATUS)) {
        throw new Error(gl.getProgramInfoLog(prog) || "Program link error");
      }
      const buf = gl.createBuffer();
      gl.bindBuffer(gl.ARRAY_BUFFER, buf);
      gl.bufferData(
        gl.ARRAY_BUFFER,
        new Float32Array([-1, -1, 1, -1, -1, 1, 1, 1]),
        gl.STATIC_DRAW,
      );
      const loc = gl.getAttribLocation(prog, "pos");
      gl.enableVertexAttribArray(loc);
      gl.vertexAttribPointer(loc, 2, gl.FLOAT, false, 0, 0);
      const uTime = gl.getUniformLocation(prog, "u_time");
      const uRes = gl.getUniformLocation(prog, "u_resolution");
      const t0 = performance.now();
      const render = () => {
        if (!shaderCanvas) return;
        gl.viewport(0, 0, shaderCanvas.width, shaderCanvas.height);
        gl.useProgram(prog);
        gl.uniform1f(uTime, (performance.now() - t0) / 1000);
        gl.uniform2f(uRes, shaderCanvas.width, shaderCanvas.height);
        gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4);
        shaderRaf = requestAnimationFrame(render);
      };
      render();
    } catch (e) {
      setShaderErr(String(e));
    }
  };

  onCleanup(() => {
    cancelAnimationFrame(shaderRaf);
    wsSock?.close();
  });

  // 6. Binary Inspector, Local Cargo Doc & Scaffolder
  const [binReport, setBinReport] = createSignal<BinaryInspectReport | null>(null);
  const [docReport, setDocReport] = createSignal<CargoDocReport | null>(null);
  const [scaffName, setScaffName] = createSignal("my_rust_app");
  const [scaffTpl, setScaffTpl] = createSignal("axum-api");
  const [scaffMsg, setScaffMsg] = createSignal("");

  const pickAndInspectBinary = async () => {
    const picked = await open({ multiple: false });
    if (typeof picked !== "string") return;
    setBusy(true);
    try {
      setBinReport(await invoke<BinaryInspectReport>("deep_inspect_binary", { path: picked }));
    } catch (e) {
      setBinReport({
        format: "Error",
        size_bytes: 0,
        sections_output: String(e),
        strings_sample: [],
      });
    } finally {
      setBusy(false);
    }
  };

  const buildLocalDocs = async () => {
    if (!props.workspaceRoot) return;
    setBusy(true);
    try {
      const rep = await invoke<CargoDocReport>("deep_build_cargo_doc", {
        root: props.workspaceRoot,
      });
      setDocReport(rep);
      if (rep.success && rep.index_path) {
        await openPath(rep.index_path).catch(() => {});
      }
    } finally {
      setBusy(false);
    }
  };

  const scaffoldProject = async () => {
    const parent = await open({ directory: true, multiple: false });
    if (typeof parent !== "string") return;
    try {
      const created = await invoke<string>("deep_scaffold_project", {
        parentDir: parent,
        projectName: scaffName(),
        template: scaffTpl(),
      });
      setScaffMsg(`Scaffolded at ${created}`);
      props.onOpenWorkspace?.(created);
    } catch (e) {
      setScaffMsg(String(e));
    }
  };

  return (
    <div class="side-panel-stack">
      <div class="studio-subtabs">
        <button type="button" class={tab() === "serde" ? "active" : ""} onClick={() => setTab("serde")}>
          <Braces size={11} /> Serde
        </button>
        <button type="button" class={tab() === "bench" ? "active" : ""} onClick={() => setTab("bench")}>
          <Activity size={11} /> Bench/Err
        </button>
        <button type="button" class={tab() === "tracing" ? "active" : ""} onClick={() => setTab("tracing")}>
          <Sparkles size={11} /> Trace/Re
        </button>
        <button type="button" class={tab() === "net" ? "active" : ""} onClick={() => setTab("net")}>
          <Globe size={11} /> WS/GQL
        </button>
        <button type="button" class={tab() === "shader" ? "active" : ""} onClick={() => setTab("shader")}>
          🎨 Shader
        </button>
        <button type="button" class={tab() === "binary" ? "active" : ""} onClick={() => setTab("binary")}>
          <Binary size={11} /> Bin/New
        </button>
      </div>

      <Show when={tab() === "serde"}>
        <div class="ornate-card">
          <h3>🧬 Serde &amp; Schema-to-Rust Generator</h3>
          <div class="badge-row" style={{ "margin-bottom": "8px" }}>
            <For each={["json", "toml", "sql"] as const}>
              {(fmt) => (
                <button
                  type="button"
                  class={`imperial-btn ${schemaFormat() === fmt ? "primary" : ""}`}
                  onClick={() => setSchemaFormat(fmt)}
                >
                  {fmt.toUpperCase()}
                </button>
              )}
            </For>
          </div>
          <div class="forum-add-source">
            <input
              class="imperial-input"
              value={schemaRoot()}
              onInput={(e) => setSchemaRoot(e.currentTarget.value)}
              placeholder="Root struct name"
            />
            <textarea
              class="imperial-input"
              rows={5}
              value={schemaInput()}
              onInput={(e) => setSchemaInput(e.currentTarget.value)}
            />
            <div class="badge-row">
              <button type="button" class="imperial-btn primary" onClick={runStructGen}>
                Generate Rust Structs
              </button>
              <Show when={generatedStructs()}>
                <button
                  type="button"
                  class="imperial-btn"
                  onClick={() => props.onInsertIntoEditor(generatedStructs())}
                >
                  Insert into Editor
                </button>
              </Show>
            </div>
          </div>
          <Show when={schemaErr()}>
            <p class="diag-level error">{schemaErr()}</p>
          </Show>
          <Show when={generatedStructs()}>
            <pre class="oracle-stdout" style={{ "margin-top": "8px" }}>
              {generatedStructs()}
            </pre>
          </Show>
        </div>
      </Show>

      <Show when={tab() === "bench"}>
        <div class="ornate-card">
          <h3>📊 Criterion Benchmarks &amp; Duplicate Deps</h3>
          <div class="badge-row" style={{ "margin-bottom": "8px" }}>
            <button type="button" class="imperial-btn primary" disabled={!props.workspaceRoot} onClick={loadBenches}>
              Scan Criterion
            </button>
            <button type="button" class="imperial-btn" disabled={!props.workspaceRoot || busy()} onClick={runTreeDups}>
              cargo tree -d
            </button>
          </div>
          <For each={benches()}>
            {(b) => (
              <div class="diag-item" style={{ "font-size": "11.5px" }}>
                <span>{b.name}</span>
                <span class="gold-badge">
                  {(b.mean_ns / 1000).toFixed(2)} µs
                  {b.change_pct != null ? ` (${b.change_pct >= 0 ? "+" : ""}${b.change_pct.toFixed(1)}%)` : ""}
                </span>
              </div>
            )}
          </For>
          <Show when={treeDups()}>
            {(td) => (
              <pre class={td().success ? "oracle-stdout" : "oracle-stderr"} style={{ "margin-top": "8px" }}>
                {td().output}
              </pre>
            )}
          </Show>
        </div>

        <div class="ornate-card">
          <h3>🩹 Panic &amp; Backtrace Decoder</h3>
          <textarea
            class="imperial-input"
            rows={4}
            value={traceText()}
            onInput={(e) => setTraceText(e.currentTarget.value)}
            placeholder="Paste RUST_BACKTRACE=1 output..."
          />
          <button type="button" class="imperial-btn" style={{ "margin-top": "6px" }} onClick={decodeBacktrace}>
            Decode Stack Frames
          </button>
          <div class="installed-list" style={{ "margin-top": "6px" }}>
            <For each={frames()}>
              {(f) => (
                <button
                  type="button"
                  class="diag-item"
                  onClick={() => {
                    if (f.file && f.line) props.onJumpToFile(f.file, f.line);
                  }}
                >
                  <span>
                    {f.is_workspace && <span class="gold-badge">CRATE</span>} {f.symbol}
                  </span>
                  <span class="crest-subtitle">
                    {f.file ? `${f.file.split(/[/\\]/).pop()}:${f.line ?? 1}` : ""}
                  </span>
                </button>
              )}
            </For>
          </div>
        </div>
      </Show>

      <Show when={tab() === "tracing"}>
        <div class="ornate-card">
          <h3>🔎 Rust Regex Sandbox</h3>
          <div class="forum-add-source">
            <input class="imperial-input" value={regexPat()} onInput={(e) => setRegexPat(e.currentTarget.value)} />
            <textarea class="imperial-input" rows={2} value={regexSample()} onInput={(e) => setRegexSample(e.currentTarget.value)} />
            <button type="button" class="imperial-btn primary" onClick={runRegex}>Test Regex</button>
          </div>
          <Show when={regexRep()}>
            {(r) => (
              <pre class={r().valid ? "oracle-stdout" : "oracle-stderr"} style={{ "margin-top": "6px" }}>
                {r().valid ? `${r().match_count} match(es):\n${r().matches.join("\n")}` : r().error}
              </pre>
            )}
          </Show>
        </div>

        <div class="ornate-card">
          <h3>📡 Tracing NDJSON Explorer</h3>
          <textarea
            class="imperial-input"
            rows={3}
            value={ndjsonText()}
            onInput={(e) => setNdjsonText(e.currentTarget.value)}
            placeholder="Paste tracing-subscriber JSON lines..."
          />
          <button type="button" class="imperial-btn" style={{ "margin-top": "6px" }} onClick={parseTracing}>
            Parse Tracing Events
          </button>
          <div class="installed-list" style={{ "margin-top": "6px" }}>
            <For each={tracingEvents()}>
              {(ev) => (
                <div class="diag-item" style={{ "font-size": "11px" }}>
                  <span><span class="gold-badge">{ev.level}</span> {ev.message}</span>
                  <span class="crest-subtitle">{ev.target}</span>
                </div>
              )}
            </For>
          </div>
        </div>
      </Show>

      <Show when={tab() === "net"}>
        <div class="ornate-card">
          <h3>🔌 Live WebSocket Client</h3>
          <div class="forum-add-source">
            <input class="imperial-input" value={wsUrl()} onInput={(e) => setWsUrl(e.currentTarget.value)} />
            <div class="badge-row">
              <button type="button" class="imperial-btn primary" onClick={toggleWs}>
                {wsConnected() ? "Disconnect" : "Connect"}
              </button>
              <input class="imperial-input" value={wsMsg()} onInput={(e) => setWsMsg(e.currentTarget.value)} />
              <button type="button" class="imperial-btn" disabled={!wsConnected()} onClick={sendWs}>Send</button>
            </div>
          </div>
          <pre class="oracle-stdout" style={{ "margin-top": "6px" }}>{wsLogs().join("\n")}</pre>
        </div>

        <div class="ornate-card">
          <h3>◈ GraphQL &amp; gRPC (grpcurl)</h3>
          <div class="forum-add-source">
            <input class="imperial-input" value={gqlUrl()} onInput={(e) => setGqlUrl(e.currentTarget.value)} />
            <textarea class="imperial-input" rows={2} value={gqlQuery()} onInput={(e) => setGqlQuery(e.currentTarget.value)} />
            <button type="button" class="imperial-btn primary" disabled={busy()} onClick={runGraphql}>Run GraphQL</button>
            <Show when={gqlOut()}>
              <pre class="oracle-stdout">{gqlOut()}</pre>
            </Show>
            <input class="imperial-input" value={grpcHost()} onInput={(e) => setGrpcHost(e.currentTarget.value)} placeholder="host:port" />
            <input class="imperial-input" value={grpcMethod()} onInput={(e) => setGrpcMethod(e.currentTarget.value)} placeholder="Optional service/method (blank = list)" />
            <button type="button" class="imperial-btn" disabled={busy()} onClick={runGrpc}>Run grpcurl</button>
            <Show when={grpcOut()}>
              {(g) => <pre class={g().success ? "oracle-stdout" : "oracle-stderr"}>{g().output}</pre>}
            </Show>
          </div>
        </div>
      </Show>

      <Show when={tab() === "shader"}>
        <div class="ornate-card">
          <h3>🎨 Live WebGL2 Fragment Shader Playground</h3>
          <canvas
            ref={shaderCanvas}
            width={320}
            height={160}
            style={{ width: "100%", "border-radius": "8px", border: "1px solid var(--gold-dim)", background: "#000" }}
          />
          <textarea
            class="imperial-input"
            rows={6}
            style={{ "margin-top": "6px", "font-family": "monospace", "font-size": "11px" }}
            value={fragSrc()}
            onInput={(e) => setFragSrc(e.currentTarget.value)}
          />
          <button type="button" class="imperial-btn primary" style={{ "margin-top": "6px" }} onClick={runShader}>
            Compile &amp; Render Shader
          </button>
          <Show when={shaderErr()}>
            <pre class="oracle-stderr" style={{ "margin-top": "6px" }}>{shaderErr()}</pre>
          </Show>
        </div>
      </Show>

      <Show when={tab() === "binary"}>
        <div class="ornate-card">
          <h3>🔍 Binary ELF / PE / Mach-O Inspector</h3>
          <button type="button" class="imperial-btn primary" disabled={busy()} onClick={pickAndInspectBinary}>
            Inspect Binary (.exe / .dll / ELF)
          </button>
          <Show when={binReport()}>
            {(b) => (
              <div style={{ "margin-top": "8px" }}>
                <div class="gold-badge">{b().format} · {b().size_bytes} bytes</div>
                <pre class="oracle-stdout" style={{ "margin-top": "6px" }}>{b().sections_output}</pre>
                <Show when={b().strings_sample.length > 0}>
                  <pre class="oracle-stdout" style={{ "margin-top": "6px" }}>
                    {b().strings_sample.slice(0, 30).join("\n")}
                  </pre>
                </Show>
              </div>
            )}
          </Show>
        </div>

        <div class="ornate-card">
          <h3><BookOpen size={13} /> Local `cargo doc` &amp; Scaffolder</h3>
          <div class="badge-row" style={{ "margin-bottom": "8px" }}>
            <button type="button" class="imperial-btn" disabled={!props.workspaceRoot || busy()} onClick={buildLocalDocs}>
              Build &amp; Open `cargo doc`
            </button>
          </div>
          <Show when={docReport()}>
            {(d) => <pre class={d().success ? "oracle-stdout" : "oracle-stderr"}>{d().output || d().index_path}</pre>}
          </Show>
          <div class="forum-add-source" style={{ "margin-top": "8px" }}>
            <input class="imperial-input" value={scaffName()} onInput={(e) => setScaffName(e.currentTarget.value)} placeholder="New project name" />
            <select class="imperial-select" value={scaffTpl()} onChange={(e) => setScaffTpl(e.currentTarget.value)}>
              <option value="axum-api">Axum REST API</option>
              <option value="cli-clap">Clap CLI</option>
              <option value="lib-crate">Library Crate</option>
              <option value="embedded-nostd">Embedded no_std</option>
              <option value="bin">Minimal Binary</option>
            </select>
            <button type="button" class="imperial-btn primary" onClick={scaffoldProject}>
              <FolderPlus size={12} /> Scaffold Project...
            </button>
            <Show when={scaffMsg()}>
              <p class="muted" style={{ "font-size": "11.5px" }}>{scaffMsg()}</p>
            </Show>
          </div>
        </div>
      </Show>
    </div>
  );
}
