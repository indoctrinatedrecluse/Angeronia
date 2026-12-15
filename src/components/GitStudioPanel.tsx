import { createEffect, createSignal, For, Show } from "solid-js";
import { invoke } from "@tauri-apps/api/core";
import { openUrl } from "@tauri-apps/plugin-opener";
import {
  GitBranch,
  GitCommitHorizontal,
  ArrowUp,
  ArrowDown,
  Plus,
  Minus,
  RotateCcw,
  RotateCw,
  ExternalLink,
  Play,
  Columns2,
  FileText,
} from "lucide-solid";

interface GitFileChange {
  path: string;
  status: string;
  staged: boolean;
}

interface GitOverview {
  is_repo: boolean;
  branch: string;
  branches: string[];
  changes: GitFileChange[];
  error?: string | null;
}

interface GitCommitNode {
  hash: string;
  short_hash: string;
  parents: string[];
  refs: string[];
  author: string;
  rel_time: string;
  subject: string;
  lane: number;
}

interface GhWorkflowRun {
  databaseId: number;
  displayTitle: string;
  name: string;
  status: string;
  conclusion?: string | null;
  headBranch: string;
  event: string;
  createdAt: string;
  url: string;
}

interface GhWorkflowDef {
  id: number;
  name: string;
  path: string;
  state: string;
}

interface GitStudioPanelProps {
  workspaceRoot: string;
  onOpenSideBySideDiff?: (file: string, original: string, modified: string) => void;
}

const LANE_COLORS = ["#f5d061", "#c084fc", "#38bdf8", "#34d399", "#fb923c", "#f472b6"];

