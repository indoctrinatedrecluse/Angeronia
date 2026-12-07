import { createEffect, createSignal, For, Show } from "solid-js";
import { invoke } from "@tauri-apps/api/core";
import {
  Send,
  Plus,
  History,
  Trash2,
  ChevronDown,
  ChevronRight,
  Brain,
  Wrench,
  FileDiff,
  Terminal,
  ShieldAlert,
  AtSign,
} from "lucide-solid";
import { QuickFileItem } from "./CommandPalette";

export interface WriteRecord {
  path: string;
  original: string;
  modified: string;
}

export interface CommandRecord {
  command: string;
  exit_code: number;
  output_preview: string;
}

export interface ToolTraceItem {
  id: string;
  name: string;
  detail: string;
  write_record?: WriteRecord | null;
}

export interface ChatMessage {
  id: string;
  role: "user" | "assistant";
  content: string;
  reasoning?: string | null;
  tool_traces: ToolTraceItem[];
  write_summary: WriteRecord[];
  command_summary: CommandRecord[];
  timestamp_secs: number;
}

export interface ChatSession {
  id: string;
  title: string;
  workspace_key: string;
  archived: boolean;
  updated_at_secs: number;
  messages: ChatMessage[];
}

export interface ChatSessionMeta {
  id: string;
  title: string;
  archived: boolean;
  updated_at_secs: number;
  message_count: number;
}

export type AiStreamEvent =
  | { kind: "reasoning_delta"; text: string }
  | { kind: "text_delta"; text: string }
  | { kind: "tool_call"; id: string; name: string; detail: string }
  | {
      kind: "approval_needed";
      approval_id: string;
      tool_name: string;
      detail: string;
    }
  | {
      kind: "tool_result";
      id: string;
      name: string;
      detail: string;
      write_record?: WriteRecord | null;
      command_record?: CommandRecord | null;
    }
  | {
      kind: "summary";
      writes: WriteRecord[];
      commands: CommandRecord[];
    }
  | { kind: "done" }
  | { kind: "error"; message: string };

interface AiChatViewProps {
  namespace: ".AIChat" | ".Antigravity";
  workspaceRoot: string;
  quickFiles: QuickFileItem[];
  unrestrictedLabel: string; // "YOLO" or "Turbo"
  headerExtra?: any;
  onOpenDiff: (file: string, original: string, modified: string) => void;
  onSendTurn: (
    prompt: string,
    attachedFiles: string[],
    history: ChatMessage[],
    unrestricted: boolean,
    onEvent: (ev: AiStreamEvent) => void
  ) => Promise<void>;
}

