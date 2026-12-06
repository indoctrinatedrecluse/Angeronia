import { createSignal, For, onMount, Show } from "solid-js";
import { Channel, invoke } from "@tauri-apps/api/core";
import {
  Bug,
  Play,
  Square,
  StepForward,
  ArrowDownRight,
  ArrowUpRight,
  Plus,
  Trash2,
} from "lucide-solid";

export interface DapStatus {
  available: boolean;
  adapter?: string | null;
  running: boolean;
  message: string;
}

export interface BreakpointSpec {
  file: string;
  line: number;
}

export interface StackFrameItem {
  id: number;
  name: string;
  file?: string | null;
  line: number;
}

export interface VariableItem {
  name: string;
  value: string;
  var_type?: string | null;
}

type DapEvent =
  | { kind: "status"; available: boolean; adapter?: string; running: boolean; message: string }
  | { kind: "stopped"; reason: string; thread_id: number }
  | { kind: "output"; category: string; output: string }
  | { kind: "terminated" };

interface DebugPanelProps {
  workspaceRoot: string;
  activeFilePath: string | null;
  defaultBinaryName: string;
  breakpoints: BreakpointSpec[];
  onAddBreakpoint: (file: string, line: number) => void;
  onRemoveBreakpoint: (file: string, line: number) => void;
  onJumpToLocation: (path: string, line: number) => void;
}

