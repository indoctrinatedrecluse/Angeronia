import { createSignal, For, Show } from "solid-js";
import { invoke } from "@tauri-apps/api/core";
import { Replace, Search } from "lucide-solid";

export interface SearchMatch {
  path: string;
  rel_path: string;
  line: number;
  column: number;
  line_text: string;
}

interface ReplaceReport {
  files_modified: number;
  replacements_made: number;
}

interface TodoItem {
  path: string;
  rel_path: string;
  line: number;
  tag: string;
  text: string;
}

interface SearchPanelProps {
  workspaceRoot: string;
  onJumpToMatch: (path: string, name: string, line: number, column: number) => void;
  onWorkspaceModified?: () => void;
}

export function SearchPanel(props: SearchPanelProps) {
  const [query, setQuery] = createSignal("");
  const [replacement, setReplacement] = createSignal("");
  const [useRegex, setUseRegex] = createSignal(false);
  const [caseSensitive, setCaseSensitive] = createSignal(false);
  const [searching, setSearching] = createSignal(false);
  const [matches, setMatches] = createSignal<SearchMatch[]>([]);
  const [todos, setTodos] = createSignal<TodoItem[]>([]);
  const [statusMsg, setStatusMsg] = createSignal<string | null>(null);
  const [errorMsg, setErrorMsg] = createSignal<string | null>(null);

  const scanTodos = async () => {
    if (!props.workspaceRoot) return;
    setSearching(true);
    setErrorMsg(null);
    try {
      const res = await invoke<TodoItem[]>("workspace_scan_todos", {
        root: props.workspaceRoot,
      });
      setTodos(res);
      setStatusMsg(`TODO / SAFETY Radar: ${res.length} marker(s) found.`);
    } catch (err) {
      setErrorMsg(String(err));
    } finally {
      setSearching(false);
    }
  };

  const runSearch = async (e?: Event) => {
    e?.preventDefault();
    if (!props.workspaceRoot || !query()) return;
    setSearching(true);
    setErrorMsg(null);
    setStatusMsg(null);
    try {
      const res = await invoke<SearchMatch[]>("workspace_search", {
        root: props.workspaceRoot,
        query: query(),
        useRegex: useRegex(),
        caseSensitive: caseSensitive(),
      });
      setMatches(res);
    } catch (err) {
      setErrorMsg(String(err));
    } finally {
      setSearching(false);
    }
  };

  const runReplaceAll = async () => {
    if (!props.workspaceRoot || !query()) return;
    setErrorMsg(null);
    try {
      const rep = await invoke<ReplaceReport>("workspace_replace", {
        root: props.workspaceRoot,
        query: query(),
        replacement: replacement(),
        useRegex: useRegex(),
        caseSensitive: caseSensitive(),
      });
      setStatusMsg(
        `Replaced ${rep.replacements_made} occurrences across ${rep.files_modified} files.`
      );
      await runSearch();
      props.onWorkspaceModified?.();
    } catch (err) {
      setErrorMsg(String(err));
    }
  };

  return (
    <div class="side-panel-stack">
      <form class="ornate-card" onSubmit={runSearch}>
        <h3>🔎 Global Search &amp; Replace</h3>
        <div class="forum-add-source">
          <input
            class="imperial-input"
            value={query()}
            onInput={(e) => setQuery(e.currentTarget.value)}
            placeholder="Search across workspace..."
          />
          <input
            class="imperial-input"
            value={replacement()}
            onInput={(e) => setReplacement(e.currentTarget.value)}
            placeholder="Replace with..."
          />
          <div class="badge-row">
            <button
              type="button"
              class={`imperial-btn ${caseSensitive() ? "active-toggle" : ""}`}
              onClick={() => setCaseSensitive((v) => !v)}
            >
              Aa
            </button>
            <button
              type="button"
              class={`imperial-btn ${useRegex() ? "active-toggle" : ""}`}
              onClick={() => setUseRegex((v) => !v)}
            >
              .*
            </button>
            <button
              type="submit"
              class="imperial-btn primary"
              disabled={!props.workspaceRoot || searching()}
            >
              <Search size={12} /> {searching() ? "..." : "Find"}
            </button>
            <button
              type="button"
              class="imperial-btn"
              disabled={!props.workspaceRoot || !query()}
              onClick={runReplaceAll}
            >
              <Replace size={12} /> Replace All
            </button>
            <button
              type="button"
              class="imperial-btn"
              disabled={!props.workspaceRoot || searching()}
              onClick={scanTodos}
            >
              TODO / SAFETY Radar
            </button>
          </div>
        </div>
      </form>

      <Show when={errorMsg()}>
        <div class="forum-banner error">{errorMsg()}</div>
      </Show>
      <Show when={statusMsg()}>
        <div class="forum-banner ok">{statusMsg()}</div>
      </Show>

      <Show when={todos().length > 0}>
        <div class="ornate-card">
          <h3>📌 TODO / SAFETY Radar ({todos().length})</h3>
          <div class="installed-list">
            <For each={todos()}>
              {(t) => (
                <button
                  type="button"
                  class="diag-item"
                  onClick={() => {
                    const name = t.path.split(/[/\\]/).pop() || t.rel_path;
                    props.onJumpToMatch(t.path, name, t.line, 1);
                  }}
                >
                  <div>
                    <span class="gold-badge">{t.tag}</span>{" "}
                    <span class="crest-subtitle">
                      {t.rel_path}:{t.line}
                    </span>
                    <div>
                      <code>{t.text}</code>
                    </div>
                  </div>
                </button>
              )}
            </For>
          </div>
        </div>
      </Show>

      <div class="installed-list">
        <For each={matches()}>
          {(m) => (
            <button
              type="button"
              class="diag-item"
              onClick={() => {
                const name = m.path.split(/[/\\]/).pop() || m.rel_path;
                props.onJumpToMatch(m.path, name, m.line, m.column);
              }}
            >
              <div>
                <div class="crest-subtitle">
                  {m.rel_path}:{m.line}
                </div>
                <code>{m.line_text}</code>
              </div>
            </button>
          )}
        </For>
      </div>
    </div>
  );
}
