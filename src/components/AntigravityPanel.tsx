import { createSignal, onMount, Show } from "solid-js";
import { Channel, invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";
import {
  Download,
  FolderSearch,
  LogIn,
  RotateCw,
  Sparkles,
} from "lucide-solid";
import { AiChatView, AiStreamEvent, ChatMessage } from "./AiChatView";
import { QuickFileItem } from "./CommandPalette";

interface AntigravityStatus {
  installed: boolean;
  valid_binary: boolean;
  authenticated: boolean;
  exe_path?: string | null;
  message: string;
  models: string[];
}

interface AntigravityPanelProps {
  workspaceRoot: string;
  quickFiles: QuickFileItem[];
  onOpenDiff: (file: string, original: string, modified: string) => void;
}

export function AntigravityPanel(props: AntigravityPanelProps) {
  const [status, setStatus] = createSignal<AntigravityStatus | null>(null);
  const [busy, setBusy] = createSignal(false);
  const [infoMsg, setInfoMsg] = createSignal<string | null>(null);
  const [errMsg, setErrMsg] = createSignal<string | null>(null);

  const probe = async () => {
    setBusy(true);
    setErrMsg(null);
    try {
      const st = await invoke<AntigravityStatus>("agy_probe");
      setStatus(st);
    } catch (e) {
      setErrMsg(String(e));
    } finally {
      setBusy(false);
    }
  };

  onMount(probe);

  const pickManualExe = async () => {
    setErrMsg(null);
    const selected = await open({
      multiple: false,
      title: "Select agy executable (agy.exe / agy)",
    });
    if (typeof selected !== "string" || !selected) return;
    setBusy(true);
    try {
      const st = await invoke<AntigravityStatus>("agy_set_manual_exe", {
        path: selected,
      });
      setStatus(st);
      setInfoMsg("Verified Antigravity CLI executable.");
    } catch (e) {
      setErrMsg(String(e));
    } finally {
      setBusy(false);
    }
  };

  const silentInstall = async () => {
    setBusy(true);
    setErrMsg(null);
    setInfoMsg(null);
    try {
      const msg = await invoke<string>("agy_install_cli");
      setInfoMsg(msg);
      await probe();
    } catch (e) {
      setErrMsg(String(e));
    } finally {
      setBusy(false);
    }
  };

  const launchLogin = async () => {
    setErrMsg(null);
    setInfoMsg(null);
    try {
      const msg = await invoke<string>("agy_launch_login");
      setInfoMsg(msg);
    } catch (e) {
      setErrMsg(String(e));
    }
  };

  const isReady = () => {
    const s = status();
    return Boolean(s && s.installed && s.valid_binary && s.authenticated);
  };

  const handleSendTurn = async (
    prompt: string,
    attachedFiles: string[],
    history: ChatMessage[],
    turboMode: boolean,
    onEvent: (ev: AiStreamEvent) => void
  ) => {
    const channel = new Channel<AiStreamEvent>();
    channel.onmessage = onEvent;
    await invoke("agy_acp_send", {
      prompt,
      attachedFiles,
      history,
      workspaceRoot: props.workspaceRoot || null,
      turboMode,
      onEvent: channel,
    });
  };

  return (
    <Show
      when={isReady()}
      fallback={
        <div class="side-panel-stack">
          <div class="ornate-card">
            <div class="oracle-card-head">
              <h3>
                <Sparkles size={14} /> Antigravity ACP Client
              </h3>
              <button
                type="button"
                class="imperial-btn"
                disabled={busy()}
                onClick={probe}
              >
                <RotateCw size={12} /> Refresh
              </button>
            </div>
            <p>{status()?.message ?? "Checking agy CLI..."}</p>

            <Show when={errMsg()}>
              <div class="forum-banner error" style={{ "margin-top": "8px" }}>
                {errMsg()}
              </div>
            </Show>
            <Show when={infoMsg()}>
              <div class="forum-banner ok" style={{ "margin-top": "8px" }}>
                {infoMsg()}
              </div>
            </Show>

            {/* Step 1: Not installed or invalid binary */}
            <Show when={!status()?.installed || !status()?.valid_binary}>
              <div class="badge-row">
                <button
                  type="button"
                  class="imperial-btn primary"
                  disabled={busy()}
                  onClick={silentInstall}
                >
                  <Download size={12} />{" "}
                  {busy() ? "Installing..." : "Auto-Install agy & Add to PATH"}
                </button>
                <button
                  type="button"
                  class="imperial-btn"
                  disabled={busy()}
                  onClick={pickManualExe}
                >
                  <FolderSearch size={12} /> Select agy.exe Manually
                </button>
              </div>
            </Show>

            {/* Step 2: Installed, needs Google account login */}
            <Show
              when={
                status()?.installed &&
                status()?.valid_binary &&
                !status()?.authenticated
              }
            >
              <div class="ornate-card" style={{ "margin-top": "10px" }}>
                <h3>🔐 Sign In with Your Google Account</h3>
                <p>
                  Antigravity authentication must be completed manually with your
                  personal or business Google account (Google AI / Pro / Ultra plan).
                </p>
                <ol class="doc-list">
                  <li>Click <strong>Launch agy acp --login</strong> below.</li>
                  <li>Complete the Google sign-in flow in the opened window/browser.</li>
                  <li>Click <strong>Refresh</strong> above to enter Antigravity Chat.</li>
                </ol>
                <div class="badge-row">
                  <button
                    type="button"
                    class="imperial-btn primary"
                    onClick={launchLogin}
                  >
                    <LogIn size={12} /> Launch agy acp --login
                  </button>
                </div>
              </div>
            </Show>
          </div>
        </div>
      }
    >
      {/* Dynamically transitions into pure AI Chat UI with zero setup remnants */}
      <AiChatView
        namespace=".Antigravity"
        workspaceRoot={props.workspaceRoot}
        quickFiles={props.quickFiles}
        unrestrictedLabel="Turbo"
        onOpenDiff={props.onOpenDiff}
        onSendTurn={handleSendTurn}
      />
    </Show>
  );
}
