import { createSignal, For, Show } from "solid-js";
import { invoke } from "@tauri-apps/api/core";
import { Send, Wand2, NotebookPen } from "lucide-solid";

interface CourierResponse {
  status: number;
  status_text: string;
  duration_ms: number;
  headers: [string, string][];
  body: string;
}

type StudioTab = "courier" | "alchemist" | "tablet";

export function StudioToolsPanel() {
  const [activeTab, setActiveTab] = createSignal<StudioTab>("courier");

  // 1. The Courier (HTTP Client)
  const [method, setMethod] = createSignal("GET");
  const [url, setUrl] = createSignal("https://crates.io/api/v1/crates/serde");
  const [reqHeaders, setReqHeaders] = createSignal("");
  const [reqBody, setReqBody] = createSignal("");
  const [sending, setSending] = createSignal(false);
  const [httpResp, setHttpResp] = createSignal<CourierResponse | null>(null);
  const [httpErr, setHttpErr] = createSignal<string | null>(null);

  // 2. The Alchemist (JSON/TOML/Regex Workbench)
  const [fmtKind, setFmtKind] = createSignal<"json" | "toml">("json");
  const [workbenchText, setWorkbenchText] = createSignal(
    '{\n  "ide": "Angeronia",\n  "edition": 2024\n}'
  );
  const [workbenchErr, setWorkbenchErr] = createSignal<string | null>(null);
  const [regexPattern, setRegexPattern] = createSignal("fn\\s+(\\w+)");
  const [regexInput, setRegexInput] = createSignal("fn main() {}\nfn helper() {}");

  // 3. The Tablet (Persistent Scratchpad)
  const [notes, setNotes] = createSignal(
    localStorage.getItem("angeronia_tablet_notes") ??
      "# Sanctum Scratchpad\n- Notes persist locally across sessions.\n"
  );

  const sendRequest = async (e?: Event) => {
    e?.preventDefault();
    setSending(true);
    setHttpErr(null);
    const headers: Record<string, string> = {};
    for (const line of reqHeaders().split("\n")) {
      const idx = line.indexOf(":");
      if (idx > 0) {
        headers[line.slice(0, idx).trim()] = line.slice(idx + 1).trim();
      }
    }
    try {
      const res = await invoke<CourierResponse>("studio_courier_send", {
        req: {
          method: method(),
          url: url(),
          headers,
          body: reqBody().trim() ? reqBody() : null,
        },
      });
      setHttpResp(res);
    } catch (err) {
      setHttpErr(String(err));
    } finally {
      setSending(false);
    }
  };

  const formatData = async (minify: boolean) => {
    setWorkbenchErr(null);
    try {
      const out = await invoke<string>("studio_format_text", {
        kind: fmtKind(),
        input: workbenchText(),
        minify,
      });
      setWorkbenchText(out);
    } catch (err) {
      setWorkbenchErr(String(err));
    }
  };

  const regexMatches = () => {
    if (!regexPattern()) return [];
    try {
      const re = new RegExp(regexPattern(), "g");
      return [...regexInput().matchAll(re)].map((m) => m[0]).slice(0, 25);
    } catch {
      return [];
    }
  };

  const updateNotes = (val: string) => {
    setNotes(val);
    try {
      localStorage.setItem("angeronia_tablet_notes", val);
    } catch {
      // Ignore storage quota issues
    }
  };

  return (
    <div class="side-panel-stack">
      <div class="segmented-bar">
        <button
          type="button"
          class={`seg-btn ${activeTab() === "courier" ? "active" : ""}`}
          onClick={() => setActiveTab("courier")}
        >
          <Send size={12} /> Courier
        </button>
        <button
          type="button"
          class={`seg-btn ${activeTab() === "alchemist" ? "active" : ""}`}
          onClick={() => setActiveTab("alchemist")}
        >
          <Wand2 size={12} /> Alchemist
        </button>
        <button
          type="button"
          class={`seg-btn ${activeTab() === "tablet" ? "active" : ""}`}
          onClick={() => setActiveTab("tablet")}
        >
          <NotebookPen size={12} /> Tablet
        </button>
      </div>

      {/* 1. The Courier HTTP Client */}
      <Show when={activeTab() === "courier"}>
        <form class="ornate-card" onSubmit={sendRequest}>
          <h3>🕊️ The Courier — REST Client</h3>
          <div class="forum-search-row">
            <select
              class="imperial-select"
              value={method()}
              onChange={(e) => setMethod(e.currentTarget.value)}
            >
              <option value="GET">GET</option>
              <option value="POST">POST</option>
              <option value="PUT">PUT</option>
              <option value="DELETE">DELETE</option>
            </select>
            <input
              class="imperial-input"
              value={url()}
              onInput={(e) => setUrl(e.currentTarget.value)}
              placeholder="https://..."
            />
            <button
              type="submit"
              class="imperial-btn primary"
              disabled={sending()}
            >
              <Send size={12} /> {sending() ? "..." : "Send"}
            </button>
          </div>
          <div class="forum-add-source">
            <textarea
              class="imperial-textarea"
              rows={2}
              value={reqHeaders()}
              onInput={(e) => setReqHeaders(e.currentTarget.value)}
              placeholder="Headers (Key: Value per line)"
            />
            <Show when={method() !== "GET"}>
              <textarea
                class="imperial-textarea"
                rows={3}
                value={reqBody()}
                onInput={(e) => setReqBody(e.currentTarget.value)}
                placeholder="Request body (JSON / text)..."
              />
            </Show>
          </div>
        </form>

        <Show when={httpErr()}>
          <div class="forum-banner error">{httpErr()}</div>
        </Show>

        <Show when={httpResp()}>
          {(resp) => (
            <div class="ornate-card">
              <div class="oracle-card-head">
                <span class={resp().status < 400 ? "status-ok" : "status-err"}>
                  HTTP {resp().status} {resp().status_text}
                </span>
                <span class="gold-badge">{resp().duration_ms} ms</span>
              </div>
              <pre class="oracle-stdout">{resp().body}</pre>
            </div>
          )}
        </Show>
      </Show>

      {/* 2. The Alchemist Workbench */}
      <Show when={activeTab() === "alchemist"}>
        <div class="ornate-card">
          <div class="oracle-card-head">
            <h3>⚗️ JSON / TOML Formatter</h3>
            <div class="badge-row">
              <select
                class="imperial-select"
                value={fmtKind()}
                onChange={(e) =>
                  setFmtKind(e.currentTarget.value as "json" | "toml")
                }
              >
                <option value="json">JSON</option>
                <option value="toml">TOML</option>
              </select>
              <button
                type="button"
                class="imperial-btn"
                onClick={() => formatData(false)}
              >
                Pretty
              </button>
              <Show when={fmtKind() === "json"}>
                <button
                  type="button"
                  class="imperial-btn"
                  onClick={() => formatData(true)}
                >
                  Minify
                </button>
              </Show>
            </div>
          </div>
          <textarea
            class="imperial-textarea"
            rows={7}
            value={workbenchText()}
            onInput={(e) => setWorkbenchText(e.currentTarget.value)}
          />
          <Show when={workbenchErr()}>
            <div class="forum-banner error">{workbenchErr()}</div>
          </Show>
        </div>

        <div class="ornate-card">
          <h3>🎯 Live Regex Tester</h3>
          <div class="forum-add-source">
            <input
              class="imperial-input"
              value={regexPattern()}
              onInput={(e) => setRegexPattern(e.currentTarget.value)}
              placeholder="Regex pattern..."
            />
            <textarea
              class="imperial-textarea"
              rows={3}
              value={regexInput()}
              onInput={(e) => setRegexInput(e.currentTarget.value)}
              placeholder="Test text..."
            />
            <div class="badge-row">
              <For each={regexMatches()}>
                {(m) => <span class="gold-badge">{m}</span>}
              </For>
            </div>
          </div>
        </div>
      </Show>

      {/* 3. The Tablet Scratchpad */}
      <Show when={activeTab() === "tablet"}>
        <div class="ornate-card">
          <h3>📜 The Tablet — Scratchpad</h3>
          <p>Auto-saved locally for quick architecture notes and TODOs.</p>
          <textarea
            class="imperial-textarea"
            rows={14}
            value={notes()}
            onInput={(e) => updateNotes(e.currentTarget.value)}
          />
        </div>
      </Show>
    </div>
  );
}