export function DebugPanel(props: DebugPanelProps) {
  const [status, setStatus] = createSignal<DapStatus>({
    available: false,
    running: false,
    message: "Probing DAP adapter...",
  });
  const [programPath, setProgramPath] = createSignal("");
  const [bpLine, setBpLine] = createSignal("1");
  const [watchExpr, setWatchExpr] = createSignal("");
  const [watches, setWatches] = createSignal<string[]>([]);
  const [threadId, setThreadId] = createSignal<number>(1);
  const [frames, setFrames] = createSignal<StackFrameItem[]>([]);
  const [variables, setVariables] = createSignal<VariableItem[]>([]);
  const [debugOutput, setDebugOutput] = createSignal<string[]>([]);
  const [errorMsg, setErrorMsg] = createSignal<string | null>(null);

  onMount(async () => {
    try {
      const st = await invoke<DapStatus>("dap_probe");
      setStatus(st);
    } catch (e) {
      setStatus({ available: false, running: false, message: String(e) });
    }
  });

  const resolvedProgram = () => {
    if (programPath().trim()) return programPath().trim();
    if (!props.workspaceRoot || !props.defaultBinaryName) return "";
    const sep = props.workspaceRoot.includes("\\") ? "\\" : "/";
    const ext = props.workspaceRoot.includes("\\") ? ".exe" : "";
    return `${props.workspaceRoot}${sep}target${sep}debug${sep}${props.defaultBinaryName}${ext}`;
  };

  const addBreakpoint = () => {
    if (!props.activeFilePath) return;
    const lineNum = Number.parseInt(bpLine(), 10);
    if (!Number.isFinite(lineNum) || lineNum < 1) return;
    props.onAddBreakpoint(props.activeFilePath, lineNum);
  };

  const removeBreakpoint = (bp: BreakpointSpec) => {
    props.onRemoveBreakpoint(bp.file, bp.line);
  };

  const addWatch = () => {
    const expr = watchExpr().trim();
    if (!expr || watches().includes(expr)) return;
    setWatches((prev) => [...prev, expr]);
    setWatchExpr("");
  };

  const launchDebug = async () => {
    const prog = resolvedProgram();
    if (!prog || !props.workspaceRoot) return;
    setErrorMsg(null);
    setDebugOutput([]);
    setFrames([]);
    setVariables([]);

    const channel = new Channel<DapEvent>();
    channel.onmessage = async (ev) => {
      if (ev.kind === "status") {
        setStatus(ev);
      } else if (ev.kind === "stopped") {
        setThreadId(ev.thread_id);
        try {
          const st = await invoke<StackFrameItem[]>("dap_stack_trace", {
            threadId: ev.thread_id,
          });
          setFrames(st);
          if (st.length > 0) {
            const vars = await invoke<VariableItem[]>("dap_variables", {
              frameId: st[0].id,
            });
            setVariables(vars);
          }
        } catch {
          // Ignore transient inspection errors
        }
      } else if (ev.kind === "output") {
        setDebugOutput((prev) => [...prev.slice(-100), ev.output]);
      } else if (ev.kind === "terminated") {
        setStatus((prev) => ({ ...prev, running: false, message: "Debug session ended" }));
      }
    };

    try {
      const st = await invoke<DapStatus>("dap_launch", {
        program: prog,
        cwd: props.workspaceRoot,
        breakpoints: props.breakpoints,
        onEvent: channel,
      });
      setStatus(st);
    } catch (err) {
      setErrorMsg(String(err));
    }
  };

  const inspectFrame = async (frame: StackFrameItem) => {
    if (frame.file) {
      props.onJumpToLocation(frame.file, frame.line);
    }
    try {
      const vars = await invoke<VariableItem[]>("dap_variables", { frameId: frame.id });
      setVariables(vars);
    } catch {
      // Ignore
    }
  };

  return (
    <div class="side-panel-stack">
      <div class="ornate-card">
        <div class="oracle-card-head">
          <h3>
            <Bug size={13} /> The Tribunal (DAP)
          </h3>
          <span class="gold-badge">{status().adapter ?? "Unavailable"}</span>
        </div>
        <p>{status().message}</p>

        <div class="forum-add-source">
          <input
            class="imperial-input"
            placeholder={resolvedProgram() || "Path to debug binary..."}
            value={programPath()}
            onInput={(e) => setProgramPath(e.currentTarget.value)}
          />
          <div class="badge-row">
            <Show
              when={!status().running}
              fallback={
                <>
                  <button
                    type="button"
                    class="imperial-btn primary"
                    onClick={() => invoke("dap_continue", { threadId: threadId() })}
                    title="Continue"
                  >
                    <Play size={12} />
                  </button>
                  <button
                    type="button"
                    class="imperial-btn"
                    onClick={() => invoke("dap_step_over", { threadId: threadId() })}
                    title="Step Over"
                  >
                    <StepForward size={12} />
                  </button>
                  <button
                    type="button"
                    class="imperial-btn"
                    onClick={() => invoke("dap_step_into", { threadId: threadId() })}
                    title="Step Into"
                  >
                    <ArrowDownRight size={12} />
                  </button>
                  <button
                    type="button"
                    class="imperial-btn"
                    onClick={() => invoke("dap_step_out", { threadId: threadId() })}
                    title="Step Out"
                  >
                    <ArrowUpRight size={12} />
                  </button>
                  <button
                    type="button"
                    class="imperial-btn danger"
                    onClick={() => invoke("dap_stop")}
                    title="Stop Debug"
                  >
                    <Square size={12} />
                  </button>
                </>
              }
            >
              <button
                type="button"
                class="imperial-btn primary"
                disabled={!status().available || !resolvedProgram()}
                onClick={launchDebug}
              >
                <Play size={12} /> Launch Debugger
              </button>
            </Show>
          </div>
        </div>
      </div>

      <Show when={errorMsg()}>
        <div class="forum-banner error">{errorMsg()}</div>
      </Show>

      <div class="ornate-card">
        <h3>📍 Breakpoints</h3>
        <div class="forum-search-row">
          <input
            class="imperial-input"
            type="number"
            min="1"
            value={bpLine()}
            onInput={(e) => setBpLine(e.currentTarget.value)}
            placeholder="Line #"
          />
          <button
            type="button"
            class="imperial-btn"
            disabled={!props.activeFilePath}
            onClick={addBreakpoint}
          >
            <Plus size={12} /> Add
          </button>
        </div>
        <div class="installed-list">
          <For each={props.breakpoints}>
            {(bp) => (
              <div class="installed-row">
                <button
                  type="button"
                  class="oracle-fn-link"
                  onClick={() => props.onJumpToLocation(bp.file, bp.line)}
                >
                  {bp.file.split(/[/\\]/).pop()}:{bp.line}
                </button>
                <button
                  type="button"
                  class="tab-close"
                  onClick={() => removeBreakpoint(bp)}
                >
                  <Trash2 size={12} />
                </button>
              </div>
            )}
          </For>
        </div>
      </div>

      <Show when={frames().length > 0}>
        <div class="ornate-card">
          <h3>📚 Call Stack</h3>
          <div class="installed-list">
            <For each={frames()}>
              {(f) => (
                <button
                  type="button"
                  class="diag-item"
                  onClick={() => inspectFrame(f)}
                >
                  <span>{f.name}</span>
                  <span class="crest-subtitle">L{f.line}</span>
                </button>
              )}
            </For>
          </div>
        </div>
      </Show>

      <div class="ornate-card">
        <h3>👁️ Watch Studio</h3>
        <div class="forum-search-row">
          <input
            class="imperial-input"
            value={watchExpr()}
            onInput={(e) => setWatchExpr(e.currentTarget.value)}
            placeholder="Watch variable name..."
          />
          <button type="button" class="imperial-btn" onClick={addWatch}>
            <Plus size={12} /> Watch
          </button>
        </div>
        <div class="installed-list">
          <For each={watches()}>
            {(w) => {
              const matched = () => variables().find((v) => v.name === w);
              return (
                <div class="installed-row">
                  <span>
                    <strong>{w}</strong>:{" "}
                    <span class="crest-subtitle">
                      {matched()?.value ?? "(not in current scope)"}
                    </span>
                  </span>
                  <button
                    type="button"
                    class="tab-close"
                    onClick={() => setWatches((prev) => prev.filter((x) => x !== w))}
                  >
                    <Trash2 size={12} />
                  </button>
                </div>
              );
            }}
          </For>
        </div>
      </div>

      <Show when={variables().length > 0}>
        <div class="ornate-card">
          <h3>🔍 Variables</h3>
          <div class="installed-list">
            <For each={variables()}>
              {(v) => (
                <div class="installed-row">
                  <strong>{v.name}</strong>
                  <span class="crest-subtitle">{v.value}</span>
                </div>
              )}
            </For>
          </div>
        </div>
      </Show>

      <Show when={debugOutput().length > 0}>
        <div class="ornate-card">
          <h3>📜 Debug Console</h3>
          <pre class="oracle-stdout">{debugOutput().join("")}</pre>
        </div>
      </Show>
    </div>
  );
}
