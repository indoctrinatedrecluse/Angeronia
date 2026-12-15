import {
  createEffect,
  createSignal,
  For,
  onCleanup,
  onMount,
  Show,
} from "solid-js";
import { Channel, invoke } from "@tauri-apps/api/core";
import { listen, UnlistenFn } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { open } from "@tauri-apps/plugin-dialog";
import {
  FolderOpen,
  Save,
  Play,
  Hammer,
  CheckCircle2,
  FlaskConical,
  Sparkles,
  Square,
  Terminal as TerminalIcon,
  AlertTriangle,
  FileCode2,
  X,
  RotateCw,
  ShieldCheck,
  Package,
  ShieldAlert,
  Cpu,
  Puzzle,
  Bug,
  Film,
  Search,
  GitBranch,
  Microscope,
  FilePlus2,
  FolderPlus,
  Command as CommandIcon,
  Wrench,
  Minus,
  Maximize2,
  Copy,
  Columns2,
  Bot,
  Orbit,
  Clipboard,
  Palette,
} from "lucide-solid";
import angeroniaIcon from "./assets/angeronia-icon.png";
import {
  CodeEditor,
  EditorTelemetry,
  GitDiffHunksPayload,
  JumpTarget,
  LspReferenceItem,
  OracleInlinePreview,
  SUPPORTED_LANGUAGES,
} from "./components/CodeEditor";
import { FileTree, WorkspaceNode } from "./components/FileTree";
import { TerminalPanel } from "./components/TerminalPanel";
import {
  OraclePanel,
  OracleRunResult,
  OracleSnippet,
} from "./components/OraclePanel";
import { ForumPanel } from "./components/ForumPanel";
import { BoundedLogEntry, LogsPanel } from "./components/LogsPanel";
import { PantheonPanel, PantheonStateReport } from "./components/PantheonPanel";
import { BreakpointSpec, DebugPanel } from "./components/DebugPanel";
import {
  CommandPalette,
  PaletteCommand,
  QuickFileItem,
} from "./components/CommandPalette";
import { SearchPanel } from "./components/SearchPanel";
import { GitStudioPanel } from "./components/GitStudioPanel";
import { RustToolsPanel } from "./components/RustToolsPanel";
import { StudioToolsPanel } from "./components/StudioToolsPanel";
import { MenuBar, MenuCategory } from "./components/MenuBar";
import { HelpModalKind, HelpModals } from "./components/HelpModals";
import { DiffView } from "./components/DiffView";
import { ApiKeysModal, ProviderConfigView } from "./components/ApiKeysModal";
import { ByokChatPanel } from "./components/ByokChatPanel";
import { AntigravityPanel } from "./components/AntigravityPanel";
import { DomainStudiosPanel } from "./components/DomainStudiosPanel";
import {
  applyThemeSettings,
  ClipboardAndThemePanel,
  ClipboardEntry,
  DEFAULT_KEYMAP,
  KeymapBindings,
  ThemeSettings,
} from "./components/ClipboardAndThemePanel";
import { LicenseBadge, LicenseView } from "./components/LicenseBadge";
import { LicenseModal } from "./components/LicenseModal";
import { UpdateCheckResult, UpdaterModal } from "./components/UpdaterModal";
import { VisualStagePanel } from "./components/VisualStagePanel";
import { ProExtensionsPanel } from "./components/ProExtensionsPanel";
import "./App.css";

interface SanctumStatus {
  app_name: string;
  motto: string;
  rust_edition: string;
  modules: string[];
}

interface CargoWorkspaceInfo {
  workspace_root: string;
  packages: string[];
  binaries: string[];
  has_cargo_toml: boolean;
}

interface PersistedSession {
  last_workspace?: string | null;
  open_tabs: string[];
  active_tab?: string | null;
  cinematic_bg: boolean;
}

interface OpenTab {
  path: string;
  name: string;
  content: string;
  savedContent: string;
  version: number;
}

interface ForgeDiagnostic {
  level: string;
  message: string;
  file?: string;
  line?: number;
  column?: number;
  rendered?: string;
  source?: "cargo" | "lsp";
}

interface LogLine {
  text: string;
  kind: "stdout" | "stderr" | "cmd" | "ok" | "err";
}

interface LspStatus {
  available: boolean;
  running: boolean;
  message: string;
}

interface LspDiagnosticItem {
  severity: string;
  message: string;
  line: number;
  column: number;
}

type LspEvent =
  | { kind: "status"; available: boolean; running: boolean; message: string }
  | { kind: "diagnostics"; path: string; diagnostics: LspDiagnosticItem[] };

type ForgeEvent =
  | { kind: "started"; command: string }
  | {
      kind: "diagnostic";
      level: string;
      message: string;
      file?: string;
      line?: number;
      column?: number;
      rendered?: string;
    }
  | { kind: "stdout"; line: string }
  | { kind: "stderr"; line: string }
  | { kind: "finished"; success: boolean; code: number; duration_ms: number };

type ForgeTab = "terminal" | "diagnostics" | "output" | "refs";

interface BreadcrumbItem {
  kind: string;
  name: string;
  line: number;
}

interface TerminalTabSpec {
  id: string;
  label: string;
  profile: string;
  nonce: number;
}
type RightPillar =
  | "oracle"
  | "forum"
  | "pantheon"
  | "annals"
  | "search"
  | "tribunal"
  | "rusttools"
  | "studio"
  | "domains"
  | "pro"
  | "clipboard"
  | "themes"
  | "aichat"
  | "antigravity"
  | "logs";