export function AiChatView(props: AiChatViewProps) {
  const [session, setSession] = createSignal<ChatSession | null>(null);
  const [historyList, setHistoryList] = createSignal<ChatSessionMeta[]>([]);
  const [showHistory, setShowHistory] = createSignal(false);

  const [unrestricted, setUnrestricted] = createSignal(false);
  const [prompt, setPrompt] = createSignal("");
  const [attachedFiles, setAttachedFiles] = createSignal<string[]>([]);
  const [showAtPicker, setShowAtPicker] = createSignal(false);

  // Live streaming run state
  const [streaming, setStreaming] = createSignal(false);
  const [liveReasoning, setLiveReasoning] = createSignal("");
  const [reasoningOpen, setReasoningOpen] = createSignal(true);
  const [liveText, setLiveText] = createSignal("");
  const [liveTools, setLiveTools] = createSignal<ToolTraceItem[]>([]);
  const [toolsOpen, setToolsOpen] = createSignal(false); // Minimized by default
  const [pendingApproval, setPendingApproval] = createSignal<{
    approval_id: string;
    tool_name: string;
    detail: string;
  } | null>(null);
  const [liveWrites, setLiveWrites] = createSignal<WriteRecord[]>([]);
  const [liveCommands, setLiveCommands] = createSignal<CommandRecord[]>([]);
  const [errorBanner, setErrorBanner] = createSignal<string | null>(null);

  const loadWorkspaceChats = async () => {
    const root = props.workspaceRoot || null;
    try {
      const [latest, list] = await Promise.all([
        invoke<ChatSession | null>("ai_history_latest", {
          namespace: props.namespace,
          workspaceRoot: root,
        }),
        invoke<ChatSessionMeta[]>("ai_history_list", {
          namespace: props.namespace,
          workspaceRoot: root,
        }),
      ]);
      setHistoryList(list);
      if (latest) {
        setSession(latest);
      } else {
        const fresh = await invoke<ChatSession>("ai_history_archive_new", {
          namespace: props.namespace,
          workspaceRoot: root,
          currentId: null,
        });
        setSession(fresh);
      }
    } catch {
      // Fallback in-memory session outside Tauri
      setSession({
        id: `chat-${Date.now()}`,
        title: "New Sanctum Chat",
        workspace_key: "_local",
        archived: false,
        updated_at_secs: Math.floor(Date.now() / 1000),
        messages: [],
      });
    }
  };

  createEffect(() => {
    void props.workspaceRoot;
    void props.namespace;
    setShowHistory(false);
    loadWorkspaceChats();
  });

  const refreshHistoryList = async () => {
    try {
      const list = await invoke<ChatSessionMeta[]>("ai_history_list", {
        namespace: props.namespace,
        workspaceRoot: props.workspaceRoot || null,
      });
      setHistoryList(list);
    } catch {}
  };

  const startNewChat = async () => {
    try {
      const fresh = await invoke<ChatSession>("ai_history_archive_new", {
        namespace: props.namespace,
        workspaceRoot: props.workspaceRoot || null,
        currentId: session()?.id ?? null,
      });
      setSession(fresh);
      await refreshHistoryList();
    } catch {}
  };

  const reopenChat = async (chatId: string) => {
    try {
      const loaded = await invoke<ChatSession>("ai_history_load", {
        namespace: props.namespace,
        workspaceRoot: props.workspaceRoot || null,
        chatId,
      });
      setSession(loaded);
      setShowHistory(false);
    } catch {}
  };

  const deleteChat = async (chatId: string) => {
    try {
      await invoke("ai_history_delete", {
        namespace: props.namespace,
        workspaceRoot: props.workspaceRoot || null,
        chatId,
      });
      if (session()?.id === chatId) {
        await startNewChat();
      } else {
        await refreshHistoryList();
      }
    } catch {}
  };

  const handlePromptInput = (val: string) => {
    setPrompt(val);
    if (val.endsWith("@")) {
      setShowAtPicker(true);
    } else if (!val.includes("@")) {
      setShowAtPicker(false);
    }
  };

  const attachFile = (relPath: string) => {
    if (!attachedFiles().includes(relPath)) {
      setAttachedFiles((prev) => [...prev, relPath]);
    }
    if (prompt().endsWith("@")) {
      setPrompt((p) => p.slice(0, -1));
    }
    setShowAtPicker(false);
  };

  const sendMessage = async (e?: Event) => {
    e?.preventDefault();
    const text = prompt().trim();
    if (!text || streaming() || !session()) return;

    setErrorBanner(null);
    const userMsg: ChatMessage = {
      id: `u-${Date.now()}`,
      role: "user",
      content: text,
      reasoning: null,
      tool_traces: [],
      write_summary: [],
      command_summary: [],
      timestamp_secs: Math.floor(Date.now() / 1000),
    };

    const historyBefore = [...session()!.messages];
    const updatedMessages = [...historyBefore, userMsg];
    let nextSess: ChatSession = { ...session()!, messages: updatedMessages };
    setSession(nextSess);

    setPrompt("");
    const filesToSend = [...attachedFiles()];
    setAttachedFiles([]);

    setStreaming(true);
    setLiveReasoning("");
    setLiveText("");
    setLiveTools([]);
    setToolsOpen(false);
    setLiveWrites([]);
    setLiveCommands([]);
    setPendingApproval(null);

    try {
      await props.onSendTurn(
        text,
        filesToSend,
        historyBefore,
        unrestricted(),
        (ev) => {
          if (ev.kind === "reasoning_delta") {
            setLiveReasoning((r) => r + ev.text);
          } else if (ev.kind === "text_delta") {
            setLiveText((t) => t + ev.text);
          } else if (ev.kind === "tool_call") {
            setLiveTools((prev) => [
              ...prev,
              { id: ev.id, name: ev.name, detail: ev.detail, write_record: null },
            ]);
          } else if (ev.kind === "approval_needed") {
            setPendingApproval({
              approval_id: ev.approval_id,
              tool_name: ev.tool_name,
              detail: ev.detail,
            });
          } else if (ev.kind === "tool_result") {
            setPendingApproval(null);
            setLiveTools((prev) =>
              prev.map((t) =>
                t.id === ev.id
                  ? { ...t, detail: ev.detail, write_record: ev.write_record }
                  : t
              )
            );
            if (ev.write_record) {
              setLiveWrites((prev) => [...prev, ev.write_record!]);
            }
            if (ev.command_record) {
              setLiveCommands((prev) => [...prev, ev.command_record!]);
            }
          } else if (ev.kind === "summary") {
            setLiveWrites(ev.writes);
            setLiveCommands(ev.commands);
          } else if (ev.kind === "error") {
            setErrorBanner(ev.message);
          }
        }
      );
    } catch (err) {
      setErrorBanner(String(err));
    } finally {
      setStreaming(false);
      setPendingApproval(null);

      if (liveText().trim() || liveReasoning().trim() || liveTools().length > 0) {
        const asstMsg: ChatMessage = {
          id: `a-${Date.now()}`,
          role: "assistant",
          content: liveText() || "(completed)",
          reasoning: liveReasoning().trim() ? liveReasoning() : null,
          tool_traces: liveTools(),
          write_summary: liveWrites(),
          command_summary: liveCommands(),
          timestamp_secs: Math.floor(Date.now() / 1000),
        };
        nextSess = {
          ...nextSess,
          messages: [...nextSess.messages, asstMsg],
        };
        try {
          const saved = await invoke<ChatSession>("ai_history_save", {
            namespace: props.namespace,
            workspaceRoot: props.workspaceRoot || null,
            session: nextSess,
          });
          setSession(saved);
          await refreshHistoryList();
        } catch {
          setSession(nextSess);
        }
      }
    }
  };

  const resolveApproval = async (approved: boolean) => {
    const p = pendingApproval();
    if (!p) return;
    setPendingApproval(null);
    await invoke("ai_resolve_approval", {
      approvalId: p.approval_id,
      approved,
    }).catch(() => {});
  };

  return (
    <div class="ai-chat-shell">
      {/* Chat Toolbar */}
      <div class="ai-toolbar">
        <div class="badge-row" style={{ "margin-top": "0" }}>
          <button
            type="button"
            class="imperial-btn"
            onClick={startNewChat}
            title="Archive current chat and start a new one"
          >
            <Plus size={12} /> New Chat
          </button>
          <button
            type="button"
            class={`imperial-btn ${showHistory() ? "active-toggle" : ""}`}
            onClick={() => {
              setShowHistory((v) => !v);
              refreshHistoryList();
            }}
            title="View workspace-specific chat history"
          >
            <History size={12} /> History ({historyList().length})
          </button>
        </div>

        <button
          type="button"
          class={`imperial-btn ${unrestricted() ? "active-toggle" : ""}`}
          onClick={() => setUnrestricted((v) => !v)}
          data-tip={
            unrestricted()
              ? `${props.unrestrictedLabel} Mode — All writes, commands & tools run automatically`
              : "Default Mode — Writes allowed; commands ask for approval"
          }
        >
          {unrestricted() ? props.unrestrictedLabel : "Default"}
        </button>
      </div>

      <Show when={props.headerExtra}>{props.headerExtra}</Show>

      {/* Workspace History Drawer */}
      <Show when={showHistory()}>
        <div class="ornate-card ai-history-drawer">
          <h3>📜 Workspace Chat History</h3>
          <Show
            when={historyList().length > 0}
            fallback={<p>No archived chats for this workspace yet.</p>}
          >
            <div class="installed-list">
              <For each={historyList()}>
                {(item) => (
                  <div class="installed-row">
                    <button
                      type="button"
                      class="oracle-fn-link"
                      onClick={() => reopenChat(item.id)}
                    >
                      <span class="tree-label">{item.title}</span>
                      <span class="gold-badge">{item.message_count}</span>
                    </button>
                    <button
                      type="button"
                      class="tab-close"
                      onClick={() => deleteChat(item.id)}
                      title="Delete chat"
                    >
                      <Trash2 size={12} />
                    </button>
                  </div>
                )}
              </For>
            </div>
          </Show>
        </div>
      </Show>

      <Show when={errorBanner()}>
        <div class="forum-banner error">{errorBanner()}</div>
      </Show>

      {/* Bubbly Chat Transcript */}
      <div class="ai-messages-scroll">
        <For each={session()?.messages ?? []}>
          {(msg) => (
            <MessageBubble
              msg={msg}
              onOpenDiff={props.onOpenDiff}
            />
          )}
        </For>

        {/* Active Streaming Query Run */}
        <Show when={streaming()}>
          <div class="ai-run-box">
            <Show when={liveReasoning()}>
              <div class="ai-reasoning-bubble">
                <button
                  type="button"
                  class="ai-collapse-btn"
                  onClick={() => setReasoningOpen((v) => !v)}
                >
                  <Brain size={12} />
                  <span>Reasoning</span>
                  {reasoningOpen() ? (
                    <ChevronDown size={12} />
                  ) : (
                    <ChevronRight size={12} />
                  )}
                </button>
                <Show when={reasoningOpen()}>
                  <pre class="ai-reasoning-pre">{liveReasoning()}</pre>
                </Show>
              </div>
            </Show>

            <Show when={liveTools().length > 0}>
              <div class="ai-tools-bubble">
                <button
                  type="button"
                  class="ai-collapse-btn"
                  onClick={() => setToolsOpen((v) => !v)}
                >
                  <Wrench size={12} />
                  <span>Tools &amp; Commands ({liveTools().length})</span>
                  {toolsOpen() ? (
                    <ChevronDown size={12} />
                  ) : (
                    <ChevronRight size={12} />
                  )}
                </button>
                <Show when={toolsOpen()}>
                  <div class="installed-list">
                    <For each={liveTools()}>
                      {(t) => (
                        <div class="ai-tool-row">
                          <span>{t.detail}</span>
                          <Show when={t.write_record}>
                            {(w) => (
                              <button
                                type="button"
                                class="imperial-btn"
                                onClick={() =>
                                  props.onOpenDiff(w().path, w().original, w().modified)
                                }
                              >
                                <FileDiff size={11} /> Diff
                              </button>
                            )}
                          </Show>
                        </div>
                      )}
                    </For>
                  </div>
                </Show>
              </div>
            </Show>

            <Show when={pendingApproval()}>
              {(appr) => (
                <div class="ai-approval-bubble">
                  <div>
                    <ShieldAlert size={13} />{" "}
                    <strong>Approve {appr().tool_name}?</strong>
                    <pre class="oracle-stdout">{appr().detail}</pre>
                  </div>
                  <div class="badge-row">
                    <button
                      type="button"
                      class="imperial-btn primary"
                      onClick={() => resolveApproval(true)}
                    >
                      Approve
                    </button>
                    <button
                      type="button"
                      class="imperial-btn danger"
                      onClick={() => resolveApproval(false)}
                    >
                      Deny
                    </button>
                  </div>
                </div>
              )}
            </Show>

            <Show when={liveText()}>
              <div class="chat-bubble assistant">
                <pre class="chat-pre">{liveText()}</pre>
              </div>
            </Show>
          </div>
        </Show>
      </div>

      {/* @ File Picker Popup */}
      <Show when={showAtPicker() && props.quickFiles.length > 0}>
        <div class="ai-at-popup">
          <For each={props.quickFiles.slice(0, 12)}>
            {(f) => (
              <button
                type="button"
                class="palette-item"
                onClick={() => attachFile(f.rel_path)}
              >
                <span>@{f.rel_path}</span>
              </button>
            )}
          </For>
        </div>
      </Show>

      {/* Bubbly Composer */}
      <form class="ai-composer" onSubmit={sendMessage}>
        <Show when={attachedFiles().length > 0}>
          <div class="badge-row" style={{ "margin-top": "0", "margin-bottom": "6px" }}>
            <For each={attachedFiles()}>
              {(f) => (
                <span class="gold-badge">
                  @{f}{" "}
                  <button
                    type="button"
                    class="tab-close"
                    onClick={() =>
                      setAttachedFiles((prev) => prev.filter((x) => x !== f))
                    }
                  >
                    ×
                  </button>
                </span>
              )}
            </For>
          </div>
        </Show>

        <div class="ai-composer-row">
          <button
            type="button"
            class="ai-at-btn"
            onClick={() => setShowAtPicker((v) => !v)}
            title="Attach workspace file (@)"
          >
            <AtSign size={14} />
          </button>
          <textarea
            class="ai-bubble-input"
            rows={2}
            value={prompt()}
            onInput={(e) => handlePromptInput(e.currentTarget.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter" && !e.shiftKey) {
                e.preventDefault();
                sendMessage();
              }
            }}
            placeholder="Ask Angeronia AI... (type @ to attach files)"
          />
          <button
            type="submit"
            class="ai-send-btn"
            disabled={streaming() || !prompt().trim()}
            title="Send message"
          >
            <Send size={15} />
          </button>
        </div>
      </form>
    </div>
  );
}

