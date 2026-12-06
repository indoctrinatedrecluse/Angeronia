import { createSignal, For, Show } from "solid-js";
import {
  ChevronDown,
  ChevronRight,
  FileCode2,
  FileText,
  Folder,
  FolderOpen,
  Pencil,
  Trash2,
  Check,
  X,
} from "lucide-solid";

export interface WorkspaceNode {
  name: string;
  path: string;
  is_dir: boolean;
  children?: WorkspaceNode[] | null;
}

interface FileTreeProps {
  nodes: WorkspaceNode[];
  activePath: string | null;
  onSelectFile: (node: WorkspaceNode) => void;
  onRenameNode?: (node: WorkspaceNode, newName: string) => void;
  onDeleteNode?: (node: WorkspaceNode) => void;
  depth?: number;
}

export function FileTree(props: FileTreeProps) {
  return (
    <div class="codex-tree">
      <For each={props.nodes}>
        {(node) => (
          <TreeRow
            node={node}
            activePath={props.activePath}
            onSelectFile={props.onSelectFile}
            onRenameNode={props.onRenameNode}
            onDeleteNode={props.onDeleteNode}
            depth={props.depth ?? 0}
          />
        )}
      </For>
    </div>
  );
}

function TreeRow(props: {
  node: WorkspaceNode;
  activePath: string | null;
  onSelectFile: (node: WorkspaceNode) => void;
  onRenameNode?: (node: WorkspaceNode, newName: string) => void;
  onDeleteNode?: (node: WorkspaceNode) => void;
  depth: number;
}) {
  const [expanded, setExpanded] = createSignal(
    props.depth === 0 && props.node.name === "src"
  );
  const [renaming, setRenaming] = createSignal(false);
  const [draftName, setDraftName] = createSignal(props.node.name);
  const [confirmDelete, setConfirmDelete] = createSignal(false);
  const indent = `${10 + props.depth * 14}px`;

  const handleClick = () => {
    if (renaming()) return;
    if (props.node.is_dir) {
      setExpanded((prev) => !prev);
    } else {
      props.onSelectFile(props.node);
    }
  };

  const submitRename = (e: Event) => {
    e.preventDefault();
    const trimmed = draftName().trim();
    if (trimmed && trimmed !== props.node.name) {
      props.onRenameNode?.(props.node, trimmed);
    }
    setRenaming(false);
  };

  const isActive = () =>
    !props.node.is_dir && props.activePath === props.node.path;
  const isRust = () => props.node.name.endsWith(".rs");

  return (
    <div>
      <Show
        when={!renaming()}
        fallback={
          <form
            class="tree-rename-form"
            style={{ "padding-left": indent }}
            onSubmit={submitRename}
          >
            <input
              class="imperial-input"
              value={draftName()}
              onInput={(e) => setDraftName(e.currentTarget.value)}
            />
            <button type="submit" class="tab-close" title="Confirm rename">
              <Check size={12} />
            </button>
            <button
              type="button"
              class="tab-close"
              onClick={() => setRenaming(false)}
              title="Cancel"
            >
              <X size={12} />
            </button>
          </form>
        }
      >
        <div
          class={`tree-item-wrap ${isActive() ? "active" : ""}`}
          style={{ "padding-left": indent }}
        >
          <button
            type="button"
            class="tree-item-btn"
            onClick={handleClick}
            title={props.node.path}
          >
            <Show
              when={props.node.is_dir}
              fallback={
                isRust() ? (
                  <FileCode2 size={14} class="icon-rust" />
                ) : (
                  <FileText size={14} class="icon-file" />
                )
              }
            >
              {expanded() ? (
                <>
                  <ChevronDown size={13} />
                  <FolderOpen size={14} class="icon-folder" />
                </>
              ) : (
                <>
                  <ChevronRight size={13} />
                  <Folder size={14} class="icon-folder" />
                </>
              )}
            </Show>
            <span class="tree-label">{props.node.name}</span>
          </button>

          <div class="tree-row-actions">
            <Show
              when={!confirmDelete()}
              fallback={
                <>
                  <button
                    type="button"
                    class="tab-close danger-txt"
                    title="Confirm delete"
                    onClick={(e) => {
                      e.stopPropagation();
                      setConfirmDelete(false);
                      props.onDeleteNode?.(props.node);
                    }}
                  >
                    <Check size={12} />
                  </button>
                  <button
                    type="button"
                    class="tab-close"
                    title="Cancel"
                    onClick={(e) => {
                      e.stopPropagation();
                      setConfirmDelete(false);
                    }}
                  >
                    <X size={12} />
                  </button>
                </>
              }
            >
              <button
                type="button"
                class="tab-close"
                title="Rename"
                onClick={(e) => {
                  e.stopPropagation();
                  setDraftName(props.node.name);
                  setRenaming(true);
                }}
              >
                <Pencil size={11} />
              </button>
              <button
                type="button"
                class="tab-close"
                title="Delete"
                onClick={(e) => {
                  e.stopPropagation();
                  setConfirmDelete(true);
                }}
              >
                <Trash2 size={11} />
              </button>
            </Show>
          </div>
        </div>
      </Show>

      <Show when={props.node.is_dir && expanded() && props.node.children?.length}>
        <FileTree
          nodes={props.node.children!}
          activePath={props.activePath}
          onSelectFile={props.onSelectFile}
          onRenameNode={props.onRenameNode}
          onDeleteNode={props.onDeleteNode}
          depth={props.depth + 1}
        />
      </Show>
    </div>
  );
}
