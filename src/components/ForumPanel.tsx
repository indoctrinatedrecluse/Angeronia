import { createSignal, For, onMount, Show } from "solid-js";
import { invoke } from "@tauri-apps/api/core";
import { openUrl } from "@tauri-apps/plugin-opener";
import {
  Search,
  PackagePlus,
  Trash2,
  ExternalLink,
  Settings2,
  Plus,
  Check,
} from "lucide-solid";

export interface CrateSource {
  id: string;
  name: string;
  api_base: string;
  docs_base: string;
  official: boolean;
  enabled: boolean;
}

export interface CrateSummary {
  name: string;
  max_version: string;
  description: string;
  downloads: number;
  crates_io_url: string;
  docs_rs_url: string;
  repository?: string | null;
  source_name: string;
}

export interface CrateDetail {
  name: string;
  max_version: string;
  description: string;
  versions: string[];
  features: Record<string, string[]>;
  crates_io_url: string;
  docs_rs_url: string;
  repository?: string | null;
}

export interface InstalledCrate {
  name: string;
  version: string;
  features: string[];
  dev: boolean;
}

interface ForumPanelProps {
  workspaceRoot: string;
  onManifestChanged?: () => void;
}

export function ForumPanel(props: ForumPanelProps) {
  const [sources, setSources] = createSignal<CrateSource[]>([]);
  const [showSources, setShowSources] = createSignal(false);
  const [newSourceName, setNewSourceName] = createSignal("");
  const [newSourceApi, setNewSourceApi] = createSignal("");
  const [newSourceDocs, setNewSourceDocs] = createSignal("https://docs.rs");

  const [query, setQuery] = createSignal("");
  const [searching, setSearching] = createSignal(false);
  const [results, setResults] = createSignal<CrateSummary[]>([]);
  const [errorMsg, setErrorMsg] = createSignal<string | null>(null);
  const [statusMsg, setStatusMsg] = createSignal<string | null>(null);

  const [selectedDetail, setSelectedDetail] = createSignal<CrateDetail | null>(null);
  const [chosenVersion, setChosenVersion] = createSignal("");
  const [chosenFeatures, setChosenFeatures] = createSignal<string[]>([]);
  const [installAsDev, setInstallAsDev] = createSignal(false);

  const [installed, setInstalled] = createSignal<InstalledCrate[]>([]);

  const refreshInstalled = async () => {
    if (!props.workspaceRoot) {
      setInstalled([]);
      return;
    }
    try {
      const list = await invoke<InstalledCrate[]>("forum_installed_crates", {
        root: props.workspaceRoot,
      });
      setInstalled(list);
    } catch (e) {
      setErrorMsg(String(e));
    }
  };

  onMount(async () => {
    try {
      const defaults = await invoke<CrateSource[]>("forum_default_sources");
      setSources(defaults);
    } catch {
      setSources([
        {
          id: "crates-io",
          name: "crates.io (Official)",
          api_base: "https://crates.io/api/v1",
          docs_base: "https://docs.rs",
          official: true,
          enabled: true,
        },
      ]);
    }
    await refreshInstalled();
  });

  const handleSearch = async (e?: Event) => {
    e?.preventDefault();
    if (!query().trim()) return;
    setSearching(true);
    setErrorMsg(null);
    setStatusMsg(null);
    setSelectedDetail(null);

    try {
      const res = await invoke<CrateSummary[]>("forum_search_crates", {
        query: query(),
        sources: sources(),
      });
      setResults(res);
    } catch (err) {
      setErrorMsg(String(err));
    } finally {
      setSearching(false);
    }
  };

  const inspectCrate = async (name: string) => {
    setErrorMsg(null);
    try {
      const detail = await invoke<CrateDetail>("forum_crate_detail", {
        name,
        sources: sources(),
      });
      setSelectedDetail(detail);
      setChosenVersion(detail.versions[0] ?? detail.max_version);
      setChosenFeatures([]);
    } catch (err) {
      setErrorMsg(String(err));
    }
  };

  const toggleFeature = (feat: string) => {
    setChosenFeatures((prev) =>
      prev.includes(feat) ? prev.filter((f) => f !== feat) : [...prev, feat]
    );
  };

  const handleInstall = async () => {
    const detail = selectedDetail();
    if (!detail || !props.workspaceRoot) return;
    setErrorMsg(null);
    setStatusMsg(null);

    try {
      await invoke("forum_install_crate", {
        root: props.workspaceRoot,
        name: detail.name,
        version: chosenVersion() || detail.max_version,
        features: chosenFeatures(),
        dev: installAsDev(),
      });
      setStatusMsg(`Installed ${detail.name} v${chosenVersion() || detail.max_version} into Cargo.toml`);
      await refreshInstalled();
      props.onManifestChanged?.();
    } catch (err) {
      setErrorMsg(String(err));
    }
  };

  const handleRemove = async (name: string, dev: boolean) => {
    if (!props.workspaceRoot) return;
    setErrorMsg(null);
    try {
      await invoke("forum_remove_crate", {
        root: props.workspaceRoot,
        name,
        dev,
      });
      setStatusMsg(`Removed ${name} from Cargo.toml`);
      await refreshInstalled();
      props.onManifestChanged?.();
    } catch (err) {
      setErrorMsg(String(err));
    }
  };

  const addCustomSource = () => {
    const name = newSourceName().trim();
    const api = newSourceApi().trim();
    const docs = newSourceDocs().trim() || "https://docs.rs";
    if (!name || !api) return;
    setSources((prev) => [
      ...prev,
      {
        id: `custom-${Date.now()}`,
        name,
        api_base: api,
        docs_base: docs,
        official: false,
        enabled: true,
      },
    ]);
    setNewSourceName("");
    setNewSourceApi("");
  };

  const toggleSource = (id: string) => {
    setSources((prev) =>
      prev.map((s) => (s.id === id ? { ...s, enabled: !s.enabled } : s))
    );
  };

  return (
    <div class="side-panel-stack">
      <form class="forum-search-row" onSubmit={handleSearch}>
        <input
          class="imperial-input"
          type="text"
          value={query()}
          onInput={(e) => setQuery(e.currentTarget.value)}
          placeholder="Search crates.io (e.g. serde, tokio, ratatui)..."
        />
        <button
          type="submit"
          class="imperial-btn primary"
          disabled={searching()}
          data-tip="Query configured crate registries"
        >
          <Search size={13} />
          {searching() ? "..." : "Find"}
        </button>
        <button
          type="button"
          class={`imperial-btn ${showSources() ? "active-toggle" : ""}`}
          onClick={() => setShowSources((v) => !v)}
          data-tip="Configure official & custom Cargo crate registry sources"
        >
          <Settings2 size={13} />
        </button>
      </form>

      <Show when={showSources()}>
        <div class="ornate-card">
          <h3>🏛️ Registry Channels</h3>
          <div class="forum-sources-list">
            <For each={sources()}>
              {(src) => (
                <label class="source-row">
                  <input
                    type="checkbox"
                    checked={src.enabled}
                    onChange={() => toggleSource(src.id)}
                  />
                  <span>{src.name}</span>
                  <Show when={src.official}>
                    <span class="gold-badge">Official</span>
                  </Show>
                </label>
              )}
            </For>
          </div>
          <div class="forum-add-source">
            <input
              class="imperial-input"
              placeholder="Custom source name"
              value={newSourceName()}
              onInput={(e) => setNewSourceName(e.currentTarget.value)}
            />
            <input
              class="imperial-input"
              placeholder="https://my-registry.example/api/v1"
              value={newSourceApi()}
              onInput={(e) => setNewSourceApi(e.currentTarget.value)}
            />
            <input
              class="imperial-input"
              placeholder="Docs base URL"
              value={newSourceDocs()}
              onInput={(e) => setNewSourceDocs(e.currentTarget.value)}
            />
            <button type="button" class="imperial-btn" onClick={addCustomSource}>
              <Plus size={12} /> Add Channel
            </button>
          </div>
        </div>
      </Show>

      <Show when={errorMsg()}>
        <div class="forum-banner error">{errorMsg()}</div>
      </Show>
      <Show when={statusMsg()}>
        <div class="forum-banner ok">{statusMsg()}</div>
      </Show>

      <Show when={selectedDetail()}>
        {(detail) => (
          <div class="ornate-card">
            <div class="oracle-card-head">
              <h3>📦 {detail().name}</h3>
              <div class="badge-row">
                <button
                  type="button"
                  class="imperial-btn"
                  onClick={() => openUrl(detail().docs_rs_url).catch(() => {})}
                  title="Open official docs.rs documentation"
                >
                  <ExternalLink size={12} /> docs.rs
                </button>
                <button
                  type="button"
                  class="imperial-btn"
                  onClick={() => openUrl(detail().crates_io_url).catch(() => {})}
                  title="Open on crates.io"
                >
                  <ExternalLink size={12} /> crates.io
                </button>
              </div>
            </div>
            <p>{detail().description}</p>

            <div class="forum-install-controls">
              <select
                class="imperial-select"
                value={chosenVersion()}
                onChange={(e) => setChosenVersion(e.currentTarget.value)}
              >
                <For each={detail().versions}>
                  {(v) => <option value={v}>{v}</option>}
                </For>
              </select>

              <label class="source-row">
                <input
                  type="checkbox"
                  checked={installAsDev()}
                  onChange={(e) => setInstallAsDev(e.currentTarget.checked)}
                />
                <span>dev-dep</span>
              </label>

              <button
                type="button"
                class="imperial-btn primary"
                disabled={!props.workspaceRoot}
                onClick={handleInstall}
              >
                <PackagePlus size={13} /> Install
              </button>
            </div>

            <Show when={Object.keys(detail().features).length > 0}>
              <div class="feature-grid">
                <For each={Object.keys(detail().features).slice(0, 18)}>
                  {(feat) => {
                    const active = () => chosenFeatures().includes(feat);
                    return (
                      <button
                        type="button"
                        class={`feature-chip ${active() ? "active" : ""}`}
                        onClick={() => toggleFeature(feat)}
                      >
                        <Show when={active()}>
                          <Check size={11} />
                        </Show>
                        {feat}
                      </button>
                    );
                  }}
                </For>
              </div>
            </Show>
          </div>
        )}
      </Show>

      <Show when={results().length > 0}>
        <For each={results()}>
          {(item) => (
            <div class="ornate-card crate-card">
              <div class="oracle-card-head">
                <button
                  type="button"
                  class="oracle-fn-link"
                  onClick={() => inspectCrate(item.name)}
                >
                  <strong>{item.name}</strong>
                  <span class="gold-badge">v{item.max_version}</span>
                </button>
                <span class="crest-subtitle">
                  {item.downloads.toLocaleString()} dl
                </span>
              </div>
              <p>{item.description}</p>
              <div class="badge-row">
                <button
                  type="button"
                  class="imperial-btn"
                  onClick={() => inspectCrate(item.name)}
                >
                  <PackagePlus size={12} /> Configure &amp; Install
                </button>
                <button
                  type="button"
                  class="imperial-btn"
                  onClick={() => openUrl(item.docs_rs_url).catch(() => {})}
                >
                  <ExternalLink size={12} /> docs.rs
                </button>
              </div>
            </div>
          )}
        </For>
      </Show>

      <div class="ornate-card">
        <div class="oracle-card-head">
          <h3>📜 Installed in Cargo.toml</h3>
          <button
            type="button"
            class="imperial-btn"
            onClick={refreshInstalled}
            disabled={!props.workspaceRoot}
          >
            Refresh
          </button>
        </div>
        <Show
          when={installed().length > 0}
          fallback={
            <p>
              {props.workspaceRoot
                ? "No dependencies listed in Cargo.toml."
                : "Open a Rust workspace to manage dependencies."}
            </p>
          }
        >
          <div class="installed-list">
            <For each={installed()}>
              {(dep) => (
                <div class="installed-row">
                  <div>
                    <strong>{dep.name}</strong>{" "}
                    <span class="gold-badge">{dep.version}</span>
                    <Show when={dep.dev}>
                      <span class="gold-badge">dev</span>
                    </Show>
                  </div>
                  <button
                    type="button"
                    class="tab-close"
                    onClick={() => handleRemove(dep.name, dep.dev)}
                    title={`Remove ${dep.name}`}
                  >
                    <Trash2 size={13} />
                  </button>
                </div>
              )}
            </For>
          </div>
        </Show>
      </div>
    </div>
  );
}
