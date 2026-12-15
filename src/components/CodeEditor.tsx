import { createEffect, createSignal, For, onCleanup, onMount, Show } from "solid-js";
import { invoke } from "@tauri-apps/api/core";
import { Compartment, EditorState, StateEffect, StateField } from "@codemirror/state";
import {
  crosshairCursor,
  Decoration,
  DecorationSet,
  drawSelection,
  dropCursor,
  EditorView,
  gutter,
  GutterMarker,
  highlightWhitespace,
  hoverTooltip,
  keymap,
  lineNumbers,
  highlightActiveLine,
  highlightActiveLineGutter,
  rectangularSelection,
  scrollPastEnd,
  WidgetType,
} from "@codemirror/view";
import {
  copyLineDown,
  defaultKeymap,
  history,
  historyKeymap,
  indentWithTab,
  moveLineDown,
  moveLineUp,
  toggleComment,
} from "@codemirror/commands";
import { rust } from "@codemirror/lang-rust";
import {
  bracketMatching,
  codeFolding,
  defaultHighlightStyle,
  foldGutter,
  foldKeymap,
  HighlightStyle,
  indentOnInput,
  StreamLanguage,
  syntaxHighlighting,
} from "@codemirror/language";
import {
  autocompletion,
  closeBrackets,
  closeBracketsKeymap,
  CompletionContext,
} from "@codemirror/autocomplete";
import {
  highlightSelectionMatches,
  search,
  searchKeymap,
  selectNextOccurrence,
} from "@codemirror/search";
import { c, cpp } from "@codemirror/legacy-modes/mode/clike";
import { clojure } from "@codemirror/legacy-modes/mode/clojure";
import { css } from "@codemirror/legacy-modes/mode/css";
import { diff } from "@codemirror/legacy-modes/mode/diff";
import { dockerFile } from "@codemirror/legacy-modes/mode/dockerfile";
import { erlang } from "@codemirror/legacy-modes/mode/erlang";
import { fortran } from "@codemirror/legacy-modes/mode/fortran";
import { gas } from "@codemirror/legacy-modes/mode/gas";
import { go } from "@codemirror/legacy-modes/mode/go";
import { haskell } from "@codemirror/legacy-modes/mode/haskell";
import { javascript, json, typescript } from "@codemirror/legacy-modes/mode/javascript";
import { lua } from "@codemirror/legacy-modes/mode/lua";
import { perl } from "@codemirror/legacy-modes/mode/perl";
import { protobuf } from "@codemirror/legacy-modes/mode/protobuf";
import { python } from "@codemirror/legacy-modes/mode/python";
import { shell } from "@codemirror/legacy-modes/mode/shell";
import { sqlite } from "@codemirror/legacy-modes/mode/sql";
import { toml } from "@codemirror/legacy-modes/mode/toml";
import { wast } from "@codemirror/legacy-modes/mode/wast";
import { xml } from "@codemirror/legacy-modes/mode/xml";
import { yaml } from "@codemirror/legacy-modes/mode/yaml";
import { Diagnostic, lintGutter, setDiagnostics } from "@codemirror/lint";
import { tags } from "@lezer/highlight";

export interface EditorDiagnostic {
  level: string;
  message: string;
  line?: number;
  column?: number;
}

export interface OracleInlinePreview {
  snippetId: string;
  endLine: number;
  success: boolean;
  timedOut: boolean;
  stdout: string;
  stderr: string;
  visualHtml?: string | null;
  durationMs: number;
}

class OracleInlineWidget extends WidgetType {
  constructor(readonly item: OracleInlinePreview) {
    super();
  }

  eq(other: OracleInlineWidget) {
    return (
      this.item.snippetId === other.item.snippetId &&
      this.item.durationMs === other.item.durationMs &&
      this.item.stdout === other.item.stdout &&
      this.item.stderr === other.item.stderr &&
      this.item.visualHtml === other.item.visualHtml
    );
  }

  toDOM() {
    const wrap = document.createElement("div");
    wrap.className = `cm-oracle-inline ${this.item.success ? "ok" : "err"}`;

    const head = document.createElement("div");
    head.className = "cm-oracle-inline-head";
    head.textContent = this.item.timedOut
      ? `🔮 Oracle Timed Out (${this.item.durationMs} ms)`
      : this.item.success
        ? `🔮 Oracle Output (${this.item.durationMs} ms)`
        : `🔮 Oracle Error (${this.item.durationMs} ms)`;
    wrap.appendChild(head);

    if (this.item.visualHtml) {
      const frame = document.createElement("iframe");
      frame.className = "cm-oracle-iframe";
      frame.setAttribute("sandbox", "allow-scripts");
      frame.srcdoc = this.item.visualHtml;
      wrap.appendChild(frame);
    }

    const bodyText = this.item.success ? this.item.stdout : this.item.stderr;
    if (bodyText.trim()) {
      const pre = document.createElement("pre");
      pre.className = "cm-oracle-inline-pre";
      pre.textContent = bodyText.trim();
      wrap.appendChild(pre);
    }

    return wrap;
  }

  ignoreEvent() {
    return true;
  }
}

class BreakpointMarker extends GutterMarker {
  toDOM() {
    const dot = document.createElement("span");
    dot.className = "cm-bp-dot";
    dot.textContent = "●";
    return dot;
  }
}

const bpMarker = new BreakpointMarker();
const setBreakpointsEffect = StateEffect.define<number[]>();

const breakpointState = StateField.define<number[]>({
  create: () => [],
  update(lines, tr) {
    for (const ef of tr.effects) {
      if (ef.is(setBreakpointsEffect)) return ef.value;
    }
    return lines;
  },
});

