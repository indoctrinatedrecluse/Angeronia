import { onCleanup, onMount } from "solid-js";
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

interface CodeEditorProps {
  initialCode: string;
  onChange?: (value: string) => void;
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
      backgroundColor: "rgba(229, 184, 75, 0.12)",
      color: "#f5d061",
    },
    ".cm-activeLine": {
      backgroundColor: "rgba(126, 34, 206, 0.12)",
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

  onMount(() => {
    if (!containerRef) return;

    const state = EditorState.create({
      doc: props.initialCode,
      extensions: [
        lineNumbers(),
        highlightActiveLineGutter(),
        highlightActiveLine(),
        history(),
        bracketMatching(),
        rust(),
        imperialRomanTheme,
        syntaxHighlighting(imperialHighlightStyle),
        keymap.of([...defaultKeymap, ...historyKeymap]),
        EditorView.updateListener.of((update) => {
          if (update.docChanged && props.onChange) {
            props.onChange(update.state.doc.toString());
          }
        }),
      ],
    });

    view = new EditorView({
      state,
      parent: containerRef,
    });
  });

  onCleanup(() => {
    view?.destroy();
  });

  return <div class="code-editor-host" ref={containerRef} />;
}
