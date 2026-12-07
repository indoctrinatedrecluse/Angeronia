import { createEffect, onCleanup, onMount } from "solid-js";
import { MergeView } from "@codemirror/merge";
import { EditorView, lineNumbers } from "@codemirror/view";
import { EditorState } from "@codemirror/state";
import { rust } from "@codemirror/lang-rust";
import { X } from "lucide-solid";

interface DiffViewProps {
  file: string;
  original: string;
  modified: string;
  onApplyModified?: (file: string, modified: string) => void;
  onClose: () => void;
}

const diffTheme = EditorView.theme(
  {
    "&": {
      backgroundColor: "rgba(10, 7, 17, 0.72)",
      color: "#f3ead8",
      fontSize: "13px",
      fontFamily: "'JetBrains Mono', 'Fira Code', monospace",
    },
    ".cm-gutters": {
      backgroundColor: "rgba(8, 5, 14, 0.8)",
      color: "#7c6b8e",
      borderRight: "1px solid rgba(229, 184, 75, 0.2)",
    },
  },
  { dark: true }
);

export function DiffView(props: DiffViewProps) {
  let hostRef: HTMLDivElement | undefined;
  let mergeView: MergeView | undefined;

  const buildMerge = () => {
    if (!hostRef) return;
    mergeView?.destroy();
    const isRust = props.file.endsWith(".rs");
    const exts = [lineNumbers(), diffTheme, EditorState.readOnly.of(true)];
    if (isRust) exts.push(rust());

    mergeView = new MergeView({
      a: { doc: props.original, extensions: exts },
      b: { doc: props.modified, extensions: exts },
      parent: hostRef,
    });
  };

  onMount(buildMerge);
  createEffect(() => {
    void props.file;
    void props.original;
    void props.modified;
    buildMerge();
  });
  onCleanup(() => mergeView?.destroy());

  return (
    <div class="diff-stage">
      <div class="diff-header">
        <span>
          ⚖️ Side-by-Side Diff: <strong>{props.file}</strong>
        </span>
        <div class="badge-row" style={{ margin: 0 }}>
          {props.onApplyModified && (
            <button
              type="button"
              class="imperial-btn primary"
              onClick={() => props.onApplyModified?.(props.file, props.modified)}
            >
              Apply Change to Editor
            </button>
          )}
          <button type="button" class="imperial-btn" onClick={props.onClose}>
          <X size={12} /> Close Diff
        </button>
        </div>
      </div>
      <div class="diff-host" ref={hostRef} />
    </div>
  );
}
