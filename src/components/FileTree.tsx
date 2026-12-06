import { createSignal, For, Show } from "solid-js";
import {
  ChevronDown,
  ChevronRight,
  FileCode2,
  FileText,
  Folder,
  FolderOpen,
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
  depth: number;
}) {
  const [expanded, setExpanded] = createSignal(props.depth === 0 && props.node.name === "src");
  const indent = `${10 + props.depth * 14}px`;

  const handleClick = () => {
    if (props.node.is_dir) {
      setExpanded((prev) => !prev);
    } else {
      props.onSelectFile(props.node);
    }
  };

  const isActive = () => !props.node.is_dir && props.activePath === props.node.path;
  const isRust = () => props.node.name.endsWith(".rs");

  return (
    <div>
      <button
        type="button"
        class={`tree-item ${isActive() ? "active" : ""}`}
        style={{ "padding-left": indent }}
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

      <Show when={props.node.is_dir && expanded() && props.node.children?.length}>
        <FileTree
          nodes={props.node.children!}
          activePath={props.activePath}
          onSelectFile={props.onSelectFile}
          depth={props.depth + 1}
        />
      </Show>
    </div>
  );
}