export function GitStudioPanel(props: GitStudioPanelProps) {
  const [overview, setOverview] = createSignal<GitOverview | null>(null);
  const [graph, setGraph] = createSignal<GitCommitNode[]>([]);
  const [workflows, setWorkflows] = createSignal<GhWorkflowRun[]>([]);
  const [workflowDefs, setWorkflowDefs] = createSignal<GhWorkflowDef[]>([]);
  const [selectedDefId, setSelectedDefId] = createSignal<number>(0);
  const [runLogText, setRunLogText] = createSignal<string | null>(null);
  const [diffText, setDiffText] = createSignal<string | null>(null);
  const [diffFile, setDiffFile] = createSignal<string | null>(null);

  const [commitMsg, setCommitMsg] = createSignal("");
  const [newBranch, setNewBranch] = createSignal("");
  const [busy, setBusy] = createSignal(false);
  const [statusMsg, setStatusMsg] = createSignal<string | null>(null);
  const [errorMsg, setErrorMsg] = createSignal<string | null>(null);

  const refreshAll = async () => {
    const root = props.workspaceRoot;
    if (!root) return;
    setErrorMsg(null);
    try {
      const ov = await invoke<GitOverview>("annals_overview", { root });
      setOverview(ov);
      if (ov.is_repo) {
        const g = await invoke<GitCommitNode[]>("annals_graph", { root, limit: 30 });
        setGraph(g);
        invoke<GhWorkflowRun[]>("annals_gh_workflows", { root })
          .then(setWorkflows)
          .catch(() => setWorkflows([]));
        invoke<GhWorkflowDef[]>("annals_gh_workflow_defs", { root })
          .then((defs) => {
            setWorkflowDefs(defs);
            if (defs.length > 0 && selectedDefId() === 0) {
              setSelectedDefId(defs[0].id);
            }
          })
          .catch(() => setWorkflowDefs([]));
      }
    } catch (e) {
      setErrorMsg(String(e));
    }
  };

  createEffect(() => {
    void props.workspaceRoot;
    refreshAll();
  });

  const viewDiff = async (c: GitFileChange) => {
    try {
      const text = await invoke<string>("annals_diff", {
        root: props.workspaceRoot,
        file: c.path,
        staged: c.staged,
      });
      setDiffFile(c.path);
      setDiffText(text || "(empty diff or untracked file)");
    } catch (e) {
      setErrorMsg(String(e));
    }
  };

  const openSideDiff = async (file: string) => {
    try {
      const pair = await invoke<{ file: string; original: string; modified: string }>(
        "annals_diff_pair",
        { root: props.workspaceRoot, file }
      );
      props.onOpenSideBySideDiff?.(pair.file, pair.original, pair.modified);
    } catch (e) {
      setErrorMsg(String(e));
    }
  };

  const runAction = async (fn: () => Promise<unknown>, okText?: string) => {
    setBusy(true);
    setErrorMsg(null);
    setStatusMsg(null);
    try {
      await fn();
      if (okText) setStatusMsg(okText);
      await refreshAll();
    } catch (e) {
      setErrorMsg(String(e));
    } finally {
      setBusy(false);
    }
  };

  return (
    <div class="side-panel-stack">
      <div class="side-panel-toolbar">
        <span class="crest-subtitle">
          <GitBranch size={12} /> {overview()?.branch || "No Repo"}
        </span>
        <div class="badge-row">
          <button
            type="button"
            class="imperial-btn"
            disabled={busy() || !overview()?.is_repo}
            onClick={() =>
              runAction(
                () => invoke("annals_pull", { root: props.workspaceRoot }),
                "Pulled from remote"
              )
            }
            data-tip="git pull"
          >
            <ArrowDown size={12} /> Pull
          </button>
          <button
            type="button"
            class="imperial-btn primary"
            disabled={busy() || !overview()?.is_repo}
            onClick={() =>
              runAction(
                () => invoke("annals_push", { root: props.workspaceRoot }),
                "Pushed to remote"
              )
            }
            data-tip="git push"
          >
            <ArrowUp size={12} /> Push
          </button>
          <button type="button" class="imperial-btn" onClick={refreshAll}>
            <RotateCw size={12} />
          </button>
        </div>
      </div>

      <Show when={errorMsg()}>
        <div class="forum-banner error">{errorMsg()}</div>
      </Show>
      <Show when={statusMsg()}>
        <div class="forum-banner ok">{statusMsg()}</div>
      </Show>

      <Show when={overview()?.is_repo} fallback={<div class="ornate-card"><p>{overview()?.error || "Open a Git repository to use The Annals."}</p></div>}>
        {/* Branch Manager */}
        <div class="ornate-card">
          <h3>🌿 Branches</h3>
          <div class="forum-search-row">
            <select
              class="imperial-select"
              value={overview()?.branch}
              onChange={(e) =>
                runAction(
                  () =>
                    invoke("annals_checkout", {
                      root: props.workspaceRoot,
                      branch: e.currentTarget.value,
                      create: false,
                    }),
                  `Switched to ${e.currentTarget.value}`
                )
              }
            >
              <For each={overview()?.branches ?? []}>
                {(b) => <option value={b}>{b}</option>}
              </For>
            </select>
            <input
              class="imperial-input"
              placeholder="New branch..."
              value={newBranch()}
              onInput={(e) => setNewBranch(e.currentTarget.value)}
            />
            <button
              type="button"
              class="imperial-btn"
              disabled={!newBranch().trim()}
              onClick={() =>
                runAction(async () => {
                  await invoke("annals_checkout", {
                    root: props.workspaceRoot,
                    branch: newBranch().trim(),
                    create: true,
                  });
                  setNewBranch("");
                }, "Created & checked out branch")
              }
            >
              <Plus size={12} />
            </button>
          </div>
        </div>

        {/* Commit & Staging */}
        <div class="ornate-card">
          <h3>📜 Changes &amp; Commit</h3>
          <div class="forum-add-source">
            <input
              class="imperial-input"
              placeholder="Commit message..."
              value={commitMsg()}
              onInput={(e) => setCommitMsg(e.currentTarget.value)}
            />
            <button
              type="button"
              class="imperial-btn primary"
              disabled={busy() || !commitMsg().trim()}
              onClick={() =>
                runAction(async () => {
                  await invoke("annals_commit", {
                    root: props.workspaceRoot,
                    message: commitMsg(),
                  });
                  setCommitMsg("");
                }, "Committed staged changes")
              }
            >
              <GitCommitHorizontal size={13} /> Commit Staged
            </button>
          </div>

          <div class="installed-list">
            <For each={overview()?.changes ?? []}>
              {(ch) => (
                <div class="installed-row">
                  <button
                    type="button"
                    class="oracle-fn-link"
                    onClick={() => viewDiff(ch)}
                  >
                    <span class="gold-badge">{ch.staged ? `S:${ch.status}` : ch.status}</span>
                    <span class="tree-label">{ch.path}</span>
                  </button>
                  <div class="badge-row">
                    <Show
                      when={!ch.staged}
                      fallback={
                        <button
                          type="button"
                          class="tab-close"
                          title="Unstage"
                          onClick={() =>
                            runAction(() =>
                              invoke("annals_unstage", {
                                root: props.workspaceRoot,
                                file: ch.path,
                              })
                            )
                          }
                        >
                          <Minus size={12} />
                        </button>
                      }
                    >
                      <button
                        type="button"
                        class="tab-close"
                        title="Stage"
                        onClick={() =>
                          runAction(() =>
                            invoke("annals_stage", {
                              root: props.workspaceRoot,
                              file: ch.path,
                            })
                          )
                        }
                      >
                        <Plus size={12} />
                      </button>
                      <button
                        type="button"
                        class="tab-close"
                        title="Discard changes"
                        onClick={() =>
                          runAction(() =>
                            invoke("annals_discard", {
                              root: props.workspaceRoot,
                              file: ch.path,
                            })
                          )
                        }
                      >
                        <RotateCcw size={12} />
                      </button>
                    </Show>
                  </div>
                </div>
              )}
            </For>
          </div>
        </div>

        {/* Diff Viewer */}
        <Show when={diffText()}>
          <div class="ornate-card">
            <div class="oracle-card-head">
              <h3>Diff: {diffFile()}</h3>
              <Show when={diffFile() && props.onOpenSideBySideDiff}>
                <button
                  type="button"
                  class="imperial-btn"
                  onClick={() => openSideDiff(diffFile()!)}
                >
                  <Columns2 size={12} /> Side-by-Side
                </button>
              </Show>
            </div>
            <pre class="oracle-stdout">{diffText()}</pre>
          </div>
        </Show>

        {/* Visual SVG Git Graph */}
        <div class="ornate-card">
          <h3>🕸️ Visual Git Graph</h3>
          <div class="git-graph-list">
            <For each={graph()}>
              {(node) => {
                const color = LANE_COLORS[node.lane % LANE_COLORS.length];
                return (
                  <div class="git-graph-row">
                    <svg width="64" height="24" class="git-lane-svg">
                      <line
                        x1={10 + node.lane * 10}
                        y1="0"
                        x2={10 + node.lane * 10}
                        y2="24"
                        stroke={color}
                        stroke-width="2"
                      />
                      <circle
                        cx={10 + node.lane * 10}
                        cy="12"
                        r="4.5"
                        fill={color}
                        stroke="#090610"
                        stroke-width="1.5"
                      />
                    </svg>
                    <div class="git-commit-meta">
                      <div class="git-commit-top">
                        <code>{node.short_hash}</code>
                        <For each={node.refs.slice(0, 2)}>
                          {(r) => <span class="gold-badge">{r}</span>}
                        </For>
                      </div>
                      <div class="git-commit-subj">{node.subject}</div>
                      <div class="crest-subtitle">
                        {node.author} • {node.rel_time}
                      </div>
                    </div>
                  </div>
                );
              }}
            </For>
          </div>
        </div>

        {/* GitHub Actions Workflow Control */}
        <div class="ornate-card">
          <h3>⚡ GitHub Actions</h3>
          <Show when={workflowDefs().length > 0}>
            <div class="forum-search-row" style={{ "margin-bottom": "8px" }}>
              <select
                class="imperial-select"
                value={selectedDefId()}
                onChange={(e) => setSelectedDefId(Number(e.currentTarget.value))}
              >
                <For each={workflowDefs()}>
                  {(d) => <option value={d.id}>{d.name}</option>}
                </For>
              </select>
              <button
                type="button"
                class="imperial-btn primary"
                disabled={busy() || !selectedDefId()}
                onClick={() =>
                  runAction(
                    () =>
                      invoke("annals_gh_dispatch", {
                        root: props.workspaceRoot,
                        workflowId: selectedDefId(),
                        branch: overview()?.branch || "",
                      }),
                    "Dispatched workflow run"
                  )
                }
              >
                <Play size={12} /> Dispatch
              </button>
            </div>
          </Show>
          <Show
            when={workflows().length > 0}
            fallback={
              <p>
                No workflow runs found (or <code>gh</code> CLI is not authenticated).
              </p>
            }
          >
            <div class="installed-list">
              <For each={workflows()}>
                {(wf) => (
                  <div class="installed-row">
                    <div>
                      <strong>{wf.name}</strong>{" "}
                      <span class="gold-badge">
                        {wf.conclusion || wf.status}
                      </span>
                      <div class="crest-subtitle">
                        {wf.headBranch} • {wf.displayTitle}
                      </div>
                    </div>
                    <div class="badge-row">
                      <button
                        type="button"
                        class="tab-close"
                        title="View run logs"
                        onClick={() =>
                          invoke<string>("annals_gh_run_logs", {
                            root: props.workspaceRoot,
                            runId: wf.databaseId,
                          })
                            .then(setRunLogText)
                            .catch((err) => setErrorMsg(String(err)))
                        }
                      >
                        <FileText size={12} />
                      </button>
                      <button
                        type="button"
                        class="tab-close"
                        title="Rerun workflow"
                        onClick={() =>
                          runAction(
                            () =>
                              invoke("annals_gh_rerun", {
                                root: props.workspaceRoot,
                                runId: wf.databaseId,
                              }),
                            `Rerunning #${wf.databaseId}`
                          )
                        }
                      >
                        <Play size={12} />
                      </button>
                      <button
                        type="button"
                        class="tab-close"
                        title="Open in browser"
                        onClick={() => openUrl(wf.url).catch(() => {})}
                      >
                        <ExternalLink size={12} />
                      </button>
                    </div>
                  </div>
                )}
              </For>
            </div>
          </Show>
          <Show when={runLogText()}>
            <pre class="oracle-stdout">{runLogText()}</pre>
          </Show>
        </div>

        {/* Stash, Worktrees & PRs */}
        <div class="ornate-card">
          <h3>🧰 Stash, Worktrees &amp; Pull Requests</h3>
          <div class="badge-row">
            <button
              type="button"
              class="imperial-btn"
              disabled={busy()}
              onClick={() =>
                runAction(async () => {
                  const res = await invoke<string>("annals_stash_action", {
                    root: props.workspaceRoot,
                    action: "push",
                    message: commitMsg() || null,
                  });
                  setRunLogText(res);
                }, "Stashed changes")
              }
            >
              Stash Push
            </button>
            <button
              type="button"
              class="imperial-btn"
              disabled={busy()}
              onClick={() =>
                runAction(async () => {
                  const res = await invoke<string>("annals_stash_action", {
                    root: props.workspaceRoot,
                    action: "pop",
                    message: null,
                  });
                  setRunLogText(res);
                }, "Popped stash")
              }
            >
              Stash Pop
            </button>
            <button
              type="button"
              class="imperial-btn"
              disabled={busy()}
              onClick={() =>
                runAction(async () => {
                  const res = await invoke<string>("annals_stash_action", {
                    root: props.workspaceRoot,
                    action: "list",
                    message: null,
                  });
                  setRunLogText(res);
                })
              }
            >
              Stash List
            </button>
            <button
              type="button"
              class="imperial-btn"
              disabled={busy()}
              onClick={() =>
                runAction(async () => {
                  const res = await invoke<string>("annals_worktree_list", {
                    root: props.workspaceRoot,
                  });
                  setRunLogText(res);
                })
              }
            >
              Worktrees
            </button>
            <button
              type="button"
              class="imperial-btn"
              disabled={busy()}
              onClick={() =>
                runAction(async () => {
                  const res = await invoke<string>("annals_gh_pr_list", {
                    root: props.workspaceRoot,
                  });
                  setRunLogText(res);
                })
              }
            >
              GH PRs
            </button>
          </div>
        </div>
      </Show>
    </div>
  );
}
