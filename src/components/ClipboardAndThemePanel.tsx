import { createSignal, For, Show } from "solid-js";
import { invoke } from "@tauri-apps/api/core";
import { Clipboard, Copy, CornerDownLeft, Palette, Pin, RefreshCw, Trash2 } from "lucide-solid";

export interface ClipboardEntry {
  id: string;
  text: string;
  pinned: boolean;
  timestamp: string;
}

export type ThemePresetId = "imperial-gold" | "solstice-obsidian" | "vulcan-crimson" | "aurelian-emerald";

export interface ThemeSettings {
  preset: ThemePresetId;
  editorFontSize: number;
}

export interface KeymapBindings {
  commandPalette: string;
  quickOpen: string;
  saveFile: string;
  toggleTerminal: string;
  clipboardPanel: string;
}

export const DEFAULT_KEYMAP: KeymapBindings = {
  commandPalette: "Ctrl+Shift+P",
  quickOpen: "Ctrl+P",
  saveFile: "Ctrl+S",
  toggleTerminal: "Ctrl+`",
  clipboardPanel: "Ctrl+Shift+V",
};

export const THEME_PRESETS: Record<
  ThemePresetId,
  { name: string; gold: string; purple: string; bg: string; surface: string }
> = {
  "imperial-gold": {
    name: "Imperial Gold",
    gold: "#e5b84b",
    purple: "#7e22ce",
    bg: "#0a0711",
    surface: "#120d1e",
  },
  "solstice-obsidian": {
    name: "Solstice Obsidian",
    gold: "#60a5fa",
    purple: "#3b82f6",
    bg: "#070b12",
    surface: "#0e1522",
  },
  "vulcan-crimson": {
    name: "Vulcan Crimson",
    gold: "#fb923c",
    purple: "#dc2626",
    bg: "#110709",
    surface: "#1c0d11",
  },
  "aurelian-emerald": {
    name: "Aurelian Emerald",
    gold: "#34d399",
    purple: "#059669",
    bg: "#06100d",
    surface: "#0d1c17",
  },
};

export function applyThemeSettings(settings: ThemeSettings) {
  const preset = THEME_PRESETS[settings.preset] ?? THEME_PRESETS["imperial-gold"];
  const root = document.documentElement.style;
  root.setProperty("--gold", preset.gold);
  root.setProperty("--purple", preset.purple);
  root.setProperty("--bg-void", preset.bg);
  root.setProperty("--bg-surface", preset.surface);
  root.setProperty("--editor-font-size", `${settings.editorFontSize}px`);
}

interface ClipboardAndThemePanelProps {
  mode: "clipboard" | "themes";
  entries: ClipboardEntry[];
  onEntriesChange: (entries: ClipboardEntry[]) => void;
  onInsertIntoEditor: (text: string) => void;
  theme: ThemeSettings;
  onThemeChange: (next: ThemeSettings) => void;
  keymap: KeymapBindings;
  onKeymapChange: (next: KeymapBindings) => void;
}

