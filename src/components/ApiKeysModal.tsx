import { createSignal, For, onMount, Show } from "solid-js";
import { invoke } from "@tauri-apps/api/core";
import {
  Eye,
  EyeOff,
  KeyRound,
  PlugZap,
  Save,
  X,
  CheckCircle2,
  AlertCircle,
} from "lucide-solid";

export interface ModelOption {
  id: string;
  label: string;
  dynamic: boolean;
}

export interface ProviderConfigView {
  id: string;
  name: string;
  default_endpoint: string;
  custom_endpoint?: string | null;
  has_key: boolean;
  requires_key: boolean;
  models: ModelOption[];
}

interface ConnectionTestResult {
  ok: boolean;
  message: string;
  dynamic_models: ModelOption[];
}

interface ApiKeysModalProps {
  open: boolean;
  onClose: () => void;
  onProvidersUpdated: (providers: ProviderConfigView[]) => void;
}

export function ApiKeysModal(props: ApiKeysModalProps) {
  const [providers, setProviders] = createSignal<ProviderConfigView[]>([]);
  const [keyDrafts, setKeyDrafts] = createSignal<Record<string, string>>({});
  const [endpointDrafts, setEndpointDrafts] = createSignal<Record<string, string>>({});
  const [revealed, setRevealed] = createSignal<Record<string, boolean>>({});
  const [testResults, setTestResults] = createSignal<Record<string, ConnectionTestResult>>({});
  const [busyId, setBusyId] = createSignal<string | null>(null);

  const loadProviders = async () => {
    try {
      const list = await invoke<ProviderConfigView[]>("ai_list_providers");
      setProviders(list);
      const eps: Record<string, string> = {};
      for (const p of list) {
        eps[p.id] = p.custom_endpoint ?? "";
      }
      setEndpointDrafts(eps);
      props.onProvidersUpdated(list);
    } catch {
      // Ignore outside Tauri
    }
  };

  onMount(loadProviders);

  const toggleReveal = async (id: string) => {
    const next = !revealed()[id];
    if (next && keyDrafts()[id] === undefined) {
      try {
        const secret = await invoke<string>("ai_reveal_key", { provider: id });
        setKeyDrafts((prev) => ({ ...prev, [id]: secret }));
      } catch {
        // Ignore
      }
    }
    setRevealed((prev) => ({ ...prev, [id]: next }));
  };

  const saveProvider = async (id: string) => {
    setBusyId(id);
    try {
      const keyVal = keyDrafts()[id];
      const epVal = endpointDrafts()[id];
      await invoke("ai_save_provider", {
        provider: id,
        apiKey: keyVal !== undefined ? keyVal : null,
        customEndpoint: epVal ?? null,
      });
      await loadProviders();
    } finally {
      setBusyId(null);
    }
  };

  const testProvider = async (id: string) => {
    setBusyId(id);
    try {
      // Save any pending edits before testing
      if (keyDrafts()[id] !== undefined || endpointDrafts()[id] !== undefined) {
        await invoke("ai_save_provider", {
          provider: id,
          apiKey: keyDrafts()[id] !== undefined ? keyDrafts()[id] : null,
          customEndpoint: endpointDrafts()[id] ?? null,
        });
      }
      const res = await invoke<ConnectionTestResult>("ai_test_provider", {
        provider: id,
      });
      setTestResults((prev) => ({ ...prev, [id]: res }));
      await loadProviders();
    } catch (err) {
      setTestResults((prev) => ({
        ...prev,
        [id]: { ok: false, message: String(err), dynamic_models: [] },
      }));
    } finally {
      setBusyId(null);
    }
  };

  return (
    <Show when={props.open}>
      <div class="palette-backdrop" onClick={props.onClose}>
        <div class="help-modal" onClick={(e) => e.stopPropagation()}>
          <div class="help-modal-head">
            <div class="help-modal-title">
              <KeyRound size={16} /> API Keys &amp; Provider Endpoints (OS Keyring)
            </div>
            <button type="button" class="tab-close" onClick={props.onClose}>
              <X size={16} />
            </button>
          </div>

          <div class="help-modal-body">
            <p class="crest-subtitle">
              Keys are stored securely in your OS credential store (Windows Credential Manager /
              Keychain). Testing a connection dynamically discovers available models.
            </p>

            <For each={providers()}>
              {(p) => {
                const isRevealed = () => Boolean(revealed()[p.id]);
                const res = () => testResults()[p.id];
                const isBusy = () => busyId() === p.id;
                return (
                  <div class="ornate-card">
                    <div class="oracle-card-head">
                      <h3>{p.name}</h3>
                      <span class="gold-badge">
                        {p.has_key
                          ? "Key Stored"
                          : p.requires_key
                            ? "No Key"
                            : "Local / Key Optional"}
                      </span>
                    </div>

                    <div class="forum-add-source">
                      <div class="forum-search-row">
                        <input
                          class="imperial-input"
                          type={isRevealed() ? "text" : "password"}
                          value={keyDrafts()[p.id] ?? ""}
                          onInput={(e) =>
                            setKeyDrafts((prev) => ({
                              ...prev,
                              [p.id]: e.currentTarget.value,
                            }))
                          }
                          placeholder={
                            p.has_key
                              ? "•••••••••••••••• (stored in keyring)"
                              : "Enter API key..."
                          }
                        />
                        <button
                          type="button"
                          class="imperial-btn"
                          onClick={() => toggleReveal(p.id)}
                          title={isRevealed() ? "Hide API Key" : "Reveal API Key"}
                        >
                          {isRevealed() ? <EyeOff size={13} /> : <Eye size={13} />}
                          {isRevealed() ? "Hide" : "Reveal"}
                        </button>
                      </div>

                      <input
                        class="imperial-input"
                        type="text"
                        value={endpointDrafts()[p.id] ?? ""}
                        onInput={(e) =>
                          setEndpointDrafts((prev) => ({
                            ...prev,
                            [p.id]: e.currentTarget.value,
                          }))
                        }
                        placeholder={`Endpoint override (default: ${p.default_endpoint})`}
                      />

                      <div class="badge-row">
                        <button
                          type="button"
                          class="imperial-btn"
                          disabled={isBusy()}
                          onClick={() => saveProvider(p.id)}
                        >
                          <Save size={12} /> Save
                        </button>
                        <button
                          type="button"
                          class="imperial-btn primary"
                          disabled={isBusy()}
                          onClick={() => testProvider(p.id)}
                        >
                          <PlugZap size={12} />{" "}
                          {isBusy() ? "Testing..." : "Test Connection"}
                        </button>
                      </div>

                      <Show when={res()}>
                        {(r) => (
                          <div class={`forum-banner ${r().ok ? "ok" : "error"}`}>
                            {r().ok ? (
                              <CheckCircle2 size={12} />
                            ) : (
                              <AlertCircle size={12} />
                            )}{" "}
                            {r().message}
                          </div>
                        )}
                      </Show>
                    </div>
                  </div>
                );
              }}
            </For>
          </div>
        </div>
      </div>
    </Show>
  );
}
