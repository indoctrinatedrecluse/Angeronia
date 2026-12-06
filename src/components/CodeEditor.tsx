import { createEffect, onCleanup, onMount } from "solid-js";
import { EditorState } from "@codemirror/state";
import {
  EditorView,
  keymap,
  lineNumbers,
  highlightActiveLine,
  highlightActiveLineGutter,
} from "@codemirror/view";
import { defaultKeymap, history, historyKeymap } from "@codemirror/commands";
import { rust } from "@codemirror/lang-rust";
import {
  bracketMatching,
  HighlightStyle,
  syntaxHighlighting,
} from "@codemirror/language";
import { tags } from "@lezer/highlight";

export interface JumpTarget {
  line: number;
  column?: number;
  nonce: number;
}

interface CodeEditorProps {
  filePath: string;
  value: string;
  jumpTo?: JumpTarget;
  onChange?: (value: string) => void;
  onSave?: () => void;
}

const imperialRomanTheme = EditorView.theme(
  {
    "&": {
      height: "100%",
      backgroundColor: "#0e0a16",
      color: "#f3ead8",
      fontSize: "14px",
      fontFamily: "'JetBrains Mono', 'Fira Code', 'Cascadia Code', monospace",
    },
    ".cm-content": {
      caretColor: "#f5d061",
      padding: "16px 0",
    },
    ".cm-cursor, .cm-dropCursor": {
      borderLeftColor: "#f5d061",
      borderLeftWidth: "2px",
    },
    "&.cm-focused .cm-selectionBackground, .cm-selectionBackground, .cm-content ::selection":
      {
        backgroundColor: "rgba(147, 51, 234, 0.35)",
      },
    ".cm-gutters": {
      backgroundColor: "#090610",
      color: "#7c6b8e",
      borderRight: "1px solid rgba(229, 184, 75, 0.22)",
      paddingRight: "6px",
    },
    ".cm-activeLineGutter": {
      backgroundColor: "rgba(229, 184, 75, 0.14)",
      color: "#f5d061",
    },
    ".cm-activeLine": {
      backgroundColor: "rgba(126, 34, 206, 0.14)",
    },
    ".cm-matchingBracket": {
      backgroundColor: "rgba(229, 184, 75, 0.25)",
      outline: "1px solid #e5b84b",
    },
  },
  { dark: true }
);

const imperialHighlightStyle = HighlightStyle.define([
  { tag: tags.keyword, color: "#d977ff", fontWeight: "600" },
  { tag: tags.controlKeyword, color: "#f472b6", fontWeight: "600" },
  { tag: tags.typeName, color: "#f5d061" },
  { tag: tags.function(tags.variableName), color: "#fbbf24" },
  { tag: tags.macroName, color: "#fb923c", fontWeight: "600" },
  { tag: tags.string, color: "#86efac" },
  { tag: tags.number, color: "#fca5a5" },
  { tag: tags.comment, color: "#7f7094", fontStyle: "italic" },
  { tag: tags.operator, color: "#e5b84b" },
  { tag: tags.punctuation, color: "#c4b5d6" },
  { tag: tags.attributeName, color: "#38bdf8" },
]);

export function CodeEditor(props: CodeEditorProps) {
  let containerRef: HTMLDivElement | undefined;
  let view: EditorView | undefined;
  let currentLoadedPath = "";

  const buildState = (doc: string, filePath: string) => {
    const isRust = filePath.endsWith(".rs");
    const extensions = [
      lineNumbers(),
      highlightActiveLineGutter(),
      highlightActiveLine(),
      history(),
      bracketMatching(),
      imperialRomanTheme,
      syntaxHighlighting(imperialHighlightStyle),
      keymap.of([
        {
          key: "Mod-s",
          run: () => {
            props.onSave?.();
            return true;
          },
        },
        ...defaultKeymap,
        ...historyKeymap,
      ]),
      EditorView.updateListener.of((update) => {
        if (update.docChanged) {
          props.onChange?.(update.state.doc.toString());
        }
      }),
    ];

    if (isRust) {
      extensions.push(rust());
    }

    return EditorState.create({ doc, extensions });
  };

  onMount(() => {
    if (!containerRef) return;
    currentLoadedPath = props.filePath;
    view = new EditorView({
      state: buildState(props.value, props.filePath),
      parent: containerRef,
    });
  });

  createEffect(() => {
    const nextPath = props.filePath;
    const nextVal = props.value;
    if (!view) return;

    if (nextPath !== currentLoadedPath) {
      currentLoadedPath = nextPath;
      view.setState(buildState(nextVal, nextPath));
    } else if (view.state.doc.toString() !== nextVal) {
      view.dispatch({
        changes: { from: 0, to: view.state.doc.length, insert: nextVal },
      });
    }
  });

  createEffect(() => {
    const target = props.jumpTo;
    if (!target || !view) return;
    const clampedLine = Math.max(
      1,
      Math.min(target.line, view.state.doc.lines)
    );
    const lineInfo = view.state.doc.line(clampedLine);
    const colOffset = Math.max(0, (target.column ?? 1) - 1);
    const pos = Math.min(lineInfo.from + colOffset, lineInfo.to);
    view.dispatch({
      selection: { anchor: pos },
      effects: EditorView.scrollIntoView(pos, { y: "center" }),
    });
    view.focus();
  });

  onCleanup(() => {
    view?.destroy();
  });

  return <div class="code-editor-host" ref={containerRef} />;
}