export function App() {
  const [status, setStatus] = createSignal<SanctumStatus>({
    app_name: "Angeronia",
    motto: "Silentium et Ferrum — Secrets of Rust Revealed",
    rust_edition: "2024",
    modules: [],
  });

  const [workspaceRoot, setWorkspaceRoot] = createSignal<string>("");
  const [tree, setTree] = createSignal<WorkspaceNode[]>([]);
  const [cargoInfo, setCargoInfo] = createSignal<CargoWorkspaceInfo | null>(null);
  const [selectedBin, setSelectedBin] = createSignal<string>("");
  const [targetTriple, setTargetTriple] = createSignal<string>("native");
  const [releaseMode, setReleaseMode] = createSignal(false);
  // Default to Still backdrop; toggleable to Cinematic video loop
  const [cinematicBg, setCinematicBg] = createSignal(false);
  const [stillReady, setStillReady] = createSignal(true);
  const [videoReady, setVideoReady] = createSignal(true);
  let backdropVideoRef: HTMLVideoElement | undefined;

  const [tabs, setTabs] = createSignal<OpenTab[]>([]);
  const [activeTabPath, setActiveTabPath] = createSignal<string | null>(null);
  const [splitOpen, setSplitOpen] = createSignal(false);
  const [splitTabPath, setSplitTabPath] = createSignal<string | null>(null);
  const [activeDiff, setActiveDiff] = createSignal<{
    file: string;
    original: string;
    modified: string;
  } | null>(null);
  const [jumpTarget, setJumpTarget] = createSignal<JumpTarget | undefined>();

  const [rightPillar, setRightPillar] = createSignal<RightPillar>("oracle");
  const [forgeTab, setForgeTab] = createSignal<ForgeTab>("diagnostics");
  const [forgeRunning, setForgeRunning] = createSignal(false);
  const [logs, setLogs] = createSignal<LogLine[]>([]);
  const [cargoDiagnostics, setCargoDiagnostics] = createSignal<ForgeDiagnostic[]>([]);
  const [lspDiagnostics, setLspDiagnostics] = createSignal<Record<string, ForgeDiagnostic[]>>({});

  const [ptyNonce, setPtyNonce] = createSignal(0);
  const [ptyClearNonce, setPtyClearNonce] = createSignal(0);
  const [tuiCapture, setTuiCapture] = createSignal(true);
  const [ptySize, setPtySize] = createSignal<{ cols: number; rows: number }>({
    cols: 80,
    rows: 24,
  });

  // Oracle state
  const [oracleSnippets, setOracleSnippets] = createSignal<OracleSnippet[]>([]);
  const [oracleResults, setOracleResults] = createSignal<Record<string, OracleRunResult>>({});
  const [oracleRunningId, setOracleRunningId] = createSignal<string | null>(null);
  const [oracleAutoRun, setOracleAutoRun] = createSignal(false);

  // LSP state
  const [lspStatus, setLspStatus] = createSignal<LspStatus>({
    available: false,
    running: false,
    message: "LSP idle — open a Rust workspace",
  });

  // Bounded Sanctum logs & Pantheon
  const [sanctumLogs, setSanctumLogs] = createSignal<BoundedLogEntry[]>([]);
  const [pantheonMissing, setPantheonMissing] = createSignal(0);

  // Breakpoints shared between CodeEditor & DebugPanel
  const [breakpoints, setBreakpoints] = createSignal<BreakpointSpec[]>([]);

  // Coverage gutter map (normalized lowercase forward-slash path -> covered/uncovered lines)
  const [coverageMap, setCoverageMap] = createSignal<
    Record<string, { covered: number[]; uncovered: number[] }>
  >({});

  // Scribe Clipboard History & Theme/Keymap Studio
  const [clipboardEntries, setClipboardEntries] = createSignal<ClipboardEntry[]>(
    (() => {
      try {
        return JSON.parse(localStorage.getItem("angeronia.clipboard.v1") || "[]");
      } catch {
        return [];
      }
    })(),
  );
  const [insertTextSignal, setInsertTextSignal] = createSignal<{
    seq: number;
    text: string;
  }>();
  const [themeSettings, setThemeSettings] = createSignal<ThemeSettings>(
    (() => {
      try {
        return {
          preset: "imperial-gold",
          editorFontSize: 14,
          ...JSON.parse(localStorage.getItem("angeronia.theme.v1") || "{}"),
        };
      } catch {
        return { preset: "imperial-gold", editorFontSize: 14 };
      }
    })(),
  );
  const [keymapBindings, setKeymapBindings] = createSignal<KeymapBindings>(
    (() => {
      try {
        return {
          ...DEFAULT_KEYMAP,
          ...JSON.parse(localStorage.getItem("angeronia.keymap.v1") || "{}"),
        };
      } catch {
        return DEFAULT_KEYMAP;
      }
    })(),
  );
  const [editorTelemetry, setEditorTelemetry] = createSignal<EditorTelemetry>({
    line: 1,
    col: 1,
    selectedChars: 0,
    eol: "LF",
    lineCount: 1,
  });
  const [wordWrap, setWordWrap] = createSignal(false);
  const [showWhitespace, setShowWhitespace] = createSignal(false);
  const [openGotoLineSeq, setOpenGotoLineSeq] = createSignal(0);
  const [closedTabs, setClosedTabs] = createSignal<{ path: string; name: string }[]>([]);

  const zoomEditorFont = (delta: number | "reset") => {
    setThemeSettings((prev) => {
      const nextSize =
        delta === "reset"
          ? 14
          : Math.max(10, Math.min(24, (prev.editorFontSize ?? 14) + delta));
      return { ...prev, editorFontSize: nextSize };
    });
  };

  const reopenLastClosedTab = () => {
    const stack = closedTabs();
    if (stack.length === 0) return;
    const last = stack[stack.length - 1];
    setClosedTabs(stack.slice(0, -1));
    openFileInTab(last.path, last.name);
  };

  createEffect(() => {
    localStorage.setItem(
      "angeronia.clipboard.v1",
      JSON.stringify(clipboardEntries()),
    );
  });
  createEffect(() => {
    const t = themeSettings();
    localStorage.setItem("angeronia.theme.v1", JSON.stringify(t));
    applyThemeSettings(t);
  });
  createEffect(() => {
    localStorage.setItem("angeronia.keymap.v1", JSON.stringify(keymapBindings()));
  });

  const recordClipboardEntry = (text: string) => {
    if (!text.trim()) return;
    setClipboardEntries((prev) => {
      if (prev[0]?.text === text) return prev;
      const filtered = prev.filter((e) => e.text !== text || e.pinned);
      return [
        {
          id: `${Date.now()}-${Math.random().toString(36).slice(2, 6)}`,
          text,
          pinned: false,
          timestamp: new Date().toLocaleTimeString(),
        },
        ...filtered,
      ].slice(0, 60);
    });
  };

  const activeCoverage = () => {
    const p = activeTabPath()?.replace(/\\/g, "/").toLowerCase();
    if (!p) return { covered: [], uncovered: [] };
    return coverageMap()[p] ?? { covered: [], uncovered: [] };
  };

  // Command Palette / Quick Open
  const [paletteOpen, setPaletteOpen] = createSignal(false);
  const [paletteMode, setPaletteMode] = createSignal<"commands" | "files">("commands");
  const [quickFiles, setQuickFiles] = createSignal<QuickFileItem[]>([]);

  // Codex create modal/bar
  const [newEntryMode, setNewEntryMode] = createSignal<"file" | "dir" | null>(null);
  const [newEntryName, setNewEntryName] = createSignal("");

  // Help modals & dirty-tab close prompt
  const [helpModal, setHelpModal] = createSignal<HelpModalKind>(null);
  const [pendingCloseTab, setPendingCloseTab] = createSignal<OpenTab | null>(null);
  const [isMaximized, setIsMaximized] = createSignal(false);

  // AI Chat & API Keys state
  const [apiKeysOpen, setApiKeysOpen] = createSignal(false);
  const [aiProviders, setAiProviders] = createSignal<ProviderConfigView[]>([]);

  // Licensing & Auto-Updater state
  const [licenseState, setLicenseState] = createSignal<LicenseView>({
    tier: "trial",
    is_paid: false,
    locked: false,
    lock_reason: null,
    status: "trial",
    masked_key: "TRIAL-60D-LEFT",
    has_stored_key: false,
    username: "Evaluation User",
    hwid: "ANG-LOCAL",
    trial_days_left: 60,
    expires_at: null,
    message: "60-day Evaluation Trial",
    license_text: "",
  });
  const [licenseModalOpen, setLicenseModalOpen] = createSignal(false);
  const [updaterOpen, setUpdaterOpen] = createSignal(false);
  const [updateCheck, setUpdateCheck] = createSignal<UpdateCheckResult | null>(null);
  const [languageOverrides, setLanguageOverrides] = createSignal<Record<string, string>>({});

  // Breadcrumbs, References, Bookmarks, Cargo Features & Multi-Terminal
  const [breadcrumbs, setBreadcrumbs] = createSignal<BreadcrumbItem[]>([]);
  const [referencesList, setReferencesList] = createSignal<LspReferenceItem[]>([]);
  const [gitHunks, setGitHunks] = createSignal<GitDiffHunksPayload>({
    added: [],
    modified: [],
    deleted: [],
  });
  const [activeBlame, setActiveBlame] = createSignal<string | null>(null);
  const [visualStageHeight, setVisualStageHeight] = createSignal(240);

  const startVisualStageDrag = (e: MouseEvent) => {
    e.preventDefault();
    const startY = e.clientY;
    const initH = visualStageHeight();
    const onMove = (ev: MouseEvent) => {
      const next = Math.max(150, Math.min(380, initH - (ev.clientY - startY)));
      setVisualStageHeight(next);
    };
    const onUp = () => {
      window.removeEventListener("mousemove", onMove);
      window.removeEventListener("mouseup", onUp);
    };
    window.addEventListener("mousemove", onMove);
    window.addEventListener("mouseup", onUp);
  };

  const formatActiveRustFile = async () => {
    const tab = activeTab();
    if (!tab || !tab.path.endsWith(".rs")) return;
    try {
      const formatted = await invoke<string>("rust_format_source", {
        source: tab.content,
      });
      if (formatted && formatted !== tab.content) {
        updateActiveContent(formatted);
      }
    } catch (err) {
      setLogs((prev) => [...prev, { text: String(err), kind: "err" }]);
    }
  };

  createEffect(() => {
    const tab = activeTab();
    const root = workspaceRoot();
    if (!tab || !root) {
      setGitHunks({ added: [], modified: [], deleted: [] });
      setActiveBlame(null);
      return;
    }
    invoke<GitDiffHunksPayload>("git_file_hunks", {
      root,
      filePath: tab.path,
    })
      .then(setGitHunks)
      .catch(() => setGitHunks({ added: [], modified: [], deleted: [] }));
  });
  const [bookmarks, setBookmarks] = createSignal<Record<string, number[]>>(
    (() => {
      try {
        return JSON.parse(localStorage.getItem("angeronia.bookmarks.v1") || "{}");
      } catch {
        return {};
      }
    })(),
  );
  createEffect(() => {
    localStorage.setItem("angeronia.bookmarks.v1", JSON.stringify(bookmarks()));
  });

  const [cargoAllFeatures, setCargoAllFeatures] = createSignal(false);
  const [cargoNoDefault, setCargoNoDefault] = createSignal(false);
  const [cargoFeaturesText, setCargoFeaturesText] = createSignal("");

  const [terminalTabs, setTerminalTabs] = createSignal<TerminalTabSpec[]>([
    { id: "main", label: "Default Shell", profile: "default", nonce: 0 },
  ]);
  const [activeTermId, setActiveTermId] = createSignal("main");
  const [splitTermId, setSplitTermId] = createSignal<string | null>(null);

  const toggleBookmark = (path: string, line: number) => {
    setBookmarks((prev) => {
      const list = prev[path] ?? [];
      const next = list.includes(line)
        ? list.filter((l) => l !== line)
        : [...list, line].sort((a, b) => a - b);
      return { ...prev, [path]: next };
    });
  };

  const refreshBreadcrumbs = (line: number) => {
    const tab = activeTab();
    const root = workspaceRoot();
    if (tab && root) {
      invoke<string | null>("git_line_blame", {
        root,
        filePath: tab.path,
        line,
      })
        .then(setActiveBlame)
        .catch(() => setActiveBlame(null));
    }
    if (!tab || !tab.path.endsWith(".rs")) {
      setBreadcrumbs([]);
      return;
    }
    invoke<BreadcrumbItem[]>("rust_breadcrumbs", {
      source: tab.content,
      line,
    })
      .then(setBreadcrumbs)
      .catch(() => setBreadcrumbs([]));
  };

  const runPolyglotActiveFile = async () => {
    const tab = activeTab();
    if (!tab) return;
    if (tab.content !== tab.savedContent) {
      await invoke("save_file", { path: tab.path, content: tab.content }).catch(() => {});
    }
    setForgeTab("output");
    setLogs((prev) => [...prev, { text: `$ Running ${tab.name}...`, kind: "cmd" }]);
    try {
      const rep = await invoke<{
        language: string;
        command_line: string;
        available: boolean;
        success: boolean;
        exit_code: number;
        duration_ms: number;
        output: string;
      }>("polyglot_run_file", {
        filePath: tab.path,
        workspaceRoot: workspaceRoot() || null,
      });
      setLogs((prev) => [
        ...prev,
        { text: `[${rep.language}] ${rep.command_line}`, kind: "cmd" },
        { text: rep.output, kind: rep.success ? "stdout" : "stderr" },
        {
          text: `Exited (${rep.exit_code}) in ${rep.duration_ms} ms`,
          kind: rep.success ? "ok" : "err",
        },
      ]);
    } catch (err) {
      setLogs((prev) => [...prev, { text: String(err), kind: "err" }]);
    }
  };

  const attachLspForActiveFile = async () => {
    const tab = activeTab();
    const root = workspaceRoot();
    if (!tab || !root) return;
    try {
      const st = await invoke<LspStatus>("lsp_start_for_file", {
        root,
        filePath: tab.path,
      });
      setLspStatus(st);
    } catch (err) {
      setLspStatus({ available: false, running: false, message: String(err) });
    }
  };

  const addTerminalTab = (profile: string, label: string) => {
    const id = `term-${Date.now()}`;
    setTerminalTabs((prev) => [...prev, { id, label, profile, nonce: 0 }]);
    setActiveTermId(id);
    setForgeTab("terminal");
  };

  const closeTerminalTab = async (id: string) => {
    await invoke("pty_kill_session", { sessionId: id }).catch(() => {});
    if (splitTermId() === id) setSplitTermId(null);
    setTerminalTabs((prev) => {
      const remaining = prev.filter((t) => t.id !== id);
      if (remaining.length === 0) {
        return [{ id: "main", label: "Default Shell", profile: "default", nonce: 0 }];
      }
      if (activeTermId() === id) {
        setActiveTermId(remaining[0].id);
      }
      return remaining;
    });
  };

  // Bounded Pane Resizers (±30% max of base size & capped at 30% of viewport)
  const [sidebarWidth, setSidebarWidth] = createSignal(235);
  const [oracleWidth, setOracleWidth] = createSignal(370);
  const [forgeHeight, setForgeHeight] = createSignal(270);
  const [activeDragAxis, setActiveDragAxis] = createSignal<"sidebar" | "oracle" | "forge" | null>(null);

  const clampSidebar = (w: number) => {
    const maxW = Math.max(165, Math.min(305, Math.floor(window.innerWidth * 0.3)));
    return Math.max(165, Math.min(maxW, w));
  };
  const clampOracle = (w: number) => {
    const maxW = Math.max(259, Math.min(481, Math.floor(window.innerWidth * 0.3)));
    return Math.max(259, Math.min(maxW, w));
  };
  const clampForge = (h: number) => {
    const maxH = Math.max(189, Math.min(351, Math.floor(window.innerHeight * 0.3)));
    return Math.max(189, Math.min(maxH, h));
  };

  const clampAllPanes = () => {
    setSidebarWidth((w) => clampSidebar(w));
    setOracleWidth((w) => clampOracle(w));
    setForgeHeight((h) => clampForge(h));
  };

  const startPaneDrag = (axis: "sidebar" | "oracle" | "forge", e: MouseEvent) => {
    e.preventDefault();
    const startX = e.clientX;
    const startY = e.clientY;
    const initSidebar = sidebarWidth();
    const initOracle = oracleWidth();
    const initForge = forgeHeight();
    setActiveDragAxis(axis);
    const prevCursor = document.body.style.cursor;
    const prevSelect = document.body.style.userSelect;
    document.body.style.cursor = axis === "forge" ? "row-resize" : "col-resize";
    document.body.style.userSelect = "none";

    const onMove = (ev: MouseEvent) => {
      if (axis === "sidebar") {
        setSidebarWidth(clampSidebar(initSidebar + (ev.clientX - startX)));
      } else if (axis === "oracle") {
        setOracleWidth(clampOracle(initOracle - (ev.clientX - startX)));
      } else {
        setForgeHeight(clampForge(initForge - (ev.clientY - startY)));
      }
    };
    const onUp = () => {
      setActiveDragAxis(null);
      document.body.style.cursor = prevCursor;
      document.body.style.userSelect = prevSelect;
      window.removeEventListener("mousemove", onMove);
      window.removeEventListener("mouseup", onUp);
    };
    window.addEventListener("mousemove", onMove);
    window.addEventListener("mouseup", onUp);
  };

  const isPaid = () => licenseState().is_paid;
  const activeLanguageOverride = () => {
    const p = activeTabPath();
    return p ? languageOverrides()[p] : undefined;
  };

  const refreshSanctumLogs = async () => {
    try {
      const entries = await invoke<BoundedLogEntry[]>("get_sanctum_logs");
      setSanctumLogs(entries);
    } catch {
      // Ignore outside Tauri
    }
  };

  const activeTab = () => tabs().find((t) => t.path === activeTabPath()) ?? null;
  const splitTab = () =>
    tabs().find((t) => t.path === splitTabPath()) ??
    tabs().find((t) => t.path !== activeTabPath()) ??
    activeTab();

  const persistSession = () => {
    const root = workspaceRoot();
    if (!root) return;
    invoke("session_save", {
      session: {
        last_workspace: root,
        open_tabs: tabs().map((t) => t.path),
        active_tab: activeTabPath(),
        cinematic_bg: cinematicBg(),
      } satisfies PersistedSession,
    }).catch(() => {});
  };

  onMount(async () => {
    let unlistenFs: UnlistenFn | undefined;
    let unlistenResize: UnlistenFn | undefined;
    try {
      const win = getCurrentWindow();
      setIsMaximized(await win.isMaximized());
      unlistenResize = await win.onResized(async () => {
        setIsMaximized(await win.isMaximized().catch(() => false));
      });
    } catch {
      // Standalone browser preview fallback
    }
    try {
      const res = await invoke<SanctumStatus>("sanctum_status");
      setStatus(res);
      await refreshSanctumLogs();

      // Load persistent license state & validate heartbeat in background
      invoke<LicenseView>("license_get_state")
        .then((lv) => setLicenseState(lv))
        .catch(() => {});
      invoke<LicenseView>("license_validate_heartbeat")
        .then((lv) => setLicenseState(lv))
        .catch(() => {});

      // Check for updates once on app launch
      invoke<UpdateCheckResult>("updater_check")
        .then((upd) => {
          setUpdateCheck(upd);
          if (upd.update_available) {
            setUpdaterOpen(true);
          }
        })
        .catch(() => {});

      unlistenFs = await listen("codex:fs-changed", () => {
        refreshManifestAndTree();
      });

      const saved = await invoke<PersistedSession>("session_load");
      setCinematicBg(saved.cinematic_bg ?? false);
      if (saved.last_workspace) {
        await loadWorkspace(saved.last_workspace);
        for (const p of saved.open_tabs ?? []) {
          const name = p.split(/[/\\]/).pop() || p;
          await openFileInTab(p, name).catch(() => {});
        }
        if (saved.active_tab) {
          setActiveTabPath(saved.active_tab);
        }
      }
    } catch {
      // Standalone browser preview fallback
    }

    const onGlobalKey = (e: KeyboardEvent) => {
      if (e.ctrlKey && e.shiftKey && e.key.toLowerCase() === "p") {
        e.preventDefault();
        setPaletteMode("commands");
        setPaletteOpen(true);
      } else if (e.ctrlKey && !e.shiftKey && e.key.toLowerCase() === "p") {
        e.preventDefault();
        openQuickFiles();
      } else if (e.ctrlKey && e.shiftKey && e.key.toLowerCase() === "f") {
        e.preventDefault();
        setRightPillar("search");
      } else if (e.ctrlKey && e.shiftKey && e.key.toLowerCase() === "v") {
        e.preventDefault();
        setRightPillar("clipboard");
      } else if (e.ctrlKey && e.shiftKey && e.key.toLowerCase() === "t") {
        e.preventDefault();
        reopenLastClosedTab();
      } else if (e.ctrlKey && !e.shiftKey && (e.key === "=" || e.key === "+")) {
        e.preventDefault();
        zoomEditorFont(1);
      } else if (e.ctrlKey && !e.shiftKey && e.key === "-") {
        e.preventDefault();
        zoomEditorFont(-1);
      } else if (e.ctrlKey && !e.shiftKey && e.key === "0") {
        e.preventDefault();
        zoomEditorFont("reset");
      } else if (e.ctrlKey && !e.shiftKey && e.key === "`") {
        e.preventDefault();
        setForgeTab("terminal");
      }
    };
    const onVisibility = () => {
      if (!backdropVideoRef) return;
      if (document.hidden) {
        backdropVideoRef.pause();
      } else if (cinematicBg() && videoReady()) {
        backdropVideoRef.play().catch(() => {});
      }
    };
    document.addEventListener("visibilitychange", onVisibility);
    window.addEventListener("keydown", onGlobalKey);
    window.addEventListener("resize", clampAllPanes);
    clampAllPanes();
    onCleanup(() => {
      document.removeEventListener("visibilitychange", onVisibility);
      window.removeEventListener("keydown", onGlobalKey);
      window.removeEventListener("resize", clampAllPanes);
      unlistenFs?.();
      unlistenResize?.();
    });
  });

  const openQuickFiles = async () => {
    const root = workspaceRoot();
    if (root) {
      invoke<QuickFileItem[]>("fs_list_quick_files", { root })
        .then(setQuickFiles)
        .catch(() => {});
    }
    setPaletteMode("files");
    setPaletteOpen(true);
  };

  // Dynamically extract Oracle snippets when active Rust buffer changes
  let extractTimer: number | undefined;
  createEffect(() => {
    const tab = activeTab();
    window.clearTimeout(extractTimer);
    if (!tab || !tab.path.endsWith(".rs")) {
      setOracleSnippets([]);
      return;
    }
    const content = tab.content;
    extractTimer = window.setTimeout(async () => {
      try {
        const snips = await invoke<OracleSnippet[]>("oracle_extract_snippets", {
          source: content,
        });
        setOracleSnippets(snips);
      } catch {
        setOracleSnippets([]);
      }
    }, 220);
  });

  const combinedDiagnostics = (): ForgeDiagnostic[] => {
    const lspAll = Object.values(lspDiagnostics()).flat();
    return [...cargoDiagnostics(), ...lspAll];
  };

  const activeFileDiagnostics = () => {
    const current = activeTabPath();
    if (!current) return [];
    const normCurrent = current.replace(/\\/g, "/").toLowerCase();
    return combinedDiagnostics().filter(
      (d) => d.file && d.file.replace(/\\/g, "/").toLowerCase() === normCurrent
    );
  };

  const activeOraclePreviews = (): OracleInlinePreview[] => {
    const results = oracleResults();
    return oracleSnippets()
      .filter((s) => Boolean(results[s.id]))
      .map((s) => {
        const r = results[s.id];
        return {
          snippetId: s.id,
          endLine: s.end_line,
          success: r.success,
          timedOut: r.timed_out,
          stdout: r.stdout,
          stderr: r.stderr,
          visualHtml: r.visual_html,
          durationMs: r.duration_ms,
        };
      });
  };

  const activeBreakpointLines = () => {
    const current = activeTabPath();
    if (!current) return [];
    return breakpoints()
      .filter((b) => b.file === current)
      .map((b) => b.line);
  };

  const toggleBreakpoint = (file: string, line: number) => {
    setBreakpoints((prev) => {
      const exists = prev.some((b) => b.file === file && b.line === line);
      return exists
        ? prev.filter((b) => !(b.file === file && b.line === line))
        : [...prev, { file, line }];
    });
  };

  const startLspForWorkspace = async (root: string) => {
    const channel = new Channel<LspEvent>();
    channel.onmessage = (ev) => {
      if (ev.kind === "status") {
        setLspStatus({
          available: ev.available,
          running: ev.running,
          message: ev.message,
        });
      } else if (ev.kind === "diagnostics") {
        const mapped: ForgeDiagnostic[] = ev.diagnostics.map((d) => ({
          level: d.severity,
          message: d.message,
          file: ev.path,
          line: d.line,
          column: d.column,
          source: "lsp",
        }));
        setLspDiagnostics((prev) => ({ ...prev, [ev.path]: mapped }));
      }
    };

    try {
      const st = await invoke<LspStatus>("lsp_start", { root, onEvent: channel });
      setLspStatus(st);
    } catch (err) {
      setLspStatus({
        available: false,
        running: false,
        message: String(err),
      });
    }
  };

  const loadWorkspace = async (root: string) => {
    setWorkspaceRoot(root);
    setTabs([]);
    setActiveTabPath(null);
    setCargoDiagnostics([]);
    setLspDiagnostics({});
    setLogs([]);
    setOracleResults({});

    const [nodes, info] = await Promise.all([
      invoke<WorkspaceNode[]>("open_workspace_tree", { root }),
      invoke<CargoWorkspaceInfo>("inspect_workspace", { root }),
    ]);

    setTree(nodes);
    setCargoInfo(info);
    setSelectedBin(info.binaries[0] ?? "");
    setPtyNonce((n) => n + 1);
    invoke<QuickFileItem[]>("fs_list_quick_files", { root })
      .then(setQuickFiles)
      .catch(() => {});
    invoke("fs_watch_workspace", { root }).catch(() => {});
    startLspForWorkspace(root);
    persistSession();
  };

  const refreshManifestAndTree = async () => {
    const root = workspaceRoot();
    if (!root) return;
    const [nodes, info] = await Promise.all([
      invoke<WorkspaceNode[]>("open_workspace_tree", { root }),
      invoke<CargoWorkspaceInfo>("inspect_workspace", { root }),
    ]);
    setTree(nodes);
    setCargoInfo(info);
    const cargoTab = tabs().find((t) => t.name === "Cargo.toml");
    if (cargoTab) {
      const fresh = await invoke<string>("read_file", { path: cargoTab.path });
      setTabs((prev) =>
        prev.map((t) =>
          t.path === cargoTab.path
            ? { ...t, content: fresh, savedContent: fresh }
            : t
        )
      );
    }
  };

  const handleOpenFolder = async () => {
    const selected = await open({
      directory: true,
      multiple: false,
      title: "Open Rust Sanctum (Workspace Folder)",
    });
    if (typeof selected === "string" && selected.length > 0) {
      await loadWorkspace(selected);
    }
  };

  const createCodexEntry = async (e: Event) => {
    e.preventDefault();
    const root = workspaceRoot();
    const name = newEntryName().trim();
    const mode = newEntryMode();
    if (!root || !name || !mode) return;
    const sep = root.includes("\\") ? "\\" : "/";
    const targetPath = `${root}${sep}${name.replace(/[/\\]+/g, sep)}`;
    try {
      if (mode === "file") {
        await invoke("fs_create_file", { path: targetPath });
        await refreshManifestAndTree();
        await openFileInTab(targetPath, name.split(/[/\\]/).pop() || name);
      } else {
        await invoke("fs_create_dir", { path: targetPath });
        await refreshManifestAndTree();
      }
      setNewEntryMode(null);
      setNewEntryName("");
    } catch (err) {
      setLogs((prev) => [...prev, { text: String(err), kind: "err" }]);
      setForgeTab("output");
    }
  };

  const renameCodexNode = async (node: WorkspaceNode, newName: string) => {
    const sep = node.path.includes("\\") ? "\\" : "/";
    const idx = node.path.lastIndexOf(sep);
    const parent = idx >= 0 ? node.path.slice(0, idx) : "";
    const newPath = parent ? `${parent}${sep}${newName}` : newName;
    try {
      await invoke("fs_rename", { oldPath: node.path, newPath });
      setTabs((prev) =>
        prev.map((t) =>
          t.path === node.path ? { ...t, path: newPath, name: newName } : t
        )
      );
      if (activeTabPath() === node.path) {
        setActiveTabPath(newPath);
      }
      await refreshManifestAndTree();
    } catch (err) {
      setLogs((prev) => [...prev, { text: String(err), kind: "err" }]);
      setForgeTab("output");
    }
  };

  const deleteCodexNode = async (node: WorkspaceNode) => {
    try {
      await invoke("fs_delete", { path: node.path });
      if (tabs().some((t) => t.path === node.path)) {
        forceCloseTab(node.path);
      }
      await refreshManifestAndTree();
    } catch (err) {
      setLogs((prev) => [...prev, { text: String(err), kind: "err" }]);
      setForgeTab("output");
    }
  };

  const openFileInTab = async (
    path: string,
    name: string,
    jump?: { line: number; column?: number }
  ) => {
    const existing = tabs().find((t) => t.path === path);
    if (existing) {
      setActiveTabPath(path);
      persistSession();
      if (jump) {
        setJumpTarget({ line: jump.line, column: jump.column, nonce: Date.now() });
      }
      return;
    }

    const content = await invoke<string>("read_file", { path });
    setTabs((prev) => [
      ...prev,
      { path, name, content, savedContent: content, version: 1 },
    ]);
    setActiveTabPath(path);
    persistSession();
    if (lspStatus().running && path.endsWith(".rs")) {
      invoke("lsp_did_open", { path, text: content, version: 1 }).catch(() => {});
    }
    if (jump) {
      setJumpTarget({ line: jump.line, column: jump.column, nonce: Date.now() });
    }
  };

  const handleSelectNode = (node: WorkspaceNode) => {
    if (!node.is_dir) {
      openFileInTab(node.path, node.name).catch((err) => {
        setLogs((prev) => [
          ...prev,
          { text: `Failed to open ${node.name}: ${err}`, kind: "err" },
        ]);
      });
    }
  };

  const updateTabContent = (targetPath: string, next: string) => {
    let nextVer = 1;
    setTabs((prev) =>
      prev.map((t) => {
        if (t.path !== targetPath) return t;
        nextVer = t.version + 1;
        return { ...t, content: next, version: nextVer };
      })
    );
    if (lspStatus().running && targetPath.endsWith(".rs")) {
      window.clearTimeout(lspChangeTimer);
      const pathCopy = targetPath;
      const verCopy = nextVer;
      lspChangeTimer = window.setTimeout(() => {
        invoke("lsp_did_change", {
          path: pathCopy,
          text: next,
          version: verCopy,
        }).catch(() => {});
      }, 140);
    }
  };

  let lspChangeTimer: number | undefined;
  const updateActiveContent = (next: string) => {
    const current = activeTabPath();
    if (!current) return;
    updateTabContent(current, next);
  };

  const insertSnippetIntoActiveTab = (snippetCode: string) => {
    const tab = activeTab();
    if (!tab) return;
    const next = `${tab.content}\n${snippetCode}`;
    updateActiveContent(next);
  };

  const runOracleSnippet = async (snippet: OracleSnippet) => {
    const tab = activeTab();
    if (!tab) return;
    setOracleRunningId(snippet.id);
    setRightPillar("oracle");
    try {
      const res = await invoke<OracleRunResult>("oracle_run_snippet", {
        source: tab.content,
        snippetId: snippet.id,
        workspaceRoot: workspaceRoot() || null,
      });
      setOracleResults((prev) => ({ ...prev, [snippet.id]: res }));
    } catch (err) {
      setOracleResults((prev) => ({
        ...prev,
        [snippet.id]: {
          snippet_id: snippet.id,
          success: false,
          timed_out: false,
          stdout: "",
          stderr: String(err),
          diagnostics: [],
          duration_ms: 0,
        },
      }));
    } finally {
      setOracleRunningId(null);
      refreshSanctumLogs();
    }
  };

  const saveActiveTab = async () => {
    const tab = activeTab();
    if (!tab) return;
    try {
      await invoke("save_file", { path: tab.path, content: tab.content });
      setTabs((prev) =>
        prev.map((t) =>
          t.path === tab.path ? { ...t, savedContent: tab.content } : t
        )
      );
      if (lspStatus().running && tab.path.endsWith(".rs")) {
        invoke("lsp_did_save", { path: tab.path, text: tab.content }).catch(() => {});
      }
      if (oracleAutoRun() && tab.path.endsWith(".rs")) {
        const first =
          oracleSnippets().find((s) => s.kind === "main") ?? oracleSnippets()[0];
        if (first) {
          runOracleSnippet(first);
        }
      }
    } catch (err) {
      setLogs((prev) => [
        ...prev,
        { text: `Failed to save ${tab.name}: ${err}`, kind: "err" },
      ]);
      setForgeTab("output");
    }
  };

  const closeTab = (path: string, e?: MouseEvent) => {
    e?.stopPropagation();
    const tab = tabs().find((t) => t.path === path);
    if (!tab) return;
    if (tab.content !== tab.savedContent) {
      setPendingCloseTab(tab);
      return;
    }
    forceCloseTab(path);
  };

  const forceCloseTab = (path: string) => {
    const closing = tabs().find((t) => t.path === path);
    if (closing) {
      setClosedTabs((prev) => [
        ...prev.filter((x) => x.path !== closing.path).slice(-19),
        { path: closing.path, name: closing.name },
      ]);
    }
    const nextTabs = tabs().filter((t) => t.path !== path);
    setTabs(nextTabs);
    if (activeTabPath() === path) {
      setActiveTabPath(nextTabs.length ? nextTabs[nextTabs.length - 1].path : null);
    }
    setPendingCloseTab(null);
    persistSession();
  };

  const saveAndClosePendingTab = async () => {
    const tab = pendingCloseTab();
    if (!tab) return;
    await invoke("save_file", { path: tab.path, content: tab.content });
    forceCloseTab(tab.path);
  };

  const closeTerminal = async () => {
    await invoke("pty_kill").catch(() => {});
  };

  const minimizeWindow = () => {
    try {
      getCurrentWindow().minimize().catch(() => {});
    } catch {}
  };
  const toggleMaximizeWindow = () => {
    try {
      getCurrentWindow().toggleMaximize().catch(() => {});
    } catch {}
  };
  const closeWindow = () => {
    try {
      getCurrentWindow().close().catch(() => {});
    } catch {}
  };

  const triggerForge = async (
    action: "check" | "build" | "run" | "test" | "clippy"
  ) => {
    const root = workspaceRoot();
    if (!root || forgeRunning()) return;

    for (const tab of tabs()) {
      if (tab.content !== tab.savedContent) {
        await invoke("save_file", { path: tab.path, content: tab.content });
        setTabs((prev) =>
          prev.map((t) =>
            t.path === tab.path ? { ...t, savedContent: tab.content } : t
          )
        );
      }
    }

    setForgeRunning(true);
    setCargoDiagnostics([]);
    setLogs([]);
    setForgeTab(action === "run" || action === "test" ? "output" : "diagnostics");

    const channel = new Channel<ForgeEvent>();
    channel.onmessage = (ev) => {
      if (ev.kind === "started") {
        setLogs((prev) => [...prev, { text: `$ ${ev.command}`, kind: "cmd" }]);
      } else if (ev.kind === "diagnostic") {
        setCargoDiagnostics((prev) => [
          ...prev,
          {
            level: ev.level,
            message: ev.message,
            file: ev.file,
            line: ev.line,
            column: ev.column,
            rendered: ev.rendered,
            source: "cargo",
          },
        ]);
        if (ev.rendered) {
          setLogs((prev) => [...prev, { text: ev.rendered!, kind: "stderr" }]);
        }
      } else if (ev.kind === "stdout") {
        setLogs((prev) => [...prev, { text: ev.line, kind: "stdout" }]);
      } else if (ev.kind === "stderr") {
        setLogs((prev) => [...prev, { text: ev.line, kind: "stderr" }]);
      } else if (ev.kind === "finished") {
        setForgeRunning(false);
        const summary = `Process exited with code ${ev.code} in ${(ev.duration_ms / 1000).toFixed(2)}s`;
        setLogs((prev) => [
          ...prev,
          { text: summary, kind: ev.success ? "ok" : "err" },
        ]);
        refreshSanctumLogs();
      }
    };

    try {
      await invoke("run_forge", {
        root,
        action,
        release: releaseMode(),
        bin: selectedBin() || null,
        target: targetTriple() === "native" ? null : targetTriple(),
        allFeatures: cargoAllFeatures(),
        noDefaultFeatures: cargoNoDefault(),
        features: cargoFeaturesText().trim() || null,
        onEvent: channel,
      });
    } catch (err) {
      setForgeRunning(false);
      setLogs((prev) => [...prev, { text: String(err), kind: "err" }]);
    }
  };

  const stopForge = async () => {
    await invoke("stop_forge").catch(() => {});
    setForgeRunning(false);
  };

  const jumpToDiagnostic = (diag: ForgeDiagnostic) => {
    if (!diag.file) return;
    const parts = diag.file.split(/[/\\]/);
    const name = parts[parts.length - 1] || diag.file;
    openFileInTab(diag.file, name, {
      line: diag.line ?? 1,
      column: diag.column,
    }).catch(() => {});
  };

  const jumpInActiveFile = (line: number, column?: number) => {
    setJumpTarget({ line, column, nonce: Date.now() });
  };

  const paletteCommands = (): PaletteCommand[] => [
    { id: "open", category: "File", label: "Open Sanctum (Workspace Folder)", run: handleOpenFolder },
    { id: "quick", category: "File", label: "Quick Open File", shortcut: "Ctrl+P", run: openQuickFiles },
    { id: "save", category: "File", label: "Save Active Scroll", shortcut: "Ctrl+S", run: saveActiveTab },
    { id: "new-file", category: "File", label: "New File in Codex", run: () => setNewEntryMode("file") },
    { id: "new-dir", category: "File", label: "New Folder in Codex", run: () => setNewEntryMode("dir") },
    { id: "search", category: "Edit", label: "Global Search & Replace", shortcut: "Ctrl+Shift+F", run: () => setRightPillar("search") },
    { id: "check", category: "Forge", label: "Cargo Check (Augury)", run: () => triggerForge("check") },
    { id: "clippy", category: "Forge", label: "Cargo Clippy (Censor)", run: () => triggerForge("clippy") },
    { id: "test", category: "Forge", label: "Cargo Test (Trial)", run: () => triggerForge("test") },
    { id: "build", category: "Forge", label: "Cargo Build", run: () => triggerForge("build") },
    { id: "run", category: "Forge", label: "Cargo Run (Ignite)", run: () => triggerForge("run") },
    { id: "stop-forge", category: "Forge", label: "Stop Active Cargo Process", run: stopForge },
    { id: "term-respawn", category: "Forge", label: "Respawn Interactive Terminal", run: () => { setForgeTab("terminal"); setPtyNonce((n) => n + 1); } },
    { id: "term-close", category: "Forge", label: "Close Interactive Terminal", run: closeTerminal },
    { id: "oracle", category: "View / Pillars", label: "The Oracle (Live Snippets)", run: () => setRightPillar("oracle") },
    { id: "forum", category: "View / Pillars", label: "The Forum (Crates Browser)", run: () => setRightPillar("forum") },
    { id: "pantheon", category: "View / Pillars", label: "The Pantheon (Extensions)", run: () => setRightPillar("pantheon") },
    { id: "annals", category: "View / Pillars", label: "The Annals (Visual Git & Actions)", run: () => setRightPillar("annals") },
    { id: "tribunal", category: "View / Pillars", label: "The Tribunal (DAP Debugger)", run: () => setRightPillar("tribunal") },
    { id: "rusttools", category: "View / Pillars", label: "Deep Rust Tooling & Crucible (ASM/MIR/LLVM-IR, Cov, Bloat)", run: () => setRightPillar("rusttools") },
    { id: "studio", category: "View / Pillars", label: "IDE Studio Tools (Courier, Alchemist, Tablet)", run: () => setRightPillar("studio") },
    { id: "domains", category: "View / Pillars", label: "Domain Studios (Rustdoc, Bitfield, DB, Probe-RS, WSL2/SSH, Docker)", run: () => setRightPillar("domains") },
    { id: "pro-ext", category: "View / Pillars", label: "Pro Rust Extensions (Serde, Criterion, Tracing, WS/GraphQL/gRPC, Shader, Binary)", run: () => setRightPillar("pro") },
    { id: "format-rust", category: "Editor", label: "Format Active Rust File (rustfmt)", shortcut: "Ctrl+Shift+I", run: formatActiveRustFile },
    { id: "goto-line", category: "Editor", label: "Go to Line / Column...", shortcut: "Ctrl+G", run: () => setOpenGotoLineSeq((n) => n + 1) },
    { id: "toggle-wrap", category: "Editor", label: "Toggle Word Wrap", shortcut: "Alt+Z", run: () => setWordWrap((v) => !v) },
    { id: "toggle-ws", category: "Editor", label: "Toggle Render Whitespace", run: () => setShowWhitespace((v) => !v) },
    { id: "zoom-in", category: "Editor", label: "Editor Font Zoom In", shortcut: "Ctrl+=", run: () => zoomEditorFont(1) },
    { id: "zoom-out", category: "Editor", label: "Editor Font Zoom Out", shortcut: "Ctrl+-", run: () => zoomEditorFont(-1) },
    { id: "zoom-reset", category: "Editor", label: "Editor Font Reset (14px)", shortcut: "Ctrl+0", run: () => zoomEditorFont("reset") },
    { id: "reopen-tab", category: "File", label: "Reopen Last Closed Tab", shortcut: "Ctrl+Shift+T", run: reopenLastClosedTab },
    { id: "clipboard", category: "Edit", label: "The Scribe (Clipboard History)", shortcut: "Ctrl+Shift+V", run: () => setRightPillar("clipboard") },
    { id: "themes", category: "View / Pillars", label: "Theme & Keymap Studio", run: () => setRightPillar("themes") },
    { id: "aichat", category: "AI", label: "BYOK AI Chat", run: () => setRightPillar("aichat") },
    { id: "antigravity", category: "AI", label: "Antigravity (agy acp)", run: () => setRightPillar("antigravity") },
    { id: "api-keys", category: "AI", label: "Manage API Keys & Endpoints", run: () => setApiKeysOpen(true) },
    { id: "logs", category: "View / Pillars", label: "Sanctum Logs", run: () => { setRightPillar("logs"); refreshSanctumLogs(); } },
    {
      id: "backdrop",
      category: "View / Pillars",
      label: "Toggle Still / Cinematic Backdrop",
      run: () => {
        setCinematicBg((v) => !v);
        persistSession();
      },
    },
    { id: "polyglot-run", category: "Forge", label: "Polyglot: Run Active File", shortcut: "F5", run: runPolyglotActiveFile },
    { id: "multi-lsp", category: "Language", label: "LSP: Attach Language Server for Active File", run: attachLspForActiveFile },
    { id: "refs-tab", category: "Editor", label: "View References & Bookmarks", run: () => setForgeTab("refs") },
    { id: "term-new-ps", category: "Forge", label: "Terminal: New PowerShell Tab", run: () => addTerminalTab("powershell", "PowerShell") },
    { id: "term-new-bash", category: "Forge", label: "Terminal: New Git Bash / Bash Tab", run: () => addTerminalTab("git-bash", "Bash") },
    { id: "term-new-wsl", category: "Forge", label: "Terminal: New WSL2 Tab", run: () => addTerminalTab("wsl", "WSL2") },
    { id: "help-docs", category: "Help", label: "Sanctum Documentation", run: () => setHelpModal("docs") },
    { id: "help-shortcuts", category: "Help", label: "Keyboard Shortcuts", run: () => setHelpModal("shortcuts") },
    { id: "help-license", category: "Help", label: "License & Activation...", run: () => setLicenseModalOpen(true) },
    { id: "help-updates", category: "Help", label: "Check for Updates...", run: () => setUpdaterOpen(true) },
    { id: "help-about", category: "Help", label: "About Angeronia", run: () => setHelpModal("about") },
    {
      id: "lang-auto",
      category: "Language",
      label: "Language: Auto-Detect Syntax Highlighting",
      run: () => {
        const p = activeTabPath();
        if (!p) return;
        setLanguageOverrides((prev) => {
          const next = { ...prev };
          delete next[p];
          return next;
        });
      },
    },
    ...SUPPORTED_LANGUAGES.map((lang) => ({
      id: `lang-${lang}`,
      category: "Language",
      label: `Language: Switch Syntax Highlighting -> ${lang}`,
      run: () => {
        const p = activeTabPath();
        if (!p) return;
        setLanguageOverrides((prev) => ({ ...prev, [p]: lang }));
      },
    })),
    { id: "win-min", category: "Window", label: "Minimize Window", run: minimizeWindow },
    { id: "win-max", category: "Window", label: "Maximize / Restore Window", run: toggleMaximizeWindow },
    { id: "win-close", category: "Window", label: "Close Angeronia", run: closeWindow },
  ];

  const topMenus = (): MenuCategory[] => [
    {
      id: "file",
      label: "File",
      items: [
        { label: "Open Sanctum...", run: handleOpenFolder },
        { label: "Quick Open File...", shortcut: "Ctrl+P", run: openQuickFiles },
        { label: "Save Active Scroll", shortcut: "Ctrl+S", run: saveActiveTab },
        { label: "", divider: true },
        { label: "New File...", run: () => setNewEntryMode("file") },
        { label: "New Folder...", run: () => setNewEntryMode("dir") },
        { label: "", divider: true },
        { label: "Exit", run: closeWindow },
      ],
    },
    {
      id: "edit",
      label: "Edit",
      items: [
        { label: "Global Search & Replace", shortcut: "Ctrl+Shift+F", run: () => setRightPillar("search") },
        { label: "Command Palette", shortcut: "Ctrl+Shift+P", run: () => { setPaletteMode("commands"); setPaletteOpen(true); } },
      ],
    },
    {
      id: "forge",
      label: "Forge",
      items: [
        { label: "Check (Augury)", run: () => triggerForge("check") },
        { label: "Clippy (Censor)", run: () => triggerForge("clippy") },
        { label: "Test (Trial)", run: () => triggerForge("test") },
        { label: "Build", run: () => triggerForge("build") },
        { label: "Run (Ignite)", run: () => triggerForge("run") },
        { label: "", divider: true },
        { label: "Open Terminal", run: () => setForgeTab("terminal") },
        { label: "Close Terminal", run: closeTerminal },
      ],
    },
    {
      id: "view",
      label: "View",
      items: [
        { label: "The Oracle (Snippets)", run: () => setRightPillar("oracle") },
        { label: "The Forum (Crates)", run: () => setRightPillar("forum") },
        { label: "The Pantheon (Extensions)", run: () => setRightPillar("pantheon") },
        { label: "The Annals (Git & Actions)", run: () => setRightPillar("annals") },
        { label: "The Tribunal (Debugger)", run: () => setRightPillar("tribunal") },
        { label: "Deep Rust Tooling & Crucible", run: () => setRightPillar("rusttools") },
        { label: "IDE Studio Extensions", run: () => setRightPillar("studio") },
        { label: "Domain Studios (Docs, Bits, DB, Probe, Remote, Docker)", run: () => setRightPillar("domains") },
        { label: "Pro Extensions (Serde, Bench, Net, Shader, Binary)", run: () => setRightPillar("pro") },
        { label: "The Scribe (Clipboard History)", shortcut: "Ctrl+Shift+V", run: () => setRightPillar("clipboard") },
        { label: "Theme & Keymap Studio", run: () => setRightPillar("themes") },
        { label: "", divider: true },
        { label: "Toggle Still / Cinematic Backdrop", run: () => { setCinematicBg((v) => !v); persistSession(); } },
      ],
    },
    {
      id: "tools",
      label: "Tools",
      items: [
        { label: "BYOK AI Chat", run: () => setRightPillar("aichat") },
        { label: "Antigravity (agy acp)", run: () => setRightPillar("antigravity") },
        { label: "", divider: true },
        { label: "API Keys & Provider Endpoints...", run: () => setApiKeysOpen(true) },
        { label: "Sanctum Logs", run: () => { setRightPillar("logs"); refreshSanctumLogs(); } },
      ],
    },
    {
      id: "help",
      label: "Help",
      items: [
        { label: "Documentation", run: () => setHelpModal("docs") },
        { label: "Keyboard Shortcuts", run: () => setHelpModal("shortcuts") },
        { label: "", divider: true },
        { label: "License & Activation...", run: () => setLicenseModalOpen(true) },
        { label: "Check for Updates...", run: () => setUpdaterOpen(true) },
        { label: "", divider: true },
        { label: "About Angeronia", run: () => setHelpModal("about") },
      ],
    },
  ];

  return (
    <div class={`imperial-shell ${cinematicBg() ? "cinematic-bg" : "still-bg"}`}>
      {/* Full-Window Backdrop Layer (Still default, Cinematic Google Flow video, or Aurora fallback) */}
      <div class="imperial-backdrop-layer" aria-hidden="true">
        <Show when={!cinematicBg() && stillReady()}>
          <img
            src="/backdrop/angeronia-still.png"
            alt=""
            class="imperial-backdrop-media"
            onError={() => setStillReady(false)}
          />
        </Show>
        <Show when={cinematicBg() && videoReady()}>
          <video
            ref={backdropVideoRef}
            src="/backdrop/angeronia-flow.mp4"
            class="imperial-backdrop-media"
            autoplay
            loop
            muted
            playsinline
            onError={() => setVideoReady(false)}
          />
        </Show>
        <div
          class={`imperial-aurora-layer ${cinematicBg() ? "animated" : ""}`}
        />
        <div class="imperial-backdrop-scrim" />
      </div>

      <CommandPalette
        open={paletteOpen()}
        mode={paletteMode()}
        commands={paletteCommands()}
        files={quickFiles()}
        onClose={() => setPaletteOpen(false)}
        onSelectFile={(f) => openFileInTab(f.path, f.name)}
      />

      <HelpModals
        active={helpModal()}
        appVersion="0.2.0"
        rustEdition={status().rust_edition}
        modules={status().modules}
        commands={paletteCommands()}
        onClose={() => setHelpModal(null)}
      />

      <ApiKeysModal
        open={apiKeysOpen()}
        onClose={() => setApiKeysOpen(false)}
        onProvidersUpdated={setAiProviders}
      />

      <LicenseModal
        open={licenseModalOpen()}
        license={licenseState()}
        onClose={() => setLicenseModalOpen(false)}
        onLicenseUpdated={(next) => setLicenseState(next)}
      />

      <UpdaterModal
        open={updaterOpen()}
        initialCheck={updateCheck()}
        onClose={() => setUpdaterOpen(false)}
        onChecked={(res) => setUpdateCheck(res)}
      />

      <Show when={pendingCloseTab()}>
        {(tab) => (
          <div class="palette-backdrop" onClick={() => setPendingCloseTab(null)}>
            <div class="confirm-modal" onClick={(e) => e.stopPropagation()}>
              <h3>📜 Unsaved Scroll</h3>
              <p>
                <strong>{tab().name}</strong> has unsaved changes. Seal them to disk before closing?
              </p>
              <div class="badge-row">
                <button
                  type="button"
                  class="imperial-btn primary"
                  onClick={saveAndClosePendingTab}
                >
                  Save &amp; Close
                </button>
                <button
                  type="button"
                  class="imperial-btn danger"
                  onClick={() => forceCloseTab(tab().path)}
                >
                  Discard
                </button>
                <button
                  type="button"
                  class="imperial-btn"
                  onClick={() => setPendingCloseTab(null)}
                >
                  Cancel
                </button>
              </div>
            </div>
          </div>
        )}
      </Show>

      {/* Top Imperial Header */}
      <header
        class="imperial-header"
        data-tauri-drag-region
        onDblClick={(e) => {
          if ((e.target as HTMLElement).closest("button, select, input, .menu-wrapper")) {
            return;
          }
          toggleMaximizeWindow();
        }}
      >
        <div class="crest-group" data-tauri-drag-region>
          <div class="crest-emblem">
            <img src={angeroniaIcon} alt="Angeronia Crest" class="crest-icon-img" />
          </div>
          <div>
            <div class="titlebar-brand-row" data-tauri-drag-region>
              <span class="crest-title">{status().app_name}</span>
              <Show when={workspaceRoot()}>
                <span class="titlebar-context">
                  — {cargoInfo()?.packages[0] || workspaceRoot().split(/[/\\]/).pop()}
                  {activeTab() ? ` / ${activeTab()!.name}` : ""}
                </span>
              </Show>
            </div>
            <MenuBar menus={topMenus()} />
          </div>
        </div>

        <div class="header-actions">
          <div class="header-group">
            <button
              class="imperial-btn"
              onClick={handleOpenFolder}
              data-tip="Open Sanctum — Select any local Rust/Cargo project folder"
            >
              <FolderOpen size={14} />
              Open
            </button>

            <button
              class="imperial-btn"
              disabled={!activeTab() || activeTab()!.content === activeTab()!.savedContent}
              onClick={saveActiveTab}
              data-tip="Seal Scroll (Ctrl+S) — Save active file changes to disk"
            >
              <Save size={14} />
              Save
            </button>
          </div>

          <div class="header-group forge-pill-group">
            <Show when={(cargoInfo()?.binaries.length ?? 0) > 1}>
              <select
                class="imperial-select"
                value={selectedBin()}
                onChange={(e) => setSelectedBin(e.currentTarget.value)}
                data-tip="Select target binary crate for Cargo build & run"
              >
                <For each={cargoInfo()?.binaries ?? []}>
                  {(bin) => <option value={bin}>{bin}</option>}
                </For>
              </select>
            </Show>

            <select
              class="imperial-select"
              value={targetTriple()}
              onChange={(e) => setTargetTriple(e.currentTarget.value)}
              data-tip="Target architecture for Cargo build/check"
            >
              <option value="native">native</option>
              <option value="wasm32-unknown-unknown">wasm32</option>
            </select>

            <button
              class={`imperial-btn ${releaseMode() ? "active-toggle" : ""}`}
              onClick={() => setReleaseMode((r) => !r)}
              data-tip="Toggle Debug vs --release optimization profile"
            >
              {releaseMode() ? "Release" : "Debug"}
            </button>

            <button
              class="imperial-btn"
              disabled={!workspaceRoot() || forgeRunning()}
              onClick={() => triggerForge("check")}
              data-tip="Augury (cargo check) — Fast type & borrow-checker verification"
            >
              <CheckCircle2 size={14} />
              Check
            </button>

            <button
              class="imperial-btn"
              disabled={!workspaceRoot() || forgeRunning()}
              onClick={() => triggerForge("clippy")}
              data-tip="Censor (cargo clippy) — Run Rust lints & idiomatic checks"
            >
              <Sparkles size={14} />
              Clippy
            </button>

            <button
              class="imperial-btn"
              disabled={!workspaceRoot() || forgeRunning()}
              onClick={() => triggerForge("test")}
              data-tip="Trial (cargo test) — Execute unit & integration tests"
            >
              <FlaskConical size={14} />
              Test
            </button>

            <button
              class="imperial-btn"
              disabled={!workspaceRoot() || forgeRunning()}
              onClick={() => triggerForge("build")}
              data-tip="The Forge (cargo build) — Compile workspace artifacts"
            >
              <Hammer size={14} />
              Build
            </button>

            <Show
              when={!forgeRunning()}
              fallback={
                <button
                  class="imperial-btn danger"
                  onClick={stopForge}
                  data-tip="Halt The Forge — Terminate active Cargo process"
                >
                  <Square size={14} />
                  Stop
                </button>
              }
            >
              <button
                class="imperial-btn primary"
                disabled={!workspaceRoot()}
                onClick={() => triggerForge("run")}
                data-tip="Ignite (cargo run) — Compile and execute the active binary"
              >
                <Play size={14} />
                Run
              </button>
            </Show>
            <button
              class="imperial-btn"
              disabled={!activeTab()}
              onClick={runPolyglotActiveFile}
              data-tip="Polyglot Run (F5) — Compile & run active file (.py, .go, .zig, .ts, .c, .cpp, .rs, etc.)"
            >
              <Play size={14} />
              File
            </button>
          </div>

          <div class="header-group">
            <LicenseBadge
              tier={licenseState().tier}
              trialDaysLeft={licenseState().trial_days_left}
              compact
              onClick={() => setLicenseModalOpen(true)}
            />
            <button
              class="imperial-btn"
              onClick={() => {
                setPaletteMode("commands");
                setPaletteOpen(true);
              }}
              data-tip="Command Palette (Ctrl+Shift+P) — Quick Open (Ctrl+P)"
            >
              <CommandIcon size={14} />
            </button>

            <button
              class={`imperial-btn ${cinematicBg() ? "active-toggle" : ""}`}
              onClick={() => {
                setCinematicBg((v) => !v);
                persistSession();
              }}
              data-tip="Backdrop Mode — Switch between Cinematic Animated Aura and Still Focus Background"
            >
              <Film size={13} />
              {cinematicBg() ? "Cinematic" : "Still"}
            </button>
          </div>

          <div class="win-controls">
            <button
              type="button"
              class="win-btn"
              onClick={minimizeWindow}
              title="Minimize"
            >
              <Minus size={13} />
            </button>
            <button
              type="button"
              class="win-btn"
              onClick={toggleMaximizeWindow}
              title={isMaximized() ? "Restore Window" : "Maximize Window"}
            >
              {isMaximized() ? <Copy size={11} /> : <Maximize2 size={12} />}
            </button>
            <button
              type="button"
              class="win-btn close"
              onClick={closeWindow}
              title="Close Angeronia"
            >
              <X size={13} />
            </button>
          </div>
        </div>
      </header>

      {/* Main 4-Column Sanctum Body */}
      <main
        class="sanctum-body"
        style={{
          "--sidebar-w": `${sidebarWidth()}px`,
          "--oracle-w": `${oracleWidth()}px`,
          "--forge-h": `${forgeHeight()}px`,
        }}
      >
        {/* Left Pillar Rail */}
        <nav class="pillar-rail" aria-label="Sanctum Pillars">
          <button
            class={`pillar-tab ${rightPillar() === "oracle" ? "active" : ""}`}
            onClick={() => setRightPillar("oracle")}
            data-tip="The Oracle — Live Contained Snippet Preview"
          >
            <Sparkles size={19} />
          </button>
          <button
            class={`pillar-tab ${rightPillar() === "forum" ? "active" : ""}`}
            onClick={() => setRightPillar("forum")}
            data-tip="The Forum — Cargo Crates Browser & Installer"
          >
            <Package size={19} />
          </button>
          <button
            class={`pillar-tab ${rightPillar() === "pantheon" ? "active" : ""}`}
            onClick={() => setRightPillar("pantheon")}
            data-tip="The Pantheon — Extensions, Conflicts & Toolchains"
          >
            <Puzzle size={19} />
          </button>
          <button
            class={`pillar-tab ${rightPillar() === "annals" ? "active" : ""}`}
            onClick={() => setRightPillar("annals")}
            data-tip="The Annals — Visual Git Studio & GitHub Actions"
          >
            <GitBranch size={19} />
          </button>
          <div class="pillar-divider" />
          <button
            class={`pillar-tab ${rightPillar() === "search" ? "active" : ""}`}
            onClick={() => setRightPillar("search")}
            data-tip="Global Search & Replace (Ctrl+Shift+F)"
          >
            <Search size={19} />
          </button>
          <button
            class={`pillar-tab ${rightPillar() === "tribunal" ? "active" : ""}`}
            onClick={() => setRightPillar("tribunal")}
            data-tip="The Tribunal — DAP Debugger, Breakpoints & Watch Studio"
          >
            <Bug size={19} />
          </button>
          <button
            class={`pillar-tab ${rightPillar() === "rusttools" ? "active" : ""}`}
            onClick={() => setRightPillar("rusttools")}
            data-tip="Deep Rust — Macro Expand, Trait/Unsafe Audit, Security & Bench"
          >
            <Microscope size={19} />
          </button>
          <button
            class={`pillar-tab ${rightPillar() === "studio" ? "active" : ""}`}
            onClick={() => setRightPillar("studio")}
            data-tip="IDE Studios — Courier REST Client, Alchemist Workbench & Tablet Notes"
          >
            <Wrench size={19} />
          </button>
          <button
            class={`pillar-tab ${rightPillar() === "domains" ? "active" : ""}`}
            onClick={() => setRightPillar("domains")}
            data-tip="Domain Studios — Rustdoc Preview, Bitfield/repr(C), SQLx/SQLite, Probe-RS, WSL2/SSH, Docker"
          >
            <Cpu size={19} />
          </button>
          <button
            class={`pillar-tab ${rightPillar() === "pro" ? "active" : ""}`}
            onClick={() => setRightPillar("pro")}
            data-tip="Pro Rust Extensions — Serde Generator, Criterion, Backtrace, Tracing, WS/GraphQL/gRPC, Shader, Binary"
          >
            <Columns2 size={19} />
          </button>
          <button
            class={`pillar-tab ${rightPillar() === "clipboard" ? "active" : ""}`}
            onClick={() => setRightPillar("clipboard")}
            data-tip="The Scribe — Multi-entry Clipboard History (Ctrl+Shift+V)"
          >
            <Clipboard size={19} />
          </button>
          <button
            class={`pillar-tab ${rightPillar() === "themes" ? "active" : ""}`}
            onClick={() => setRightPillar("themes")}
            data-tip="Theme & Keymap Studio — Palettes, Font Size & Custom Shortcuts"
          >
            <Palette size={19} />
          </button>
          <button
            class={`pillar-tab ${rightPillar() === "aichat" ? "active" : ""}`}
            onClick={() => setRightPillar("aichat")}
            data-tip="BYOK AI Chat — Multi-provider streaming, reasoning, @files & history"
          >
            <Bot size={19} />
          </button>
          <button
            class={`pillar-tab ${rightPillar() === "antigravity" ? "active" : ""}`}
            onClick={() => setRightPillar("antigravity")}
            data-tip="Antigravity (agy acp) — Agent Client Protocol chat & Turbo mode"
          >
            <Orbit size={19} />
          </button>
          <button
            class={`pillar-tab ${rightPillar() === "logs" ? "active" : ""}`}
            onClick={() => {
              setRightPillar("logs");
              refreshSanctumLogs();
            }}
            data-tip="Sanctum Logs — Bounded error & panic log viewer"
          >
            <ShieldAlert size={19} />
          </button>
        </nav>

        {/* Codex File Explorer */}
        <aside class="sanctum-sidebar">
          <div class="panel-heading">
            <span>Codex</span>
            <div class="codex-head-actions">
              <Show when={workspaceRoot()}>
                <button
                  type="button"
                  class="tab-close"
                  onClick={() => setNewEntryMode("file")}
                  title="New File"
                >
                  <FilePlus2 size={13} />
                </button>
                <button
                  type="button"
                  class="tab-close"
                  onClick={() => setNewEntryMode("dir")}
                  title="New Folder"
                >
                  <FolderPlus size={13} />
                </button>
                <button
                  type="button"
                  class="tab-close"
                  onClick={refreshManifestAndTree}
                  title="Refresh Codex file tree"
                >
                  <RotateCw size={12} />
                </button>
              </Show>
            </div>
          </div>

          <Show when={newEntryMode()}>
            <form class="codex-new-form" onSubmit={createCodexEntry}>
              <input
                class="imperial-input"
                value={newEntryName()}
                onInput={(e) => setNewEntryName(e.currentTarget.value)}
                placeholder={
                  newEntryMode() === "file"
                    ? "e.g. src/helper.rs"
                    : "e.g. src/utils"
                }
              />
              <button type="submit" class="imperial-btn primary">
                OK
              </button>
              <button
                type="button"
                class="tab-close"
                onClick={() => setNewEntryMode(null)}
              >
                <X size={13} />
              </button>
            </form>
          </Show>

          <div class="codex-scroll">
            <Show
              when={tree().length > 0}
              fallback={
                <div class="codex-empty">
                  Open a Rust project folder using <strong>Open</strong> to
                  inspect files, edit code, and run Cargo.
                </div>
              }
            >
              <FileTree
                nodes={tree()}
                activePath={activeTabPath()}
                onSelectFile={handleSelectNode}
                onRenameNode={renameCodexNode}
                onDeleteNode={deleteCodexNode}
              />
            </Show>
          </div>

          <div
            class="pane-resizer-h"
            onMouseDown={startVisualStageDrag}
            title="Resize Visual Stage"
          />

          <div class="visual-stage-dock" style={{ height: `${visualStageHeight()}px` }}>
            <Show
              when={isPaid()}
              fallback={
                <div class="codex-empty" style={{ padding: "14px" }}>
                  👁️ <strong>Visual Stage</strong> (AST Outline, Call/Ownership SVG, Memory Map, Module Graph) requires a Paid license.
                </div>
              }
            >
              <VisualStagePanel
                workspaceRoot={workspaceRoot()}
                activePath={activeTab()?.path ?? ""}
                activeCode={activeTab()?.content ?? ""}
                diagCount={combinedDiagnostics().length}
                errorCount={combinedDiagnostics().filter((d) => d.level === "error").length}
                onJumpToLine={(ln) => jumpInActiveFile(ln)}
              />
            </Show>
          </div>
        </aside>

        <div
          class={`pane-resizer-v ${activeDragAxis() === "sidebar" ? "dragging" : ""}`}
          onMouseDown={(e) => startPaneDrag("sidebar", e)}
          title="Resize Codex Sidebar (±30%)"
        />

        {/* Center Scriptorium + Bottom Forge Split */}
        <div class="workspace-main">
          <section class="scriptorium-stage">
            <div class="editor-tabs">
              <For each={tabs()}>
                {(tab) => {
                  const isDirty = () => tab.content !== tab.savedContent;
                  return (
                    <div
                      class={`editor-tab ${activeTabPath() === tab.path ? "active" : ""}`}
                      onClick={() => {
                        setActiveDiff(null);
                        setActiveTabPath(tab.path);
                        persistSession();
                      }}
                    >
                      <FileCode2 size={13} />
                      <span>{tab.name}</span>
                      <Show when={isDirty()}>
                        <span class="dirty-dot">•</span>
                      </Show>
                      <button
                        type="button"
                        class="tab-close"
                        onClick={(e) => closeTab(tab.path, e)}
                        title="Close tab"
                      >
                        <X size={12} />
                      </button>
                    </div>
                  );
                }}
              </For>
              <Show when={tabs().length > 0}>
                <button
                  type="button"
                  class={`split-toggle-btn ${splitOpen() ? "active" : ""}`}
                  onClick={() => setSplitOpen((v) => !v)}
                  title="Toggle Split Editor Pane"
                >
                  <Columns2 size={13} />
                  {splitOpen() ? "Unsplit" : "Split"}
                </button>
              </Show>
            </div>

            <Show
              when={!activeDiff()}
              fallback={
                <DiffView
                  file={activeDiff()!.file}
                  original={activeDiff()!.original}
                  modified={activeDiff()!.modified}
                  onApplyModified={async (file, modified) => {
                    const existing = tabs().find((t) => t.path === file);
                    if (existing) {
                      updateTabContent(file, modified);
                    }
                    await invoke("save_file", { path: file, content: modified }).catch(() => {});
                    setTabs((prev) =>
                      prev.map((t) =>
                        t.path === file ? { ...t, content: modified, savedContent: modified } : t,
                      ),
                    );
                    setActiveDiff(null);
                  }}
                  onClose={() => setActiveDiff(null)}
                />
              }
            >
              <Show
                when={activeTab()}
                fallback={
                  <div class="scriptorium-empty">
                    <div class="ornate-welcome">
                      <h2>🏛️ The Scriptorium Awaits</h2>
                      <p>
                        Open any Rust workspace on disk—or press{" "}
                        <code>Ctrl+Shift+P</code> for the Command Palette and{" "}
                        <code>Ctrl+P</code> for Quick Open.
                      </p>
                      <button class="imperial-btn primary" onClick={handleOpenFolder}>
                        <FolderOpen size={15} />
                        Open Rust Workspace
                      </button>
                    </div>
                  </div>
                }
              >
                {(tab) => (
                  <div style={{ display: "flex", "flex-direction": "column", height: "100%", "min-height": 0 }}>
                    <Show when={breadcrumbs().length > 0}>
                      <div class="breadcrumbs-bar">
                        <span class="crumb-file">{tab().name}</span>
                        <For each={breadcrumbs()}>
                          {(bc) => (
                            <>
                              <span class="crumb-sep">›</span>
                              <button
                                type="button"
                                class="crumb-btn"
                                onClick={() => jumpInActiveFile(bc.line)}
                              >
                                <span class="gold-badge">{bc.kind}</span> {bc.name}
                              </button>
                            </>
                          )}
                        </For>
                      </div>
                    </Show>
                  <div class={`editor-panes-grid ${splitOpen() ? "split" : ""}`} style={{ flex: 1, "min-height": 0 }}>
                    <CodeEditor
                      filePath={tab().path}
                      value={tab().content}
                      languageOverride={activeLanguageOverride()}
                      lspActive={lspStatus().running}
                      wordWrap={wordWrap()}
                      showWhitespace={showWhitespace()}
                      openGotoLineSeq={openGotoLineSeq()}
                      diagnostics={activeFileDiagnostics()}
                      oraclePreviews={activeOraclePreviews()}
                      breakpointLines={activeBreakpointLines()}
                      bookmarkLines={bookmarks()[tab().path] ?? []}
                      coveredLines={activeCoverage().covered}
                      uncoveredLines={activeCoverage().uncovered}
                      gitHunks={gitHunks()}
                      activeBlame={activeBlame()}
                      insertTextSignal={insertTextSignal()}
                      jumpTo={jumpTarget()}
                      onChange={updateActiveContent}
                      onSave={saveActiveTab}
                      onFormatRequest={formatActiveRustFile}
                      onToggleBreakpoint={(ln) => toggleBreakpoint(tab().path, ln)}
                      onToggleBookmark={(ln) => toggleBookmark(tab().path, ln)}
                      onCursorLineChange={refreshBreadcrumbs}
                      onTelemetryChange={setEditorTelemetry}
                      onToggleWordWrap={() => setWordWrap((v) => !v)}
                      onShowReferences={(refs) => {
                        setReferencesList(refs);
                        setForgeTab("refs");
                      }}
                      onWorkspaceModified={async () => {
                        await refreshManifestAndTree();
                        for (const openT of tabs()) {
                          const fresh = await invoke<string>("read_file", { path: openT.path }).catch(() => null);
                          if (fresh !== null) {
                            setTabs((prev) =>
                              prev.map((x) =>
                                x.path === openT.path ? { ...x, content: fresh, savedContent: fresh } : x,
                              ),
                            );
                          }
                        }
                      }}
                      onCopyText={recordClipboardEntry}
                      onGotoLocation={(path, line, column) => {
                        const parts = path.split(/[/\\]/);
                        openFileInTab(path, parts[parts.length - 1] || path, {
                          line,
                          column,
                        });
                      }}
                    />
                    <Show when={splitOpen() && splitTab()}>
                      {(sec) => (
                        <div class="split-pane-col">
                          <div class="split-pane-bar">
                            <select
                              class="imperial-select"
                              value={sec().path}
                              onChange={(e) => setSplitTabPath(e.currentTarget.value)}
                            >
                              <For each={tabs()}>
                                {(t) => <option value={t.path}>{t.name}</option>}
                              </For>
                            </select>
                          </div>
                          <CodeEditor
                            filePath={sec().path}
                            value={sec().content}
                            lspActive={lspStatus().running}
                            wordWrap={wordWrap()}
                            showWhitespace={showWhitespace()}
                            onChange={(next) => updateTabContent(sec().path, next)}
                            onSave={saveActiveTab}
                          />
                        </div>
                      )}
                    </Show>
                  </div>
                  </div>
                )}
              </Show>
            </Show>
          </section>

          <div
            class={`pane-resizer-h ${activeDragAxis() === "forge" ? "dragging" : ""}`}
            onMouseDown={(e) => startPaneDrag("forge", e)}
            title="Resize Forge / Terminal Deck (±30%)"
          />

          {/* The Forge Bottom Deck */}
          <section class="forge-deck">
            <div class="forge-bar">
              <div class="forge-tabs">
                <button
                  class={`forge-tab ${forgeTab() === "diagnostics" ? "active" : ""}`}
                  onClick={() => setForgeTab("diagnostics")}
                  data-tip="Combined Cargo & rust-analyzer diagnostics"
                >
                  <AlertTriangle size={13} />
                  Diagnostics ({combinedDiagnostics().length})
                </button>
                <button
                  class={`forge-tab ${forgeTab() === "output" ? "active" : ""}`}
                  onClick={() => setForgeTab("output")}
                  data-tip="Raw Cargo build & execution stdout/stderr stream"
                >
                  <Hammer size={13} />
                  Forge Output
                </button>
                <button
                  class={`forge-tab ${forgeTab() === "terminal" ? "active" : ""}`}
                  onClick={() => setForgeTab("terminal")}
                  data-tip="Interactive TUI-capable shell bound to your workspace"
                >
                  <TerminalIcon size={13} />
                  Terminal
                </button>
                <button
                  class={`forge-tab ${forgeTab() === "refs" ? "active" : ""}`}
                  onClick={() => setForgeTab("refs")}
                  data-tip="Find All References (Shift+F12) & Bookmarks (Ctrl+Alt+K)"
                >
                  Refs &amp; Marks ({referencesList().length})
                </button>
              </div>

              <Show when={forgeTab() === "diagnostics" || forgeTab() === "output"}>
                <div class="terminal-toolbar">
                  <label style={{ display: "inline-flex", "align-items": "center", gap: "4px", "font-size": "11px" }}>
                    <input
                      type="checkbox"
                      checked={cargoAllFeatures()}
                      onChange={(e) => setCargoAllFeatures(e.currentTarget.checked)}
                    />
                    --all-features
                  </label>
                  <label style={{ display: "inline-flex", "align-items": "center", gap: "4px", "font-size": "11px" }}>
                    <input
                      type="checkbox"
                      checked={cargoNoDefault()}
                      onChange={(e) => setCargoNoDefault(e.currentTarget.checked)}
                    />
                    --no-default
                  </label>
                  <input
                    class="imperial-input"
                    style={{ width: "140px", padding: "3px 7px", "font-size": "11px" }}
                    value={cargoFeaturesText()}
                    onInput={(e) => setCargoFeaturesText(e.currentTarget.value)}
                    placeholder="--features a,b"
                    disabled={cargoAllFeatures()}
                  />
                </div>
              </Show>

              <Show when={forgeTab() === "terminal" && workspaceRoot()}>
                <div class="terminal-toolbar">
                  <For each={terminalTabs()}>
                    {(tt) => (
                      <span
                        class={`term-tab-pill ${activeTermId() === tt.id ? "active" : ""}`}
                        onClick={() => setActiveTermId(tt.id)}
                      >
                        {tt.label}
                        <Show when={terminalTabs().length > 1}>
                          <button
                            type="button"
                            class="icon-btn"
                            onClick={(e) => {
                              e.stopPropagation();
                              closeTerminalTab(tt.id);
                            }}
                          >
                            ✕
                          </button>
                        </Show>
                      </span>
                    )}
                  </For>
                  <button
                    class="imperial-btn"
                    onClick={() => addTerminalTab("default", `Shell ${terminalTabs().length + 1}`)}
                    title="New Default Shell Tab"
                  >
                    + Shell
                  </button>
                  <button
                    class="imperial-btn"
                    onClick={() => addTerminalTab("git-bash", "Bash")}
                    title="New Bash / Git Bash Tab"
                  >
                    + Bash
                  </button>
                  <button
                    class="imperial-btn"
                    onClick={() => addTerminalTab("wsl", "WSL2")}
                    title="New WSL2 Tab"
                  >
                    + WSL2
                  </button>
                  <button
                    class={`imperial-btn ${splitTermId() ? "active-toggle" : ""}`}
                    onClick={() => {
                      if (splitTermId()) {
                        setSplitTermId(null);
                      } else {
                        const other = terminalTabs().find((t) => t.id !== activeTermId());
                        if (other) {
                          setSplitTermId(other.id);
                        } else {
                          const id = `term-${Date.now()}`;
                          setTerminalTabs((p) => [...p, { id, label: "Split", profile: "default", nonce: 0 }]);
                          setSplitTermId(id);
                        }
                      }
                    }}
                  >
                    Split
                  </button>
                  <span class="term-spec-badge">
                    xterm-256color • {ptySize().cols}×{ptySize().rows}
                  </span>
                  <button
                    class={`imperial-btn ${tuiCapture() ? "active-toggle" : ""}`}
                    onClick={() => setTuiCapture((v) => !v)}
                    data-tip="TUI Capture Mode — Forwards Tab, Ctrl+*, Alt+*, and F1-F12 directly to running TUI apps"
                  >
                    TUI Capture: {tuiCapture() ? "ON" : "OFF"}
                  </button>
                  <button
                    class="imperial-btn"
                    onClick={() => setPtyClearNonce((n) => n + 1)}
                    data-tip="Clear terminal scrollback buffer"
                  >
                    Clear
                  </button>
                  <button
                    class="imperial-btn"
                    onClick={() => setPtyNonce((n) => n + 1)}
                    data-tip="Respawn interactive shell in workspace root"
                  >
                    <RotateCw size={12} />
                    Respawn
                  </button>
                  <button
                    class="imperial-btn danger"
                    onClick={closeTerminal}
                    data-tip="Close active terminal shell and clean up child processes"
                  >
                    <X size={12} />
                    Close
                  </button>
                </div>
              </Show>
            </div>

            <div class="forge-body">
              <Show when={forgeTab() === "diagnostics"}>
                <div class="diag-list">
                  <Show
                    when={combinedDiagnostics().length > 0}
                    fallback={
                      <div class="codex-empty">
                        No diagnostics yet. Edit Rust files for live{" "}
                        <code>rust-analyzer</code> checks or run{" "}
                        <strong>Check / Clippy / Build</strong>.
                      </div>
                    }
                  >
                    <For each={combinedDiagnostics()}>
                      {(diag) => (
                        <button
                          type="button"
                          class="diag-item"
                          onClick={() => jumpToDiagnostic(diag)}
                        >
                          <div>
                            <span
                              class={`diag-level ${
                                diag.level === "error" ? "error" : "warning"
                              }`}
                            >
                              {diag.source === "lsp" ? `LSP ${diag.level}` : diag.level}
                            </span>{" "}
                            <span>{diag.message}</span>
                          </div>
                          <Show when={diag.file}>
                            <span class="crest-subtitle">
                              {diag.file!.split(/[/\\]/).pop()}:{diag.line ?? 1}
                            </span>
                          </Show>
                        </button>
                      )}
                    </For>
                  </Show>
                </div>
              </Show>

              <Show when={forgeTab() === "output"}>
                <div class="forge-log">
                  <Show
                    when={logs().length > 0}
                    fallback={
                      <span class="crest-subtitle">
                        Forge output will stream here when you run Cargo.
                      </span>
                    }
                  >
                    <For each={logs()}>
                      {(line) => (
                        <div
                          class={
                            line.kind === "stderr"
                              ? "log-stderr"
                              : line.kind === "cmd"
                                ? "log-cmd"
                                : line.kind === "ok"
                                  ? "log-done-ok"
                                  : line.kind === "err"
                                    ? "log-done-err"
                                    : ""
                          }
                        >
                          {line.text}
                        </div>
                      )}
                    </For>
                  </Show>
                </div>
              </Show>

              <Show when={forgeTab() === "refs"}>
                <div class="diag-list">
                  <Show when={referencesList().length > 0}>
                    <For each={referencesList()}>
                      {(ref) => (
                        <button
                          type="button"
                          class="diag-item"
                          onClick={() => {
                            const name = ref.path.split(/[/\\]/).pop() || ref.path;
                            openFileInTab(ref.path, name, { line: ref.line, column: ref.column });
                          }}
                        >
                          <span>
                            <span class="gold-badge">REF</span> {ref.preview || ref.path}
                          </span>
                          <span class="crest-subtitle">
                            {ref.path.split(/[/\\]/).pop()}:{ref.line}
                          </span>
                        </button>
                      )}
                    </For>
                  </Show>
                  <For each={Object.entries(bookmarks())}>
                    {([bpath, lines]) => (
                      <For each={lines}>
                        {(ln) => (
                          <button
                            type="button"
                            class="diag-item"
                            onClick={() => {
                              const name = bpath.split(/[/\\]/).pop() || bpath;
                              openFileInTab(bpath, name, { line: ln });
                            }}
                          >
                            <span>
                              <span class="gold-badge">BOOKMARK</span> {bpath.split(/[/\\]/).pop() || bpath}
                            </span>
                            <span class="crest-subtitle">L{ln}</span>
                          </button>
                        )}
                      </For>
                    )}
                  </For>
                </div>
              </Show>

              <Show when={forgeTab() === "terminal"}>
                <Show
                  when={workspaceRoot()}
                  fallback={
                    <div class="codex-empty">
                      Open a workspace folder to launch an interactive Forge terminal.
                    </div>
                  }
                >
                  <div class={`terminal-split-grid ${splitTermId() ? "split" : ""}`}>
                    <For each={terminalTabs().filter((t) => t.id === activeTermId() || t.id === splitTermId())}>
                      {(tt) => (
                        <TerminalPanel
                          sessionId={tt.id}
                          profile={tt.profile}
                          cwd={workspaceRoot()}
                          respawnNonce={ptyNonce() + tt.nonce}
                          clearNonce={ptyClearNonce()}
                          tuiCapture={tuiCapture()}
                          onSizeChange={(cols, rows) => setPtySize({ cols, rows })}
                          onRespawnRequest={() => setPtyNonce((n) => n + 1)}
                        />
                      )}
                    </For>
                  </div>
                </Show>
              </Show>
            </div>
          </section>
        </div>

        <div
          class={`pane-resizer-v ${activeDragAxis() === "oracle" ? "dragging" : ""}`}
          onMouseDown={(e) => startPaneDrag("oracle", e)}
          title="Resize Right Pillar (±30%)"
        />

        {/* Right Imperial Context Column */}
        <aside class="oracle-column">
          <div class="panel-heading">
            <span>
              {rightPillar() === "oracle"
                ? "🔮 The Oracle — Live Snippets"
                : rightPillar() === "forum"
                  ? "📦 The Forum — Crates"
                  : rightPillar() === "pantheon"
                    ? "🧩 The Pantheon — Extensions"
                    : rightPillar() === "annals"
                      ? "🌿 The Annals — Git & Actions"
                      : rightPillar() === "search"
                        ? "🔎 Global Search & Replace"
                        : rightPillar() === "tribunal"
                          ? "🐞 The Tribunal — Debugger"
                          : rightPillar() === "rusttools"
                            ? "🔬 Deep Rust & Crucible"
                            : rightPillar() === "studio"
                              ? "🛠️ IDE Studio Extensions"
                              : rightPillar() === "domains"
                                ? "⚙️ Domain Studios"
                                : rightPillar() === "pro"
                                  ? "🚀 Pro Rust Extensions"
                                  : rightPillar() === "clipboard"
                                  ? "📋 The Scribe — Clipboard"
                                  : rightPillar() === "themes"
                                    ? "🎨 Theme & Keymap Studio"
                                    : rightPillar() === "aichat"
                                      ? "🤖 BYOK AI Chat"
                                      : rightPillar() === "antigravity"
                                        ? "🛸 Antigravity (agy acp)"
                                        : "🛡️ Sanctum Logs"}
            </span>
          </div>

          <div class="oracle-scroll">
            <Show
              when={
                isPaid() ||
                rightPillar() === "pantheon" ||
                rightPillar() === "search" ||
                rightPillar() === "logs"
              }
              fallback={
                <div class="ornate-card paid-gate-card">
                  <h3>👑 Paid License Required</h3>
                  <p class="muted">
                    UI extensions &amp; studios require an active{" "}
                    <strong>USER</strong>, <strong>DEV</strong>, or{" "}
                    <strong>ADMIN</strong> license. Language support, syntax
                    highlighting, snippets, terminal, and Cargo Forge remain
                    unlocked in Trial mode.
                  </p>
                  <div class="badge-row" style={{ "margin-top": "10px" }}>
                    <LicenseBadge
                      tier={licenseState().tier}
                      trialDaysLeft={licenseState().trial_days_left}
                      onClick={() => setLicenseModalOpen(true)}
                    />
                    <button
                      type="button"
                      class="imperial-btn primary"
                      onClick={() => setLicenseModalOpen(true)}
                    >
                      Activate Paid License
                    </button>
                  </div>
                </div>
              }
            >
            <Show when={rightPillar() === "oracle"}>
              <OraclePanel
                snippets={oracleSnippets()}
                results={oracleResults()}
                runningId={oracleRunningId()}
                autoRunOnSave={oracleAutoRun()}
                onToggleAutoRun={() => setOracleAutoRun((v) => !v)}
                onRunSnippet={runOracleSnippet}
                onJumpToLine={jumpInActiveFile}
              />
            </Show>

            <Show when={rightPillar() === "forum"}>
              <ForumPanel
                workspaceRoot={workspaceRoot()}
                onManifestChanged={refreshManifestAndTree}
              />
            </Show>

            <Show when={rightPillar() === "pantheon"}>
              <PantheonPanel
                workspaceRoot={workspaceRoot()}
                activeCode={activeTab()?.content}
                isRustFile={Boolean(activeTab()?.path.endsWith(".rs"))}
                onInsertSnippet={insertSnippetIntoActiveTab}
                onJumpToLine={(ln) => jumpInActiveFile(ln)}
                onReportUpdated={(rep: PantheonStateReport) => {
                  setPantheonMissing(
                    rep.requirements.filter((r) => !r.installed).length
                  );
                }}
              />
            </Show>

            <Show when={rightPillar() === "annals"}>
              <GitStudioPanel
                workspaceRoot={workspaceRoot()}
                onOpenSideBySideDiff={(file, original, modified) =>
                  setActiveDiff({ file, original, modified })
                }
              />
            </Show>

            <Show when={rightPillar() === "search"}>
              <SearchPanel
                workspaceRoot={workspaceRoot()}
                onJumpToMatch={(path, name, line, column) =>
                  openFileInTab(path, name, { line, column })
                }
                onWorkspaceModified={refreshManifestAndTree}
              />
            </Show>

            <Show when={rightPillar() === "tribunal"}>
              <DebugPanel
                workspaceRoot={workspaceRoot()}
                activeFilePath={activeTabPath()}
                defaultBinaryName={selectedBin() || cargoInfo()?.binaries[0] || ""}
                breakpoints={breakpoints()}
                onAddBreakpoint={toggleBreakpoint}
                onRemoveBreakpoint={toggleBreakpoint}
                onJumpToLocation={(path, line) => {
                  const parts = path.split(/[/\\]/);
                  openFileInTab(path, parts[parts.length - 1] || path, { line });
                }}
              />
            </Show>

            <Show when={rightPillar() === "rusttools"}>
              <RustToolsPanel
                workspaceRoot={workspaceRoot()}
                activeCode={activeTab()?.content ?? ""}
                isRustFile={Boolean(activeTab()?.path.endsWith(".rs"))}
                onJumpToLine={(ln) => jumpInActiveFile(ln)}
                onCoverageMapChange={(map) => setCoverageMap(map)}
              />
            </Show>

            <Show when={rightPillar() === "studio"}>
              <StudioToolsPanel />
            </Show>

            <Show when={rightPillar() === "domains"}>
              <DomainStudiosPanel
                workspaceRoot={workspaceRoot()}
                activePath={activeTab()?.path ?? ""}
                activeCode={activeTab()?.content ?? ""}
                onJumpToLine={(ln) => jumpInActiveFile(ln)}
              />
            </Show>

            <Show when={rightPillar() === "pro"}>
              <ProExtensionsPanel
                workspaceRoot={workspaceRoot()}
                onInsertIntoEditor={(text) =>
                  setInsertTextSignal((prev) => ({
                    seq: (prev?.seq ?? 0) + 1,
                    text,
                  }))
                }
                onJumpToFile={(path, line) => {
                  const name = path.split(/[/\\]/).pop() || path;
                  openFileInTab(path, name, { line });
                }}
                onOpenWorkspace={(root) => loadWorkspace(root)}
              />
            </Show>

            <Show when={rightPillar() === "clipboard" || rightPillar() === "themes"}>
              <ClipboardAndThemePanel
                mode={rightPillar() === "clipboard" ? "clipboard" : "themes"}
                entries={clipboardEntries()}
                onEntriesChange={(next) => setClipboardEntries(next)}
                onInsertIntoEditor={(text) =>
                  setInsertTextSignal((prev) => ({
                    seq: (prev?.seq ?? 0) + 1,
                    text,
                  }))
                }
                theme={themeSettings()}
                onThemeChange={(next) => setThemeSettings(next)}
                keymap={keymapBindings()}
                onKeymapChange={(next) => setKeymapBindings(next)}
              />
            </Show>

            <Show when={rightPillar() === "aichat"}>
              <ByokChatPanel
                workspaceRoot={workspaceRoot()}
                quickFiles={quickFiles()}
                providers={aiProviders()}
                onOpenApiKeys={() => setApiKeysOpen(true)}
                onOpenDiff={(file, original, modified) =>
                  setActiveDiff({ file, original, modified })
                }
              />
            </Show>

            <Show when={rightPillar() === "antigravity"}>
              <AntigravityPanel
                workspaceRoot={workspaceRoot()}
                quickFiles={quickFiles()}
                onOpenDiff={(file, original, modified) =>
                  setActiveDiff({ file, original, modified })
                }
              />
            </Show>

            <Show when={rightPillar() === "logs"}>
              <LogsPanel
                logs={sanctumLogs()}
                onRefresh={refreshSanctumLogs}
                onClear={async () => {
                  await invoke("clear_sanctum_logs").catch(() => {});
                  await refreshSanctumLogs();
                }}
              />
            </Show>
            </Show>
          </div>

          <div
            class="pane-resizer-h"
            onMouseDown={startVisualStageDrag}
            title="Resize Visual Stage"
          />

          <div class="visual-stage-dock" style={{ height: `${visualStageHeight()}px` }}>
            <Show
              when={isPaid()}
              fallback={
                <div class="codex-empty" style={{ padding: "14px" }}>
                  👁️ <strong>Visual Stage</strong> (AST Outline, Call/Ownership SVG, Memory Map, Module Graph) requires a Paid license.
                </div>
              }
            >
              <VisualStagePanel
                workspaceRoot={workspaceRoot()}
                activePath={activeTab()?.path ?? ""}
                activeCode={activeTab()?.content ?? ""}
                diagCount={combinedDiagnostics().length}
                errorCount={combinedDiagnostics().filter((d) => d.level === "error").length}
                onJumpToLine={(ln) => jumpInActiveFile(ln)}
              />
            </Show>
          </div>
        </aside>
      </main>

      {/* Bottom Status Bar */}
      <footer class="imperial-statusbar">
        <span class="status-pill">
          <ShieldCheck size={13} />
          {workspaceRoot()
            ? `Sanctum: ${workspaceRoot()}`
            : `Tauri v2 Monolith • Edition ${status().rust_edition}`}
        </span>
        <Show when={activeTab()}>
          <div class="status-telemetry-group">
            <button
              class="status-telemetry-btn"
              onClick={() => setOpenGotoLineSeq((n) => n + 1)}
              title="Go to Line / Column (Ctrl+G)"
            >
              Ln {editorTelemetry().line}, Col {editorTelemetry().col}
              <Show when={editorTelemetry().selectedChars > 0}>
                {` (${editorTelemetry().selectedChars} sel)`}
              </Show>
            </button>
            <span class="status-telemetry-chip" title="Line endings">
              {editorTelemetry().eol}
            </span>
            <span class="status-telemetry-chip" title="Encoding">
              UTF-8
            </span>
            <button
              class={`status-telemetry-btn ${wordWrap() ? "active" : ""}`}
              onClick={() => setWordWrap((v) => !v)}
              title="Toggle Word Wrap (Alt+Z)"
            >
              Wrap: {wordWrap() ? "On" : "Off"}
            </button>
            <button
              class={`status-telemetry-btn ${showWhitespace() ? "active" : ""}`}
              onClick={() => setShowWhitespace((v) => !v)}
              title="Toggle Render Whitespace"
            >
              WS
            </button>
          </div>
        </Show>
        <span class="lsp-status-pill" title={lspStatus().message}>
          <LicenseBadge
            tier={licenseState().tier}
            trialDaysLeft={licenseState().trial_days_left}
            compact
            onClick={() => setLicenseModalOpen(true)}
          />
          <Show when={pantheonMissing() > 0}>
            <span class="gold-badge">{pantheonMissing()} toolchain missing</span>
          </Show>
          <Cpu size={12} />
          {lspStatus().running
            ? "rust-analyzer: Active"
            : lspStatus().message}
        </span>
      </footer>
    </div>
  );
}

export default App;
