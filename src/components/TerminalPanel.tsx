import { createEffect, onCleanup, onMount } from "solid-js";
import { Channel, invoke } from "@tauri-apps/api/core";
import { Terminal } from "@xterm/xterm";
import { FitAddon } from "@xterm/addon-fit";
import "@xterm/xterm/css/xterm.css";

interface TerminalPanelProps {
  cwd: string;
  respawnNonce: number;
}

export function TerminalPanel(props: TerminalPanelProps) {
  let hostRef: HTMLDivElement | undefined;
  let term: Terminal | undefined;
  let fitAddon: FitAddon | undefined;
  let resizeObserver: ResizeObserver | undefined;
  let lastCwd = "";
  let lastNonce = -1;

  const spawnShell = async (cwd: string) => {
    if (!term || !fitAddon || !cwd) return;
    fitAddon.fit();

    const channel = new Channel<number[]>();
    channel.onmessage = (bytes) => {
      term?.write(new Uint8Array(bytes));
    };

    try {
      await invoke("pty_spawn", {
        cwd,
        cols: term.cols,
        rows: term.rows,
        onData: channel,
      });
    } catch (err) {
      term.writeln(`\r\n\x1b[31m[The Forge PTY Error] ${String(err)}\x1b[0m`);
    }
  };

  onMount(() => {
    if (!hostRef) return;

    term = new Terminal({
      cursorBlink: true,
      fontSize: 13,
      fontFamily: "'JetBrains Mono', 'Fira Code', 'Cascadia Code', monospace",
      theme: {
        background: "#090610",
        foreground: "#f3ead8",
        cursor: "#f5d061",
        selectionBackground: "rgba(147, 51, 234, 0.35)",
        black: "#140e22",
        red: "#f87171",
        green: "#34d399",
        yellow: "#f5d061",
        blue: "#60a5fa",
        magenta: "#d977ff",
        cyan: "#38bdf8",
        white: "#f3ead8",
      },
    });

    fitAddon = new FitAddon();
    term.loadAddon(fitAddon);
    term.open(hostRef);
    fitAddon.fit();

    term.onData((data) => {
      invoke("pty_write", { data }).catch(() => {});
    });

    resizeObserver = new ResizeObserver(() => {
      if (!fitAddon || !term) return;
      fitAddon.fit();
      invoke("pty_resize", { cols: term.cols, rows: term.rows }).catch(() => {});
    });
    resizeObserver.observe(hostRef);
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

  onCleanup(() => {
    resizeObserver?.disconnect();
    term?.dispose();
  });

  return <div class="terminal-host" ref={hostRef} />;
}
