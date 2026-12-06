import { createEffect, createSignal, For, Show } from "solid-js";
import { FileCode2, Terminal } from "lucide-solid";

export interface PaletteCommand {
  id: string;
  category: string;
  label: string;
  shortcut?: string;
  run: () => void;
}

export interface QuickFileItem {
  name: string;
  path: string;
  rel_path: string;
}

interface CommandPaletteProps {
  open: boolean;
  mode: "commands" | "files";
  commands: PaletteCommand[];
  files: QuickFileItem[];
  onClose: () => void;
  onSelectFile: (file: QuickFileItem) => void;
}

export function CommandPalette(props: CommandPaletteProps) {
  let inputRef: HTMLInputElement | undefined;
  const [query, setQuery] = createSignal("");
  const [selectedIdx, setSelectedIdx] = createSignal(0);

  createEffect(() => {
    if (props.open) {
      setQuery("");
      setSelectedIdx(0);
      queueMicrotask(() => inputRef?.focus());
    }
  });

  const filteredCommands = () => {
    const q = query().trim().toLowerCase();
    if (!q) return props.commands;
    return props.commands.filter(
      (c) =>
        c.label.toLowerCase().includes(q) ||
        c.category.toLowerCase().includes(q) ||
        (c.shortcut?.toLowerCase().includes(q) ?? false)
    );
  };

  const groupedCommands = () => {
    const groups: { category: string; items: { cmd: PaletteCommand; flatIdx: number }[] }[] = [];
    const map = new Map<string, { cmd: PaletteCommand; flatIdx: number }[]>();
    filteredCommands().forEach((cmd, flatIdx) => {
      let arr = map.get(cmd.category);
      if (!arr) {
        arr = [];
        map.set(cmd.category, arr);
        groups.push({ category: cmd.category, items: arr });
      }
      arr.push({ cmd, flatIdx });
    });
    return groups;
  };

  const filteredFiles = () => {
    const q = query().trim().toLowerCase();
    const list = !q
      ? props.files
      : props.files.filter((f) => f.rel_path.toLowerCase().includes(q));
    return list.slice(0, 40);
  };

  const itemCount = () =>
    props.mode === "commands" ? filteredCommands().length : filteredFiles().length;

  const executeSelected = () => {
    if (props.mode === "commands") {
      const cmd = filteredCommands()[selectedIdx()];
      if (cmd) {
        props.onClose();
        cmd.run();
      }
    } else {
      const file = filteredFiles()[selectedIdx()];
      if (file) {
        props.onClose();
        props.onSelectFile(file);
      }
    }
  };

  const onKeyDown = (e: KeyboardEvent) => {
    if (e.key === "Escape") {
      e.preventDefault();
      props.onClose();
    } else if (e.key === "ArrowDown") {
      e.preventDefault();
      setSelectedIdx((i) => (itemCount() ? (i + 1) % itemCount() : 0));
    } else if (e.key === "ArrowUp") {
      e.preventDefault();
      setSelectedIdx((i) =>
        itemCount() ? (i - 1 + itemCount()) % itemCount() : 0
      );
    } else if (e.key === "Enter") {
      e.preventDefault();
      executeSelected();
    }
  };

  return (
    <Show when={props.open}>
      <div class="palette-backdrop" onClick={props.onClose}>
        <div class="palette-modal" onClick={(e) => e.stopPropagation()}>
          <input
            ref={inputRef}
            class="palette-input"
            type="text"
            value={query()}
            onInput={(e) => {
              setQuery(e.currentTarget.value);
              setSelectedIdx(0);
            }}
            onKeyDown={onKeyDown}
            placeholder={
              props.mode === "commands"
                ? "Search all commands by category or name (Ctrl+Shift+P)..."
                : "Quick Open file in Sanctum (Ctrl+P)..."
            }
          />
          <div class="palette-list">
            <Show when={props.mode === "commands"}>
              <For each={groupedCommands()}>
                {(grp) => (
                  <div class="palette-group">
                    <div class="palette-category">{grp.category}</div>
                    <For each={grp.items}>
                      {({ cmd, flatIdx }) => (
                        <button
                          type="button"
                          class={`palette-item ${flatIdx === selectedIdx() ? "selected" : ""}`}
                          onClick={() => {
                            props.onClose();
                            cmd.run();
                          }}
                        >
                          <span class="palette-item-left">
                            <Terminal size={13} />
                            <span>{cmd.label}</span>
                          </span>
                          <Show when={cmd.shortcut}>
                            <span class="gold-badge">{cmd.shortcut}</span>
                          </Show>
                        </button>
                      )}
                    </For>
                  </div>
                )}
              </For>
            </Show>

            <Show when={props.mode === "files"}>
              <For each={filteredFiles()}>
                {(file, idx) => (
                  <button
                    type="button"
                    class={`palette-item ${idx() === selectedIdx() ? "selected" : ""}`}
                    onClick={() => {
                      props.onClose();
                      props.onSelectFile(file);
                    }}
                  >
                    <span class="palette-item-left">
                      <FileCode2 size={13} />
                      <span>{file.name}</span>
                    </span>
                    <span class="crest-subtitle">{file.rel_path}</span>
                  </button>
                )}
              </For>
            </Show>
          </div>
        </div>
      </div>
    </Show>
  );
}