class CoverageMarker extends GutterMarker {
  constructor(readonly covered: boolean) {
    super();
  }
  toDOM() {
    const bar = document.createElement("span");
    bar.className = this.covered ? "cm-cov-hit" : "cm-cov-miss";
    bar.textContent = "▎";
    return bar;
  }
}

const covHitMarker = new CoverageMarker(true);
const covMissMarker = new CoverageMarker(false);

interface CoverageLinesPayload {
  covered: number[];
  uncovered: number[];
}

const setCoverageEffect = StateEffect.define<CoverageLinesPayload>();

const coverageState = StateField.define<CoverageLinesPayload>({
  create: () => ({ covered: [], uncovered: [] }),
  update(prev, tr) {
    for (const ef of tr.effects) {
      if (ef.is(setCoverageEffect)) return ef.value;
    }
    return prev;
  },
});

class GitDiffMarker extends GutterMarker {
  constructor(readonly kind: "add" | "mod" | "del") {
    super();
  }
  toDOM() {
    const bar = document.createElement("span");
    bar.className = `cm-git-${this.kind}`;
    bar.textContent = this.kind === "del" ? "▸" : "▎";
    return bar;
  }
}

const gitAddMarker = new GitDiffMarker("add");
const gitModMarker = new GitDiffMarker("mod");
const gitDelMarker = new GitDiffMarker("del");

export interface GitDiffHunksPayload {
  added: number[];
  modified: number[];
  deleted: number[];
}

const setGitHunksEffect = StateEffect.define<GitDiffHunksPayload>();

const gitHunksState = StateField.define<GitDiffHunksPayload>({
  create: () => ({ added: [], modified: [], deleted: [] }),
  update(prev, tr) {
    for (const ef of tr.effects) {
      if (ef.is(setGitHunksEffect)) return ef.value;
    }
    return prev;
  },
});

class InlayHintWidget extends WidgetType {
  constructor(readonly label: string) {
    super();
  }
  eq(other: InlayHintWidget) {
    return this.label === other.label;
  }
  toDOM() {
    const span = document.createElement("span");
    span.className = "cm-inlay-hint";
    span.textContent = this.label;
    return span;
  }
}

const setInlayHintsEffect = StateEffect.define<LspInlayHint[]>();

const inlayHintsField = StateField.define<DecorationSet>({
  create: () => Decoration.none,
  update(deco, tr) {
    for (const ef of tr.effects) {
      if (ef.is(setInlayHintsEffect)) {
        const doc = tr.state.doc;
        const widgets = ef.value
          .filter((h) => h.line >= 1 && h.line <= doc.lines)
          .map((h) => {
            const lineInfo = doc.line(h.line);
            const pos = Math.min(lineInfo.from + h.character, lineInfo.to);
            return {
              pos,
              deco: Decoration.widget({
                widget: new InlayHintWidget(h.label),
                side: 1,
              }).range(pos),
            };
          })
          .sort((a, b) => a.pos - b.pos)
          .map((x) => x.deco);
        return Decoration.set(widgets, true);
      }
    }
    return deco.map(tr.changes);
  },
  provide: (f) => EditorView.decorations.from(f),
});

const setOracleInlineEffect = StateEffect.define<OracleInlinePreview[]>();

const oracleInlineField = StateField.define<DecorationSet>({
  create: () => Decoration.none,
  update(deco, tr) {
    for (const ef of tr.effects) {
      if (ef.is(setOracleInlineEffect)) {
        const doc = tr.state.doc;
        const widgets = ef.value
          .filter((item) => item.endLine >= 1 && item.endLine <= doc.lines)
          .sort((a, b) => a.endLine - b.endLine)
          .map((item) => {
            const lineEnd = doc.line(item.endLine).to;
            return Decoration.widget({
              widget: new OracleInlineWidget(item),
              side: 1,
              block: true,
            }).range(lineEnd);
          });
        return Decoration.set(widgets, true);
      }
    }
    return deco.map(tr.changes);
  },
  provide: (f) => EditorView.decorations.from(f),
});

export interface JumpTarget {
  line: number;
  column?: number;
  nonce: number;
}

interface LspCompletionItem {
  label: string;
  detail?: string;
  kind?: number;
  insert_text?: string;
}

interface LspLocation {
  path: string;
  line: number;
  column: number;
}

interface LspInlayHint {
  line: number;
  character: number;
  label: string;
  kind?: number;
}

interface LspTextEdit {
  path: string;
  start_line: number;
  start_character: number;
  end_line: number;
  end_character: number;
  new_text: string;
}

interface LspCodeAction {
  title: string;
  kind?: string;
  edits: LspTextEdit[];
}

export const SUPPORTED_LANGUAGES = [
  "rust",
  "typescript",
  "javascript",
  "python",
  "cpp",
  "c",
  "go",
  "zig",
  "nim",
  "gleam",
  "elixir",
  "haskell",
  "ocaml",
  "erlang",
  "clojure",
  "lua",
  "fortran",
  "perl",
  "sql",
  "toml",
  "yaml",
  "json",
  "html",
  "css",
  "shell",
  "dockerfile",
  "protobuf",
  "assembly",
  "wat",
  "diff",
] as const;