function MessageBubble(props: {
  msg: ChatMessage;
  onOpenDiff: (file: string, original: string, modified: string) => void;
}) {
  const [reasonOpen, setReasonOpen] = createSignal(false);
  const [toolsOpen, setToolsOpen] = createSignal(false);
  const [summaryOpen, setSummaryOpen] = createSignal(false);

  const hasSummary = () =>
    props.msg.write_summary.length > 0 || props.msg.command_summary.length > 0;

  return (
    <div class={`chat-bubble ${props.msg.role}`}>
      <Show when={props.msg.reasoning}>
        <div class="ai-reasoning-bubble">
          <button
            type="button"
            class="ai-collapse-btn"
            onClick={() => setReasonOpen((v) => !v)}
          >
            <Brain size={12} />
            <span>Reasoning</span>
            {reasonOpen() ? <ChevronDown size={12} /> : <ChevronRight size={12} />}
          </button>
          <Show when={reasonOpen()}>
            <pre class="ai-reasoning-pre">{props.msg.reasoning}</pre>
          </Show>
        </div>
      </Show>

      <Show when={props.msg.tool_traces.length > 0}>
        <div class="ai-tools-bubble">
          <button
            type="button"
            class="ai-collapse-btn"
            onClick={() => setToolsOpen((v) => !v)}
          >
            <Wrench size={12} />
            <span>Tool Calls ({props.msg.tool_traces.length})</span>
            {toolsOpen() ? <ChevronDown size={12} /> : <ChevronRight size={12} />}
          </button>
          <Show when={toolsOpen()}>
            <div class="installed-list">
              <For each={props.msg.tool_traces}>
                {(t) => (
                  <div class="ai-tool-row">
                    <span>{t.detail}</span>
                    <Show when={t.write_record}>
                      {(w) => (
                        <button
                          type="button"
                          class="imperial-btn"
                          onClick={() =>
                            props.onOpenDiff(w().path, w().original, w().modified)
                          }
                        >
                          <FileDiff size={11} /> Diff
                        </button>
                      )}
                    </Show>
                  </div>
                )}
              </For>
            </div>
          </Show>
        </div>
      </Show>

      <pre class="chat-pre">{props.msg.content}</pre>

      <Show when={hasSummary()}>
        <div class="ai-summary-bubble">
          <button
            type="button"
            class="ai-collapse-btn"
            onClick={() => setSummaryOpen((v) => !v)}
          >
            <Terminal size={12} />
            <span>
              Run Summary ({props.msg.write_summary.length} writes,{" "}
              {props.msg.command_summary.length} cmds)
            </span>
            {summaryOpen() ? <ChevronDown size={12} /> : <ChevronRight size={12} />}
          </button>
          <Show when={summaryOpen()}>
            <div class="installed-list">
              <For each={props.msg.write_summary}>
                {(w) => (
                  <div class="ai-tool-row">
                    <span>Write: {w.path}</span>
                    <button
                      type="button"
                      class="imperial-btn"
                      onClick={() => props.onOpenDiff(w.path, w.original, w.modified)}
                    >
                      <FileDiff size={11} /> Diff
                    </button>
                  </div>
                )}
              </For>
              <For each={props.msg.command_summary}>
                {(c) => (
                  <div class="ai-tool-row">
                    <span>
                      $ {c.command} (exit {c.exit_code})
                    </span>
                  </div>
                )}
              </For>
            </div>
          </Show>
        </div>
      </Show>
    </div>
  );
}
