import { createEffect, createSignal, onCleanup, onMount, Show } from "solid-js";
import { Channel, invoke } from "@tauri-apps/api/core";
import { listen, UnlistenFn } from "@tauri-apps/api/event";
import { Terminal } from "@xterm/xterm";
import { FitAddon } from "@xterm/addon-fit";
import { WebglAddon } from "@xterm/addon-webgl";
import "@xterm/xterm/css/xterm.css";

interface TerminalPanelProps {
  sessionId?: string;
  profile?: string;
  cwd: string;
  respawnNonce: number;
  clearNonce?: number;
  tuiCapture: boolean;
  onSizeChange?: (cols: number, rows: number) => void;
  onRespawnRequest?: () => void;
}

export function TerminalPanel(props: TerminalPanelProps) {
  let hostRef: HTMLDivElement | undefined;
  let term: Terminal | undefined;
  let fitAddon: FitAddon | undefined;
  let resizeObserver: ResizeObserver | undefined;
  const [focused, setFocused] = createSignal(false);
  const [exited, setExited] = createSignal(false);
  let lastCwd = "";
  let lastNonce = -1;
  let lastClearNonce = -1;

  const sid = () => props.sessionId ?? "main";

  const spawnShell = async (cwd: string) => {
    if (!term || !fitAddon || !cwd) return;
    setExited(false);
    fitAddon.fit();
    props.onSizeChange?.(term.cols, term.rows);

    const channel = new Channel<number[]>();
    channel.onmessage = (bytes) => {
      term?.write(new Uint8Array(bytes));
    };

    try {
      await invoke("pty_spawn_session", {
        sessionId: sid(),
        cwd,
        profile: props.profile ?? null,
        cols: term.cols,
        rows: term.rows,
        onData: channel,
      });
    } catch (err) {
      setExited(true);
      term.writeln(`\r\n\x1b[31m[The Forge PTY Error] ${String(err)}\x1b[0m`);
    }
  };

  onMount(async () => {
    if (!hostRef) return;

    term = new Terminal({
      cursorBlink: true,
      cursorStyle: "block",
      fontSize: 13.5,
      lineHeight: 1.2,
      scrollback: 5000,
      allowProposedApi: true,
      fontFamily: "'JetBrains Mono', 'Fira Code', 'Cascadia Code', monospace",
      theme: {
        background: "#090610",
        foreground: "#f3ead8",
        cursor: "#f7d87c",
        cursorAccent: "#090610",
        selectionBackground: "rgba(147, 51, 234, 0.4)",
        black: "#140e22",
        brightBlack: "#6d5d82",
        red: "#f87171",
        brightRed: "#fca5a5",
        green: "#34d399",
        brightGreen: "#6ee7b7",
        yellow: "#e5b84b",
        brightYellow: "#f7d87c",
        blue: "#60a5fa",
        brightBlue: "#93c5fd",
        magenta: "#c084fc",
        brightMagenta: "#e879f9",
        cyan: "#38bdf8",
        brightCyan: "#7dd3fc",
        white: "#e7dcc8",
        brightWhite: "#fff8eb",
      },
    });

    fitAddon = new FitAddon();
    term.loadAddon(fitAddon);
    term.open(hostRef);

    try {
      const webgl = new WebglAddon();
      webgl.onContextLoss(() => webgl.dispose());
      term.loadAddon(webgl);
    } catch {
      // Fallback to canvas renderer
    }

    fitAddon.fit();
    props.onSizeChange?.(term.cols, term.rows);

    term.attachCustomKeyEventHandler((ev: KeyboardEvent) => {
      if (ev.type !== "keydown") return true;

      if (ev.ctrlKey && ev.shiftKey && ev.key.toLowerCase() === "c") {
        const sel = term?.getSelection();
        if (sel) navigator.clipboard?.writeText(sel).catch(() => {});
        ev.preventDefault();
        return false;
      }
      if (ev.ctrlKey && ev.shiftKey && ev.key.toLowerCase() === "v") {
        navigator.clipboard
          ?.readText()
          .then((text) => {
            if (text) invoke("pty_write_session", { sessionId: sid(), data: text }).catch(() => {});
          })
          .catch(() => {});
        ev.preventDefault();
        return false;
      }

      if (!props.tuiCapture) return true;

      const isFunctionKey = /^F([1-9]|1[0-2])$/.test(ev.key);
      const isCtrlChord = ev.ctrlKey && !ev.shiftKey;
      const isAltChord = ev.altKey;
      const isTab = ev.key === "Tab";

      if (isTab || isFunctionKey || isCtrlChord || isAltChord) {
        ev.preventDefault();
        ev.stopPropagation();
        return true;
      }

      return true;
    });

    const textarea = term.textarea;
    const onFocus = () => setFocused(true);
    const onBlur = () => setFocused(false);
    textarea?.addEventListener("focus", onFocus);
    textarea?.addEventListener("blur", onBlur);

    term.onData((data) => {
      if (!exited()) {
        invoke("pty_write_session", { sessionId: sid(), data }).catch(() => {});
      }
    });

    resizeObserver = new ResizeObserver(() => {
      if (!fitAddon || !term) return;
      fitAddon.fit();
      props.onSizeChange?.(term.cols, term.rows);
      invoke("pty_resize_session", {
        sessionId: sid(),
        cols: term.cols,
        rows: term.rows,
      }).catch(() => {});
    });
    resizeObserver.observe(hostRef);

    let unlistenExit: UnlistenFn | undefined;
    try {
      unlistenExit = await listen<string>("pty:exited", (ev) => {
        if (ev.payload && ev.payload !== sid()) return;
        setExited(true);
        term?.writeln("\r\n\x1b[33m[The Forge PTY exited cleanly]\x1b[0m");
      });
    } catch {
      // Ignore outside Tauri
    }

    onCleanup(() => {
      unlistenExit?.();
      textarea?.removeEventListener("focus", onFocus);
      textarea?.removeEventListener("blur", onBlur);
    });
  });

  createEffect(() => {
    const cwd = props.cwd;
    const nonce = props.respawnNonce;
    if (!cwd || !term) return;
    if (cwd !== lastCwd || nonce !== lastNonce) {
      lastCwd = cwd;
      lastNonce = nonce;
      term.clear();
      spawnShell(cwd);
    }
  });

  createEffect(() => {
    const clearNonce = props.clearNonce ?? 0;
    if (clearNonce !== lastClearNonce) {
      lastClearNonce = clearNonce;
      if (clearNonce > 0) {
        term?.clear();
      }
    }
  });

  onCleanup(() => {
    resizeObserver?.disconnect();
    term?.dispose();
  });

  return (
    <div
      class={`terminal-bezel ${focused() ? "focused" : ""}`}
      onClick={() => term?.focus()}
    >
      <div class="terminal-host" ref={hostRef} />
      <Show when={exited()}>
        <div class="terminal-closed-overlay">
          <span>Shell session closed cleanly.</span>
          <button
            type="button"
            class="imperial-btn primary"
            onClick={(e) => {
              e.stopPropagation();
              props.onRespawnRequest?.();
            }}
          >
            Respawn Shell
          </button>
        </div>
      </Show>
    </div>
  );
}