function resolveLanguageExtension(filePath: string, overrideLang?: string) {
  const ext = filePath.split(".").pop()?.toLowerCase() ?? "";
  const base = filePath.split(/[/\\]/).pop()?.toLowerCase() ?? "";
  const lang = overrideLang || (base === "dockerfile" ? "dockerfile" : ext);
  switch (lang) {
    case "rs":
    case "rust":
      return rust();
    case "ts":
    case "tsx":
    case "typescript":
      return StreamLanguage.define(typescript);
    case "js":
    case "jsx":
    case "mjs":
    case "javascript":
      return StreamLanguage.define(javascript);
    case "json":
      return StreamLanguage.define(json);
    case "py":
    case "pyi":
    case "python":
      return StreamLanguage.define(python);
    case "c":
    case "h":
      return StreamLanguage.define(c);
    case "cpp":
    case "hpp":
    case "cc":
    case "cxx":
    case "zig":
    case "nim":
    case "gleam":
      return StreamLanguage.define(cpp);
    case "go":
      return StreamLanguage.define(go);
    case "hs":
    case "lhs":
    case "haskell":
    case "ocaml":
    case "ml":
    case "mli":
      return StreamLanguage.define(haskell);
    case "erl":
    case "hrl":
    case "erlang":
    case "ex":
    case "exs":
    case "elixir":
      return StreamLanguage.define(erlang);
    case "clj":
    case "cljs":
    case "cljc":
    case "clojure":
      return StreamLanguage.define(clojure);
    case "lua":
      return StreamLanguage.define(lua);
    case "f90":
    case "f95":
    case "f03":
    case "f":
    case "fortran":
      return StreamLanguage.define(fortran);
    case "pl":
    case "pm":
    case "perl":
      return StreamLanguage.define(perl);
    case "sql":
      return StreamLanguage.define(sqlite);
    case "toml":
      return StreamLanguage.define(toml);
    case "yaml":
    case "yml":
      return StreamLanguage.define(yaml);
    case "html":
    case "htm":
    case "xml":
    case "svg":
      return StreamLanguage.define(xml);
    case "css":
    case "scss":
      return StreamLanguage.define(css);
    case "sh":
    case "bash":
    case "zsh":
    case "ps1":
    case "shell":
      return StreamLanguage.define(shell);
    case "dockerfile":
      return StreamLanguage.define(dockerFile);
    case "proto":
    case "protobuf":
      return StreamLanguage.define(protobuf);
    case "s":
    case "asm":
    case "assembly":
      return StreamLanguage.define(gas);
    case "wat":
    case "wast":
      return StreamLanguage.define(wast);
    case "diff":
    case "patch":
      return StreamLanguage.define(diff);
    default:
      return null;
  }
}

export interface LspReferenceItem {
  path: string;
  line: number;
  column: number;
  preview: string;
}

export interface EditorTelemetry {
  line: number;
  col: number;
  selectedChars: number;
  eol: "LF" | "CRLF";
  lineCount: number;
}

interface StickyBreadcrumb {
  kind: string;
  name: string;
  line: number;
}

interface CodeEditorProps {
  filePath: string;
  value: string;
  languageOverride?: string;
  lspActive?: boolean;
  wordWrap?: boolean;
  showWhitespace?: boolean;
  openGotoLineSeq?: number;
  diagnostics?: EditorDiagnostic[];
  oraclePreviews?: OracleInlinePreview[];
  breakpointLines?: number[];
  bookmarkLines?: number[];
  coveredLines?: number[];
  uncoveredLines?: number[];
  gitHunks?: GitDiffHunksPayload;
  activeBlame?: string | null;
  insertTextSignal?: { seq: number; text: string };
  jumpTo?: JumpTarget;
  onChange?: (value: string) => void;
  onSave?: () => void;
  onFormatRequest?: () => void;
  onToggleBreakpoint?: (line: number) => void;
  onToggleBookmark?: (line: number) => void;
  onCursorLineChange?: (line: number) => void;
  onTelemetryChange?: (telemetry: EditorTelemetry) => void;
  onToggleWordWrap?: () => void;
  onShowReferences?: (refs: LspReferenceItem[]) => void;
  onWorkspaceModified?: () => void;
  onGotoLocation?: (path: string, line: number, column: number) => void;
  onCopyText?: (text: string) => void;
}