export function ClipboardAndThemePanel(props: ClipboardAndThemePanelProps) {
  const [search, setSearch] = createSignal("");
  const [status, setStatus] = createSignal("");

  const syncOsClipboard = async () => {
    try {
      const text = await invoke<string>("domain_clipboard_read");
      if (!text.trim()) {
        setStatus("OS clipboard is empty.");
        return;
      }
      const existing = props.entries.find((e) => e.text === text);
      if (existing) {
        setStatus("Latest OS clipboard entry is already in Scribe history.");
        return;
      }
      const next: ClipboardEntry = {
        id: `${Date.now()}-${Math.random().toString(36).slice(2, 6)}`,
        text,
        pinned: false,
        timestamp: new Date().toLocaleTimeString(),
      };
      props.onEntriesChange([next, ...props.entries].slice(0, 60));
      setStatus("Captured from OS clipboard.");
    } catch (e) {
      setStatus(String(e));
    }
  };

  const copyToOs = async (text: string) => {
    try {
      await invoke("domain_clipboard_write", { text });
      setStatus("Copied to OS clipboard.");
    } catch (e) {
      setStatus(String(e));
    }
  };

  const togglePin = (id: string) => {
    props.onEntriesChange(
      props.entries.map((e) => (e.id === id ? { ...e, pinned: !e.pinned } : e)),
    );
  };

  const deleteEntry = (id: string) => {
    props.onEntriesChange(props.entries.filter((e) => e.id !== id));
  };

  const clearUnpinned = () => {
    props.onEntriesChange(props.entries.filter((e) => e.pinned));
  };

  const filteredEntries = () => {
    const q = search().trim().toLowerCase();
    const sorted = [...props.entries].sort((a, b) => Number(b.pinned) - Number(a.pinned));
    if (!q) return sorted;
    return sorted.filter((e) => e.text.toLowerCase().includes(q));
  };

  return (
    <div class="side-panel-stack">
      <Show when={props.mode === "clipboard"}>
        <div class="ornate-card">
          <h3>
            <Clipboard size={13} /> The Scribe (Clipboard History)
          </h3>
          <div class="forum-add-source" style={{ "margin-bottom": "8px" }}>
            <input
              class="imperial-input"
              value={search()}
              onInput={(e) => setSearch(e.currentTarget.value)}
              placeholder="Search clipboard history..."
            />
            <div class="badge-row">
              <button type="button" class="imperial-btn primary" onClick={syncOsClipboard}>
                <RefreshCw size={12} /> Sync OS Clipboard
              </button>
              <button type="button" class="imperial-btn" onClick={clearUnpinned}>
                <Trash2 size={12} /> Clear Unpinned
              </button>
            </div>
          </div>
          <Show when={status()}>
            <p class="muted" style={{ "font-size": "11px", margin: "4px 0" }}>
              {status()}
            </p>
          </Show>
          <div class="installed-list">
            <Show when={filteredEntries().length === 0}>
              <p class="muted">Copy text in the editor or click Sync OS Clipboard.</p>
            </Show>
            <For each={filteredEntries()}>
              {(entry) => (
                <div class="clipboard-item">
                  <div class="clipboard-item-meta">
                    <span>{entry.pinned ? "📌 Pinned" : entry.timestamp}</span>
                    <div class="badge-row">
                      <button
                        type="button"
                        class="icon-btn"
                        title="Insert at editor cursor"
                        onClick={() => props.onInsertIntoEditor(entry.text)}
                      >
                        <CornerDownLeft size={12} />
                      </button>
                      <button
                        type="button"
                        class="icon-btn"
                        title="Copy to OS clipboard"
                        onClick={() => copyToOs(entry.text)}
                      >
                        <Copy size={12} />
                      </button>
                      <button
                        type="button"
                        class="icon-btn"
                        title={entry.pinned ? "Unpin" : "Pin"}
                        onClick={() => togglePin(entry.id)}
                      >
                        <Pin size={12} />
                      </button>
                      <button
                        type="button"
                        class="icon-btn"
                        title="Delete"
                        onClick={() => deleteEntry(entry.id)}
                      >
                        <Trash2 size={12} />
                      </button>
                    </div>
                  </div>
                  <pre class="clipboard-preview">{entry.text.slice(0, 320)}</pre>
                </div>
              )}
            </For>
          </div>
        </div>
      </Show>

      <Show when={props.mode === "themes"}>
        <div class="ornate-card">
          <h3>
            <Palette size={13} /> Theme &amp; Typography
          </h3>
          <div class="badge-row" style={{ "margin-bottom": "10px" }}>
            <For each={Object.entries(THEME_PRESETS)}>
              {([id, p]) => (
                <button
                  type="button"
                  class={`imperial-btn ${props.theme.preset === id ? "primary" : ""}`}
                  onClick={() =>
                    props.onThemeChange({
                      ...props.theme,
                      preset: id as ThemePresetId,
                    })
                  }
                >
                  {p.name}
                </button>
              )}
            </For>
          </div>
          <label class="field-label" style={{ "font-size": "12px" }}>
            Editor Font Size: {props.theme.editorFontSize}px
          </label>
          <input
            type="range"
            min="11"
            max="20"
            value={props.theme.editorFontSize}
            onInput={(e) =>
              props.onThemeChange({
                ...props.theme,
                editorFontSize: Number(e.currentTarget.value),
              })
            }
            style={{ width: "100%" }}
          />
        </div>

        <div class="ornate-card">
          <h3>⌨️ Custom Keymap Studio</h3>
          <div class="forum-add-source">
            <For each={Object.entries(props.keymap)}>
              {([action, combo]) => (
                <div style={{ display: "flex", "align-items": "center", gap: "8px" }}>
                  <span style={{ "font-size": "12px", width: "130px" }}>{action}</span>
                  <input
                    class="imperial-input"
                    value={combo}
                    onInput={(e) =>
                      props.onKeymapChange({
                        ...props.keymap,
                        [action]: e.currentTarget.value,
                      })
                    }
                  />
                </div>
              )}
            </For>
            <button
              type="button"
              class="imperial-btn"
              onClick={() => props.onKeymapChange(DEFAULT_KEYMAP)}
            >
              Reset Defaults
            </button>
          </div>
        </div>
      </Show>
    </div>
  );
}
