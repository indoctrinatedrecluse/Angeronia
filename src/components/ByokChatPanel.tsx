import { createEffect, createSignal, For } from "solid-js";
import { Channel, invoke } from "@tauri-apps/api/core";
import { KeyRound } from "lucide-solid";
import { ProviderConfigView } from "./ApiKeysModal";
import { AiChatView, AiStreamEvent, ChatMessage } from "./AiChatView";
import { QuickFileItem } from "./CommandPalette";

interface ByokChatPanelProps {
  workspaceRoot: string;
  quickFiles: QuickFileItem[];
  providers: ProviderConfigView[];
  onOpenApiKeys: () => void;
  onOpenDiff: (file: string, original: string, modified: string) => void;
}

export function ByokChatPanel(props: ByokChatPanelProps) {
  const [selectedProvider, setSelectedProvider] = createSignal("gemini");
  const [selectedModel, setSelectedModel] = createSignal("gemini-2.5-pro");

  const currentProvider = () =>
    props.providers.find((p) => p.id === selectedProvider()) ?? props.providers[0];

  createEffect(() => {
    const prov = currentProvider();
    if (!prov) return;
    if (!prov.models.some((m) => m.id === selectedModel())) {
      setSelectedModel(prov.models[0]?.id ?? "");
    }
  });

  const handleSendTurn = async (
    prompt: string,
    attachedFiles: string[],
    history: ChatMessage[],
    yoloMode: boolean,
    onEvent: (ev: AiStreamEvent) => void
  ) => {
    const channel = new Channel<AiStreamEvent>();
    channel.onmessage = onEvent;

    const histPairs = history.map((m) => [m.role, m.content] as [string, string]);
    await invoke("ai_byok_send", {
      provider: selectedProvider(),
      model: selectedModel(),
      prompt,
      attachedFiles,
      history: histPairs,
      workspaceRoot: props.workspaceRoot || null,
      yoloMode,
      onEvent: channel,
    });
  };

  return (
    <AiChatView
      namespace=".AIChat"
      workspaceRoot={props.workspaceRoot}
      quickFiles={props.quickFiles}
      unrestrictedLabel="YOLO"
      onOpenDiff={props.onOpenDiff}
      onSendTurn={handleSendTurn}
      headerExtra={
        <div class="ai-model-bar">
          <select
            class="imperial-select"
            value={selectedProvider()}
            onChange={(e) => setSelectedProvider(e.currentTarget.value)}
          >
            <For each={props.providers}>
              {(p) => <option value={p.id}>{p.name}</option>}
            </For>
          </select>

          <select
            class="imperial-select"
            value={selectedModel()}
            onChange={(e) => setSelectedModel(e.currentTarget.value)}
          >
            <For each={currentProvider()?.models ?? []}>
              {(m) => (
                <option value={m.id}>
                  {m.dynamic ? `✦ ${m.label}` : m.label}
                </option>
              )}
            </For>
          </select>

          <button
            type="button"
            class="imperial-btn"
            onClick={props.onOpenApiKeys}
            title="Configure API Keys & Custom Endpoints"
          >
            <KeyRound size={12} /> Keys
          </button>
        </div>
      }
    />
  );
}
