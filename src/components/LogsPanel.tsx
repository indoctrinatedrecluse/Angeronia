import { For, Show } from "solid-js";
import { RotateCw, Trash2 } from "lucide-solid";

export interface BoundedLogEntry {
  timestamp_secs: number;
  level: string;
  module: string;
  message: string;
}

interface LogsPanelProps {
  logs: BoundedLogEntry[];
  onRefresh: () => void;
  onClear: () => void;
}

export function LogsPanel(props: LogsPanelProps) {
  return (
    <div class="side-panel-stack">
      <div class="side-panel-toolbar">
        <span class="crest-subtitle">
          Bounded Ring-Buffer ({props.logs.length}/200 max)
        </span>
        <div class="badge-row">
          <button type="button" class="imperial-btn" onClick={props.onRefresh}>
            <RotateCw size={12} /> Refresh
          </button>
          <button type="button" class="imperial-btn" onClick={props.onClear}>
            <Trash2 size={12} /> Clear
          </button>
        </div>
      </div>

      <Show
        when={props.logs.length > 0}
        fallback={
          <div class="ornate-card">
            <h3>🛡️ Sanctum Logs Clean</h3>
            <p>
              No bounded error, LSP, or panic events recorded. Crash dumps are
              strictly capped at 1024 chars/entry and 64 KB on disk.
            </p>
          </div>
        }
      >
        <For each={[...props.logs].reverse()}>
          {(entry) => (
            <div class="ornate-card log-entry-card">
              <div class="oracle-card-head">
                <span
                  class={`diag-level ${
                    entry.level === "PANIC" || entry.level === "ERROR"
                      ? "error"
                      : "warning"
                  }`}
                >
                  {entry.level}
                </span>
                <span class="gold-badge">{entry.module}</span>
              </div>
              <pre class="oracle-stderr">{entry.message}</pre>
            </div>
          )}
        </For>
      </Show>
    </div>
  );
}