const imperialRomanTheme = EditorView.theme(
  {
    "&": {
      height: "100%",
      backgroundColor: "rgba(10, 7, 17, 0.64)",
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
      backgroundColor: "rgba(8, 5, 14, 0.72)",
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
    ".cm-tooltip": {
      backgroundColor: "#140e22",
      border: "1px solid #e5b84b",
      color: "#f3ead8",
      borderRadius: "6px",
      padding: "6px 10px",
      maxWidth: "480px",
      fontSize: "12px",
    },
  },
  { dark: true }
);

const imperialHighlightStyle = HighlightStyle.define([
  { tag: tags.keyword, color: "#d977ff", fontWeight: "600" },
  { tag: tags.definitionKeyword, color: "#c084fc", fontWeight: "600" },
  { tag: tags.moduleKeyword, color: "#a78bfa", fontWeight: "600" },
  { tag: tags.modifier, color: "#f472b6", fontWeight: "600" },
  { tag: tags.operatorKeyword, color: "#e879f9", fontWeight: "600" },
  { tag: tags.controlKeyword, color: "#fb7185", fontWeight: "600" },
  { tag: tags.self, color: "#fda4af", fontStyle: "italic" },
  { tag: tags.bool, color: "#fca5a5", fontWeight: "600" },
  { tag: tags.typeName, color: "#f5d061" },
  { tag: tags.standard(tags.typeName), color: "#fde047" },
  { tag: tags.namespace, color: "#93c5fd" },
  { tag: tags.variableName, color: "#f3ead8" },
  { tag: tags.definition(tags.variableName), color: "#fde68a" },
  { tag: tags.special(tags.variableName), color: "#38bdf8", fontStyle: "italic" },
  { tag: tags.function(tags.variableName), color: "#fbbf24" },
  { tag: tags.function(tags.definition(tags.variableName)), color: "#fcd34d", fontWeight: "600" },
  { tag: tags.propertyName, color: "#cbd5e1" },
  { tag: tags.function(tags.propertyName), color: "#fbbf24" },
  { tag: tags.labelName, color: "#38bdf8" },
  { tag: tags.macroName, color: "#fb923c", fontWeight: "600" },
  { tag: tags.string, color: "#86efac" },
  { tag: tags.special(tags.string), color: "#4ade80" },
  { tag: tags.character, color: "#86efac" },
  { tag: tags.number, color: "#fca5a5" },
  { tag: tags.comment, color: "#8b7ca3", fontStyle: "italic" },
  { tag: tags.lineComment, color: "#8b7ca3", fontStyle: "italic" },
  { tag: tags.blockComment, color: "#8b7ca3", fontStyle: "italic" },
  { tag: tags.docComment, color: "#a799bd", fontStyle: "italic" },
  { tag: tags.operator, color: "#e5b84b" },
  { tag: tags.updateOperator, color: "#e5b84b" },
  { tag: tags.punctuation, color: "#c4b5d6" },
  { tag: tags.meta, color: "#38bdf8" },
  { tag: tags.attributeName, color: "#38bdf8" },
  { tag: tags.heading, color: "#f5d061", fontWeight: "700" },
  { tag: tags.link, color: "#60a5fa", textDecoration: "underline" },
  { tag: tags.emphasis, fontStyle: "italic" },
  { tag: tags.strong, fontWeight: "700" },
]);

export function CodeEditor(props: CodeEditorProps) {
  let containerRef: HTMLDivElement | undefined;
  let minimapRef: HTMLDivElement | undefined;
  let gotoInputRef: HTMLInputElement | undefined;
  let view: EditorView | undefined;
  let currentLoadedPath = "";
  let currentLoadedLang = "";
  const wrapCompartment = new Compartment();
  const whitespaceCompartment = new Compartment();

  const [gotoOpen, setGotoOpen] = createSignal(false);
  const [gotoInput, setGotoInput] = createSignal("");
  const [stickyScopes, setStickyScopes] = createSignal<StickyBreadcrumb[]>([]);
  const [viewportTopPct, setViewportTopPct] = createSignal(0);
  const [viewportHeightPct, setViewportHeightPct] = createSignal(18);
  const [quickFixes, setQuickFixes] = createSignal<LspCodeAction[]>([]);
  const [quickFixCoords, setQuickFixCoords] = createSignal<{ x: number; y: number } | null>(null);
  const [quickFixStatus, setQuickFixStatus] = createSignal("");

  const [renameTarget, setRenameTarget] = createSignal<{
    x: number;
    y: number;
    line: number;
    character: number;
    initial: string;
  } | null>(null);
  const [renameNewName, setRenameNewName] = createSignal("");
  const [renameStatus, setRenameStatus] = createSignal("");

  const submitRename = async (e: Event) => {
    e.preventDefault();
    const tgt = renameTarget();
    if (!tgt || !renameNewName().trim()) return;
    setRenameStatus("Applying rename across workspace...");
    try {
      const edits = await invoke<LspTextEdit[]>("lsp_rename_symbol", {
        path: props.filePath,
        line: tgt.line,
        character: tgt.character,
        newName: renameNewName().trim(),
      });
      if (edits.length === 0) {
        setRenameStatus("No rename edits returned.");
        return;
      }
      await invoke<string[]>("lsp_apply_edits", { edits });
      setRenameTarget(null);
      setRenameStatus("");
      props.onWorkspaceModified?.();
    } catch (err) {
      setRenameStatus(String(err));
    }
  };

  const applyCodeAction = (action: LspCodeAction) => {
    if (!view) return;
    const doc = view.state.doc;
    const changes = action.edits
      .filter((e) => e.path.replace(/\\/g, "/").toLowerCase() === props.filePath.replace(/\\/g, "/").toLowerCase())
      .map((e) => {
        const sLine = doc.line(Math.max(1, Math.min(doc.lines, e.start_line)));
        const eLine = doc.line(Math.max(1, Math.min(doc.lines, e.end_line)));
        const from = Math.min(sLine.to, sLine.from + e.start_character);
        const to = Math.min(eLine.to, eLine.from + e.end_character);
        return { from, to, insert: e.new_text };
      });
    if (changes.length > 0) {
      view.dispatch({ changes });
    }
    setQuickFixes([]);
    setQuickFixCoords(null);
  };

  const lspHoverExt = (filePath: string) =>
    hoverTooltip(async (editorView, pos) => {
      if (!props.lspActive || !filePath.endsWith(".rs")) return null;
      const lineObj = editorView.state.doc.lineAt(pos);
      const line = lineObj.number - 1;
      const character = pos - lineObj.from;
      try {
        const text = await invoke<string | null>("lsp_hover", {
          path: filePath,
          line,
          character,
        });
        if (!text) return null;
        return {
          pos,
          above: true,
          create() {
            const dom = document.createElement("pre");
            dom.style.margin = "0";
            dom.style.whiteSpace = "pre-wrap";
            dom.style.fontFamily = "'JetBrains Mono', monospace";
            dom.textContent = text;
            return { dom };
          },
        };
      } catch {
        return null;
      }
    });

  const lspCompletionSource = (filePath: string) => async (ctx: CompletionContext) => {
    if (!props.lspActive || !filePath.endsWith(".rs")) return null;
    const word = ctx.matchBefore(/[\w:]+/);
    if (!word && !ctx.explicit) return null;

    const lineObj = ctx.state.doc.lineAt(ctx.pos);
    const line = lineObj.number - 1;
    const character = ctx.pos - lineObj.from;
    try {
      const items = await invoke<LspCompletionItem[]>("lsp_completion", {
        path: filePath,
        line,
        character,
      });
      if (!items.length) return null;
      return {
        from: word ? word.from : ctx.pos,
        options: items.map((item) => ({
          label: item.label,
          detail: item.detail,
          apply: item.insert_text ?? item.label,
        })),
      };
    } catch {
      return null;
    }
  };

  const buildState = (doc: string, filePath: string) => {
    const extensions = [
      EditorState.allowMultipleSelections.of(true),
      drawSelection(),
      dropCursor(),
      rectangularSelection(),
      crosshairCursor(),
      indentOnInput(),
      codeFolding(),
      closeBrackets(),
      search({ top: true }),
      highlightSelectionMatches(),
      breakpointState,
      coverageState,
      gitHunksState,
      gutter({
        class: "cm-bp-gutter",
        lineMarker(editorView, line) {
          const lineNo = editorView.state.doc.lineAt(line.from).number;
          return editorView.state.field(breakpointState).includes(lineNo)
            ? bpMarker
            : null;
        },
        initialSpacer: () => bpMarker,
        domEventHandlers: {
          mousedown(editorView, line) {
            const lineNo = editorView.state.doc.lineAt(line.from).number;
            props.onToggleBreakpoint?.(lineNo);
            return true;
          },
        },
      }),
      gutter({
        class: "cm-git-gutter",
        lineMarker(editorView, line) {
          const lineNo = editorView.state.doc.lineAt(line.from).number;
          const h = editorView.state.field(gitHunksState);
          if (h.added.includes(lineNo)) return gitAddMarker;
          if (h.modified.includes(lineNo)) return gitModMarker;
          if (h.deleted.includes(lineNo)) return gitDelMarker;
          return null;
        },
      }),
      gutter({
        class: "cm-cov-gutter",
        lineMarker(editorView, line) {
          const lineNo = editorView.state.doc.lineAt(line.from).number;
          const cov = editorView.state.field(coverageState);
          if (cov.covered.includes(lineNo)) return covHitMarker;
          if (cov.uncovered.includes(lineNo)) return covMissMarker;
          return null;
        },
      }),
      lineNumbers(),
      foldGutter(),
      lintGutter(),
      highlightActiveLineGutter(),
      highlightActiveLine(),
      history(),
      bracketMatching(),
      scrollPastEnd(),
      wrapCompartment.of(props.wordWrap ? EditorView.lineWrapping : []),
      whitespaceCompartment.of(props.showWhitespace ? highlightWhitespace() : []),
      imperialRomanTheme,
      syntaxHighlighting(imperialHighlightStyle),
      syntaxHighlighting(defaultHighlightStyle, { fallback: true }),
      inlayHintsField,
      oracleInlineField,
      lspHoverExt(filePath),
      autocompletion({ override: [lspCompletionSource(filePath)] }),
      keymap.of([
        {
          key: "Mod-s",
          run: () => {
            props.onSave?.();
            return true;
          },
        },
        {
          key: "Mod-Shift-i",
          run: () => {
            props.onFormatRequest?.();
            return true;
          },
        },
        {
          key: "Mod-g",
          run: (editorView) => {
            const curLine = editorView.state.doc.lineAt(editorView.state.selection.main.head).number;
            setGotoInput(String(curLine));
            setGotoOpen(true);
            queueMicrotask(() => {
              gotoInputRef?.focus();
              gotoInputRef?.select();
            });
            return true;
          },
        },
        {
          key: "Alt-z",
          run: () => {
            props.onToggleWordWrap?.();
            return true;
          },
        },
        {
          key: "Mod-/",
          run: toggleComment,
        },
        {
          key: "Alt-ArrowUp",
          run: moveLineUp,
        },
        {
          key: "Alt-ArrowDown",
          run: moveLineDown,
        },
        {
          key: "Shift-Alt-ArrowDown",
          run: copyLineDown,
        },
        {
          key: "Mod-d",
          run: selectNextOccurrence,
        },
        ...closeBracketsKeymap,
        ...foldKeymap,
        ...searchKeymap,
        indentWithTab,
        {
          key: "Mod-.",
          run: (editorView) => {
            if (!props.lspActive || !filePath.endsWith(".rs")) {
              setQuickFixStatus("Start rust-analyzer LSP to use Quick-Fixes.");
              return false;
            }
            const sel = editorView.state.selection.main;
            const sLine = editorView.state.doc.lineAt(sel.from);
            const eLine = editorView.state.doc.lineAt(sel.to);
            const coords = editorView.coordsAtPos(sel.head);
            setQuickFixCoords({
              x: coords ? coords.left : 48,
              y: coords ? coords.bottom + 4 : 48,
            });
            setQuickFixStatus("Querying rust-analyzer code actions...");
            invoke<LspCodeAction[]>("lsp_code_actions", {
              path: filePath,
              startLine: sLine.number,
              startCharacter: sel.from - sLine.from,
              endLine: eLine.number,
              endCharacter: sel.to - eLine.from,
            })
              .then((actions) => {
                setQuickFixes(actions);
                setQuickFixStatus(actions.length ? "" : "No quick-fixes available at cursor.");
              })
              .catch((err) => {
                setQuickFixes([]);
                setQuickFixStatus(String(err));
              });
            return true;
          },
        },
        {
          key: "F2",
          run: (editorView) => {
            if (!props.lspActive) return false;
            const pos = editorView.state.selection.main.head;
            const lineObj = editorView.state.doc.lineAt(pos);
            const word = editorView.state.wordAt(pos);
            const initial = word
              ? editorView.state.sliceDoc(word.from, word.to)
              : "";
            const coords = editorView.coordsAtPos(pos);
            setRenameNewName(initial);
            setRenameStatus("");
            setRenameTarget({
              x: coords ? coords.left : 64,
              y: coords ? coords.bottom + 6 : 64,
              line: lineObj.number - 1,
              character: pos - lineObj.from,
              initial,
            });
            return true;
          },
        },
        {
          key: "Shift-F12",
          run: (editorView) => {
            if (!props.lspActive) return false;
            const pos = editorView.state.selection.main.head;
            const lineObj = editorView.state.doc.lineAt(pos);
            invoke<LspReferenceItem[]>("lsp_find_references", {
              path: filePath,
              line: lineObj.number - 1,
              character: pos - lineObj.from,
            })
              .then((refs) => props.onShowReferences?.(refs))
              .catch(() => {});
            return true;
          },
        },
        {
          key: "Mod-Alt-k",
          run: (editorView) => {
            const pos = editorView.state.selection.main.head;
            const lineNo = editorView.state.doc.lineAt(pos).number;
            props.onToggleBookmark?.(lineNo);
            return true;
          },
        },
        {
          key: "F12",
          run: (editorView) => {
            if (!props.lspActive || !filePath.endsWith(".rs")) return false;
            const pos = editorView.state.selection.main.head;
            const lineObj = editorView.state.doc.lineAt(pos);
            invoke<LspLocation | null>("lsp_goto_definition", {
              path: filePath,
              line: lineObj.number - 1,
              character: pos - lineObj.from,
            })
              .then((loc) => {
                if (loc) props.onGotoLocation?.(loc.path, loc.line, loc.column);
              })
              .catch(() => {});
            return true;
          },
        },
        ...defaultKeymap,
        ...historyKeymap,
      ]),
      EditorView.domEventHandlers({
        copy(_event, editorView) {
          const sel = editorView.state.selection.main;
          if (!sel.empty) {
            const text = editorView.state.sliceDoc(sel.from, sel.to);
            props.onCopyText?.(text);
          }
          return false;
        },
        cut(_event, editorView) {
          const sel = editorView.state.selection.main;
          if (!sel.empty) {
            const text = editorView.state.sliceDoc(sel.from, sel.to);
            props.onCopyText?.(text);
          }
          return false;
        },
      }),
      EditorView.updateListener.of((update) => {
        if (update.docChanged) {
          props.onChange?.(update.state.doc.toString());
        }
        if (update.selectionSet || update.docChanged) {
          emitTelemetry(update.state);
        }
      }),
    ];

    const langExt = resolveLanguageExtension(filePath, props.languageOverride);
    if (langExt) {
      extensions.push(langExt);
    }

    return EditorState.create({ doc, extensions });
  };

  const emitTelemetry = (state: EditorState) => {
    const sel = state.selection.main;
    const lineObj = state.doc.lineAt(sel.head);
    props.onCursorLineChange?.(lineObj.number);
    const raw = state.doc.sliceString(0, Math.min(4096, state.doc.length));
    props.onTelemetryChange?.({
      line: lineObj.number,
      col: sel.head - lineObj.from + 1,
      selectedChars: Math.abs(sel.to - sel.from),
      eol: raw.includes("\r\n") ? "CRLF" : "LF",
      lineCount: state.doc.lines,
    });
  };

  const updateViewportMetrics = () => {
    if (!view) return;
    const scroller = view.scrollDOM;
    const total = Math.max(1, scroller.scrollHeight);
    const client = Math.max(1, scroller.clientHeight);
    const hPct = Math.min(100, Math.max(6, (client / total) * 100));
    const maxScroll = Math.max(1, total - client);
    const topPct = Math.min(100 - hPct, Math.max(0, (scroller.scrollTop / maxScroll) * (100 - hPct)));
    setViewportHeightPct(hPct);
    setViewportTopPct(topPct);
  };

  let stickyTimer = 0;
  const refreshStickyScroll = () => {
    if (!view) return;
    const scrollTop = view.scrollDOM.scrollTop;
    if (scrollTop <= 18 || !props.filePath.endsWith(".rs")) {
      setStickyScopes([]);
      return;
    }
    const block = view.lineBlockAtHeight(scrollTop + 4);
    const topLine = view.state.doc.lineAt(block.from).number;
    const src = view.state.doc.toString();
    window.clearTimeout(stickyTimer);
    stickyTimer = window.setTimeout(() => {
      invoke<StickyBreadcrumb[]>("rust_breadcrumbs", { source: src, line: topLine })
        .then((items) => setStickyScopes(items.slice(0, 3)))
        .catch(() => setStickyScopes([]));
    }, 90);
  };

  onMount(() => {
    if (!containerRef) return;
    currentLoadedPath = props.filePath;
    currentLoadedLang = props.languageOverride ?? "";
    view = new EditorView({
      state: buildState(props.value, props.filePath),
      parent: containerRef,
    });
    emitTelemetry(view.state);
    updateViewportMetrics();

    const onScroll = () => {
      updateViewportMetrics();
      refreshStickyScroll();
    };
    const scroller = view.scrollDOM;
    scroller.addEventListener("scroll", onScroll, { passive: true });
    onCleanup(() => {
      scroller.removeEventListener("scroll", onScroll);
      window.clearTimeout(stickyTimer);
    });
  });

  createEffect(() => {
    const wrap = Boolean(props.wordWrap);
    if (!view) return;
    view.dispatch({
      effects: wrapCompartment.reconfigure(wrap ? EditorView.lineWrapping : []),
    });
  });

  createEffect(() => {
    const ws = Boolean(props.showWhitespace);
    if (!view) return;
    view.dispatch({
      effects: whitespaceCompartment.reconfigure(ws ? highlightWhitespace() : []),
    });
  });

  let lastGotoSeq = 0;
  createEffect(() => {
    const seq = props.openGotoLineSeq ?? 0;
    if (seq === 0 || seq === lastGotoSeq) return;
    lastGotoSeq = seq;
    if (view) {
      const curLine = view.state.doc.lineAt(view.state.selection.main.head).number;
      setGotoInput(String(curLine));
    }
    setGotoOpen(true);
    queueMicrotask(() => {
      gotoInputRef?.focus();
      gotoInputRef?.select();
    });
  });

  createEffect(() => {
    const nextPath = props.filePath;
    const nextVal = props.value;
    const nextLang = props.languageOverride ?? "";
    if (!view) return;

    if (nextPath !== currentLoadedPath || nextLang !== currentLoadedLang) {
      currentLoadedPath = nextPath;
      currentLoadedLang = nextLang;
      view.setState(buildState(nextVal, nextPath));
      emitTelemetry(view.state);
      updateViewportMetrics();
      setStickyScopes([]);
    } else if (view.state.doc.toString() !== nextVal) {
      view.dispatch({
        changes: { from: 0, to: view.state.doc.length, insert: nextVal },
      });
      updateViewportMetrics();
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

  createEffect(() => {
    const diags = props.diagnostics ?? [];
    if (!view) return;
    const doc = view.state.doc;
    const mapped: Diagnostic[] = diags
      .filter((d) => (d.line ?? 1) >= 1 && (d.line ?? 1) <= doc.lines)
      .map((d) => {
        const lineInfo = doc.line(d.line ?? 1);
        const col = Math.max(0, (d.column ?? 1) - 1);
        const from = Math.min(lineInfo.from + col, lineInfo.to);
        const to = Math.min(Math.max(from + 1, lineInfo.to), doc.length);
        return {
          from,
          to,
          severity:
            d.level === "error"
              ? "error"
              : d.level === "warning"
                ? "warning"
                : "info",
          message: d.message,
        };
      });
    view.dispatch(setDiagnostics(view.state, mapped));
  });

  createEffect(() => {
    const previews = props.oraclePreviews ?? [];
    if (!view) return;
    view.dispatch({
      effects: setOracleInlineEffect.of(previews),
    });
  });

  createEffect(() => {
    const bpLines = props.breakpointLines ?? [];
    if (!view) return;
    view.dispatch({
      effects: setBreakpointsEffect.of(bpLines),
    });
  });

  // Fetch rust-analyzer inlay hints on file/content changes
  let hintTimer: number | undefined;
  createEffect(() => {
    const active = Boolean(props.lspActive);
    const filePath = props.filePath;
    void props.value;
    window.clearTimeout(hintTimer);
    if (!view || !active || !filePath.endsWith(".rs")) {
      if (view) {
        view.dispatch({ effects: setInlayHintsEffect.of([]) });
      }
      return;
    }
    const endLine = Math.max(1, view.state.doc.lines);
    hintTimer = window.setTimeout(async () => {
      try {
        const hints = await invoke<LspInlayHint[]>("lsp_inlay_hints", {
          path: filePath,
          startLine: 0,
          endLine,
        });
        view?.dispatch({ effects: setInlayHintsEffect.of(hints) });
      } catch {
        // Ignore transient inlay hint errors
      }
    }, 350);
  });

  createEffect(() => {
    const covered = props.coveredLines ?? [];
    const uncovered = props.uncoveredLines ?? [];
    if (!view) return;
    view.dispatch({
      effects: setCoverageEffect.of({ covered, uncovered }),
    });
  });

  createEffect(() => {
    const hunks = props.gitHunks ?? { added: [], modified: [], deleted: [] };
    if (!view) return;
    view.dispatch({
      effects: setGitHunksEffect.of(hunks),
    });
  });

  let lastInsertSeq = 0;
  createEffect(() => {
    const sig = props.insertTextSignal;
    if (!sig || !view || sig.seq === lastInsertSeq) return;
    lastInsertSeq = sig.seq;
    const sel = view.state.selection.main;
    view.dispatch({
      changes: { from: sel.from, to: sel.to, insert: sig.text },
      selection: { anchor: sel.from + sig.text.length },
    });
    view.focus();
  });

  const minimapLines = () => {
    const lines = props.value.split("\n");
    const step = Math.max(1, Math.ceil(lines.length / 120));
    const sampled: { lineNo: number; widthPct: number; isDiag: boolean }[] = [];
    const diagLines = new Set((props.diagnostics ?? []).map((d) => d.line ?? 0));
    for (let i = 0; i < lines.length; i += step) {
      const text = lines[i] ?? "";
      sampled.push({
        lineNo: i + 1,
        widthPct: Math.min(100, Math.max(8, Math.round((text.trimEnd().length / 80) * 100))),
        isDiag: diagLines.has(i + 1),
      });
    }
    return sampled;
  };

  const jumpFromMinimap = (lineNo: number) => {
    if (!view) return;
    const clamped = Math.max(1, Math.min(lineNo, view.state.doc.lines));
    const pos = view.state.doc.line(clamped).from;
    view.dispatch({
      selection: { anchor: pos },
      effects: EditorView.scrollIntoView(pos, { y: "center" }),
    });
    view.focus();
  };

  const scrubMinimap = (clientY: number) => {
    if (!view || !minimapRef) return;
    const rect = minimapRef.getBoundingClientRect();
    const ratio = Math.min(1, Math.max(0, (clientY - rect.top) / Math.max(1, rect.height)));
    const scroller = view.scrollDOM;
    const maxScroll = Math.max(0, scroller.scrollHeight - scroller.clientHeight);
    scroller.scrollTop = ratio * maxScroll;
  };

  const handleMinimapMouseDown = (e: MouseEvent) => {
    scrubMinimap(e.clientY);
    const onMove = (ev: MouseEvent) => scrubMinimap(ev.clientY);
    const onUp = () => {
      window.removeEventListener("mousemove", onMove);
      window.removeEventListener("mouseup", onUp);
    };
    window.addEventListener("mousemove", onMove);
    window.addEventListener("mouseup", onUp);
  };

  const submitGotoLine = (e: Event) => {
    e.preventDefault();
    if (!view) return;
    const raw = gotoInput().trim();
    const match = raw.match(/^(\d+)(?::(\d+))?$/);
    if (!match) {
      setGotoOpen(false);
      return;
    }
    const lineNum = Math.max(1, Math.min(Number(match[1]), view.state.doc.lines));
    const colNum = match[2] ? Math.max(1, Number(match[2])) : 1;
    const lineInfo = view.state.doc.line(lineNum);
    const pos = Math.min(lineInfo.from + colNum - 1, lineInfo.to);
    view.dispatch({
      selection: { anchor: pos },
      effects: EditorView.scrollIntoView(pos, { y: "center" }),
    });
    setGotoOpen(false);
    view.focus();
  };

  onCleanup(() => {
    view?.destroy();
  });

  return (
    <div class="code-editor-wrap" style={{ position: "relative", height: "100%", width: "100%" }}>
      <Show when={stickyScopes().length > 0}>
        <div class="sticky-scroll-bar" title="Sticky Scroll — Click a scope to jump">
          <For each={stickyScopes()}>
            {(scope, idx) => (
              <>
                <Show when={idx() > 0}>
                  <span class="sticky-sep">›</span>
                </Show>
                <button
                  class="sticky-scope-btn"
                  onClick={() => jumpFromMinimap(scope.line)}
                  title={`Jump to ${scope.kind} ${scope.name} (line ${scope.line})`}
                >
                  <span class="sticky-kind">{scope.kind}</span>
                  <span>{scope.name}</span>
                </button>
              </>
            )}
          </For>
        </div>
      </Show>
      <Show when={gotoOpen()}>
        <form
          class="goto-line-popover"
          onSubmit={submitGotoLine}
          onKeyDown={(e) => {
            if (e.key === "Escape") {
              setGotoOpen(false);
              view?.focus();
            }
          }}
        >
          <span class="goto-lbl">Go to Line[:Col]</span>
          <input
            ref={gotoInputRef}
            class="imperial-input goto-input"
            value={gotoInput()}
            onInput={(e) => setGotoInput(e.currentTarget.value)}
            placeholder="42 or 42:10"
          />
          <button type="submit" class="imperial-btn primary">
            Go
          </button>
          <button
            type="button"
            class="icon-btn"
            onClick={() => {
              setGotoOpen(false);
              view?.focus();
            }}
          >
            ✕
          </button>
        </form>
      </Show>
      <div style={{ display: "flex", height: "100%", width: "100%", "min-height": 0 }}>
        <div class="code-editor-host" style={{ flex: 1, "min-width": 0 }} ref={containerRef} />
        <div
          class="editor-minimap"
          ref={minimapRef}
          onMouseDown={handleMinimapMouseDown}
          title="Interactive Code Minimap — Click or drag to scrub"
        >
          <div
            class="minimap-viewport"
            style={{
              top: `${viewportTopPct()}%`,
              height: `${viewportHeightPct()}%`,
            }}
          />
          <For each={minimapLines()}>
            {(m) => (
              <div
                class={`minimap-bar ${m.isDiag ? "diag" : ""}`}
                style={{ width: `${m.widthPct}%` }}
                onClick={() => jumpFromMinimap(m.lineNo)}
              />
            )}
          </For>
        </div>
      </div>
      <Show when={props.activeBlame}>
        {(blame) => (
          <div class="editor-blame-lens" title="Active line git blame">
            🌿 {blame()}
          </div>
        )}
      </Show>
      <Show when={quickFixCoords()}>
        {(coords) => (
          <div
            class="quickfix-popover"
            style={{
              position: "fixed",
              left: `${Math.min(coords().x, window.innerWidth - 360)}px`,
              top: `${Math.min(coords().y, window.innerHeight - 240)}px`,
            }}
          >
            <div class="quickfix-head">
              <span>⚡ Rust-Analyzer Quick-Fixes</span>
              <button
                class="icon-btn"
                onClick={() => {
                  setQuickFixes([]);
                  setQuickFixCoords(null);
                  setQuickFixStatus("");
                }}
              >
                ✕
              </button>
            </div>
            <Show when={quickFixStatus()}>
              <p class="muted" style={{ margin: "6px 8px", "font-size": "12px" }}>
                {quickFixStatus()}
              </p>
            </Show>
            <For each={quickFixes()}>
              {(action) => (
                <button class="quickfix-item" onClick={() => applyCodeAction(action)}>
                  <span>{action.title}</span>
                  <Show when={action.kind}>
                    <span class="tag">{action.kind}</span>
                  </Show>
                </button>
              )}
            </For>
          </div>
        )}
      </Show>
      <Show when={renameTarget()}>
        {(tgt) => (
          <div
            class="quickfix-popover"
            style={{
              position: "fixed",
              left: `${Math.min(tgt().x, window.innerWidth - 360)}px`,
              top: `${Math.min(tgt().y, window.innerHeight - 180)}px`,
            }}
          >
            <div class="quickfix-head">
              <span>✏️ Rename Symbol (F2)</span>
              <button
                class="icon-btn"
                onClick={() => setRenameTarget(null)}
              >
                ✕
              </button>
            </div>
            <form onSubmit={submitRename} style={{ padding: "8px", display: "flex", gap: "6px" }}>
              <input
                class="imperial-input"
                value={renameNewName()}
                onInput={(e) => setRenameNewName(e.currentTarget.value)}
                autofocus
              />
              <button type="submit" class="imperial-btn primary">
                Rename
              </button>
            </form>
            <Show when={renameStatus()}>
              <p class="muted" style={{ margin: "0 8px 6px", "font-size": "11.5px" }}>
                {renameStatus()}
              </p>
            </Show>
          </div>
        )}
      </Show>
    </div>
  );
}
