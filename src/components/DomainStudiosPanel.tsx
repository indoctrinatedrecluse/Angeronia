import { createEffect, createSignal, For, Show } from "solid-js";
import { invoke } from "@tauri-apps/api/core";
import { Binary, BookOpen, Cpu, Database, Terminal } from "lucide-solid";

interface ToolCommandReport {
  available: boolean;
  success: boolean;
  output: string;
}

interface DbQueryReport {
  available: boolean;
  success: boolean;
  rows_json: string;
  output: string;
}

interface RustdocItemPreview {
  signature: string;
  line: number;
  html: string;
}

interface RustdocPreviewReport {
  crate_doc_html: string;
  items: RustdocItemPreview[];
}

interface BitfieldDecodeReport {
  input: string;
  u64_val: number;
  i64_val: number;
  hex: string;
  binary_grouped: string;
  bytes_le: string[];
  bytes_be: string[];
  f32_approx: number;
  f64_approx: number;
}

interface StructFieldLayout {
  name: string;
  ty: string;
  offset: number;
  size: number;
  align: number;
  padding_before: number;
}

interface StructLayoutReport {
  name: string;
  repr: string;
  total_size: number;
  align: number;
  tail_padding: number;
  fields: StructFieldLayout[];
}

interface WslDistrosReport {
  available: boolean;
  distros: string[];
  output: string;
}

interface DockerStatusReport {
  docker_available: boolean;
  has_dockerfile: boolean;
  has_compose: boolean;
  has_devcontainer: boolean;
  containers_output: string;
}

interface DomainStudiosPanelProps {
  workspaceRoot: string;
  activePath: string;
  activeCode: string;
  onJumpToLine: (line: number) => void;
}

type DomainTab = "rustdoc" | "bitfield" | "db" | "embedded" | "remote" | "docker";

export function DomainStudiosPanel(props: DomainStudiosPanelProps) {
  const [tab, setTab] = createSignal<DomainTab>("rustdoc");
  const [busy, setBusy] = createSignal(false);

  // Rustdoc preview
  const [rustdoc, setRustdoc] = createSignal<RustdocPreviewReport | null>(null);
  createEffect(() => {
    if (tab() !== "rustdoc" || !props.activeCode) return;
    const isMd = props.activePath.toLowerCase().endsWith(".md");
    invoke<RustdocPreviewReport>("domain_render_rustdoc", {
      source: props.activeCode,
      isMarkdown: isMd,
    })
      .then(setRustdoc)
      .catch(() => setRustdoc(null));
  });

  // Bitfield & repr(C)
  const [bitInput, setBitInput] = createSignal("0xDEADBEEF");
  const [bits, setBits] = createSignal<BitfieldDecodeReport | null>(null);
  const [bitErr, setBitErr] = createSignal("");
  const [layouts, setLayouts] = createSignal<StructLayoutReport[]>([]);

  const decodeBits = async () => {
    try {
      const res = await invoke<BitfieldDecodeReport>("domain_decode_bits", {
        input: bitInput(),
      });
      setBits(res);
      setBitErr("");
    } catch (e) {
      setBitErr(String(e));
      setBits(null);
    }
  };

  createEffect(() => {
    if (tab() !== "bitfield") return;
    void decodeBits();
    if (props.activePath.endsWith(".rs") && props.activeCode) {
      invoke<StructLayoutReport[]>("domain_repr_c_layout", {
        source: props.activeCode,
      })
        .then(setLayouts)
        .catch(() => setLayouts([]));
    } else {
      setLayouts([]);
    }
  });

  // Database & SQLx
  const [dbPath, setDbPath] = createSignal("");
  const [sqlText, setSqlText] = createSignal(
    "SELECT name, type FROM sqlite_master WHERE type='table';",
  );
  const [dbReport, setDbReport] = createSignal<DbQueryReport | null>(null);
  const [sqlxOut, setSqlxOut] = createSignal<ToolCommandReport | null>(null);

  const runSqlite = async () => {
    if (!dbPath().trim()) return;
    setBusy(true);
    try {
      const res = await invoke<DbQueryReport>("domain_sqlite_query", {
        dbPath: dbPath().trim(),
        sql: sqlText(),
      });
      setDbReport(res);
    } finally {
      setBusy(false);
    }
  };

  const runSqlx = async (action: string) => {
    if (!props.workspaceRoot) return;
    setBusy(true);
    try {
      const res = await invoke<ToolCommandReport>("domain_sqlx_migrate", {
        root: props.workspaceRoot,
        action,
      });
      setSqlxOut(res);
    } finally {
      setBusy(false);
    }
  };

  // Embedded probe-rs
  const [chipName, setChipName] = createSignal("STM32F411CEUx");
  const [probeOut, setProbeOut] = createSignal<ToolCommandReport | null>(null);

  const listProbes = async () => {
    setBusy(true);
    try {
      setProbeOut(await invoke<ToolCommandReport>("domain_probe_list"));
    } finally {
      setBusy(false);
    }
  };

  const flashProbe = async () => {
    if (!props.workspaceRoot) return;
    setBusy(true);
    try {
      setProbeOut(
        await invoke<ToolCommandReport>("domain_probe_flash", {
          root: props.workspaceRoot,
          chip: chipName(),
        }),
      );
    } finally {
      setBusy(false);
    }
  };

  // WSL2 & SSH Remote
  const [wslDistros, setWslDistros] = createSignal<WslDistrosReport | null>(null);
  const [remoteMode, setRemoteMode] = createSignal<"wsl" | "ssh">("wsl");
  const [remoteTarget, setRemoteTarget] = createSignal("Ubuntu");
  const [remotePath, setRemotePath] = createSignal("/mnt/d/Projects/Angeronia");
  const [remoteCargoArgs, setRemoteCargoArgs] = createSignal("check --all-targets");
  const [remoteOut, setRemoteOut] = createSignal<ToolCommandReport | null>(null);

  const detectWsl = async () => {
    setBusy(true);
    try {
      const rep = await invoke<WslDistrosReport>("domain_wsl_distros");
      setWslDistros(rep);
      if (rep.distros.length > 0 && !rep.distros.includes(remoteTarget())) {
        setRemoteTarget(rep.distros[0]);
      }
    } finally {
      setBusy(false);
    }
  };

  const runRemote = async () => {
    setBusy(true);
    try {
      const rep = await invoke<ToolCommandReport>("domain_remote_cargo", {
        mode: remoteMode(),
        target: remoteTarget(),
        remotePath: remotePath(),
        cargoArgs: remoteCargoArgs(),
      });
      setRemoteOut(rep);
    } finally {
      setBusy(false);
    }
  };

  // Docker & DevContainer Studio
  const [dockerStat, setDockerStat] = createSignal<DockerStatusReport | null>(null);
  const [dockerTarget, setDockerTarget] = createSignal("");
  const [dockerOut, setDockerOut] = createSignal<ToolCommandReport | null>(null);

  const refreshDocker = async () => {
    if (!props.workspaceRoot) return;
    setBusy(true);
    try {
      setDockerStat(
        await invoke<DockerStatusReport>("domain_docker_status", {
          root: props.workspaceRoot,
        }),
      );
    } finally {
      setBusy(false);
    }
  };

  const runDocker = async (action: string) => {
    if (!props.workspaceRoot) return;
    setBusy(true);
    try {
      setDockerOut(
        await invoke<ToolCommandReport>("domain_docker_action", {
          root: props.workspaceRoot,
          action,
          target: dockerTarget().trim() || null,
        }),
      );
      await refreshDocker();
    } finally {
      setBusy(false);
    }
  };

  return (
    <div class="side-panel-stack">
      <div class="studio-subtabs">
        <button
          type="button"
          class={tab() === "rustdoc" ? "active" : ""}
          onClick={() => setTab("rustdoc")}
        >
          <BookOpen size={11} /> Docs
        </button>
        <button
          type="button"
          class={tab() === "bitfield" ? "active" : ""}
          onClick={() => setTab("bitfield")}
        >
          <Binary size={11} /> Bits
        </button>
        <button
          type="button"
          class={tab() === "db" ? "active" : ""}
          onClick={() => setTab("db")}
        >
          <Database size={11} /> DB
        </button>
        <button
          type="button"
          class={tab() === "embedded" ? "active" : ""}
          onClick={() => setTab("embedded")}
        >
          <Cpu size={11} /> Probe
        </button>
        <button
          type="button"
          class={tab() === "remote" ? "active" : ""}
          onClick={() => setTab("remote")}
        >
          <Terminal size={11} /> Remote
        </button>
        <button
          type="button"
          class={tab() === "docker" ? "active" : ""}
          onClick={() => {
            setTab("docker");
            void refreshDocker();
          }}
        >
          🐳 Docker
        </button>
      </div>

      <Show when={tab() === "rustdoc"}>
        <div class="ornate-card">
          <h3>📖 Live Rustdoc &amp; Markdown</h3>
          <Show
            when={rustdoc()}
            fallback={<p class="muted">Open a `.rs` or `.md` file to preview docs.</p>}
          >
            {(doc) => (
              <div class="rustdoc-preview">
                <Show when={doc().crate_doc_html}>
                  {/* eslint-disable-next-line solid/no-innerhtml */}
                  <div class="rustdoc-crate" innerHTML={doc().crate_doc_html} />
                </Show>
                <For each={doc().items}>
                  {(item) => (
                    <div class="rustdoc-item">
                      <button
                        type="button"
                        class="diag-item"
                        onClick={() => props.onJumpToLine(item.line)}
                      >
                        <code>{item.signature}</code>
                        <span class="crest-subtitle">L{item.line}</span>
                      </button>
                      {/* eslint-disable-next-line solid/no-innerhtml */}
                      <div class="rustdoc-body" innerHTML={item.html} />
                    </div>
                  )}
                </For>
              </div>
            )}
          </Show>
        </div>
      </Show>

      <Show when={tab() === "bitfield"}>
        <div class="ornate-card">
          <h3>🔢 Bitfield &amp; Endianness Decoder</h3>
          <div style={{ display: "flex", gap: "6px", "margin-bottom": "8px" }}>
            <input
              class="imperial-input"
              value={bitInput()}
              onInput={(e) => setBitInput(e.currentTarget.value)}
              placeholder="0xDEADBEEF, 0b1010, -42, 3.14"
            />
            <button type="button" class="imperial-btn primary" onClick={decodeBits}>
              Decode
            </button>
          </div>
          <Show when={bitErr()}>
            <p class="diag-level error">{bitErr()}</p>
          </Show>
          <Show when={bits()}>
            {(b) => (
              <div class="bit-grid">
                <div><strong>Hex:</strong> <code>{b().hex}</code></div>
                <div><strong>u64:</strong> <code>{b().u64_val}</code> | <strong>i64:</strong> <code>{b().i64_val}</code></div>
                <div><strong>f32:</strong> <code>{b().f32_approx}</code> | <strong>f64:</strong> <code>{b().f64_approx}</code></div>
                <div><strong>LE:</strong> <code>{b().bytes_le.join(" ")}</code></div>
                <div><strong>BE:</strong> <code>{b().bytes_be.join(" ")}</code></div>
                <div style={{ "word-break": "break-all" }}>
                  <strong>Bits:</strong> <code>{b().binary_grouped}</code>
                </div>
              </div>
            )}
          </Show>
        </div>

        <div class="ornate-card">
          <h3>📐 #[repr(C)] Struct Layout ({layouts().length})</h3>
          <Show when={layouts().length === 0}>
            <p class="muted">Open a `.rs` file with structs to inspect byte offsets &amp; padding.</p>
          </Show>
          <For each={layouts()}>
            {(st) => (
              <div class="struct-layout-card">
                <div class="badge-row" style={{ "justify-content": "space-between" }}>
                  <strong>{st.name}</strong>
                  <span class="gold-badge">
                    {st.total_size}B (align {st.align}) · {st.repr}
                  </span>
                </div>
                <div class="installed-list" style={{ "margin-top": "6px" }}>
                  <For each={st.fields}>
                    {(f) => (
                      <div class="diag-item" style={{ "font-size": "11px" }}>
                        <span>
                          <code>+{f.offset}</code> {f.name}: <code>{f.ty}</code>
                        </span>
                        <span class="crest-subtitle">
                          {f.size}B{f.padding_before ? ` (+${f.padding_before}B pad)` : ""}
                        </span>
                      </div>
                    )}
                  </For>
                </div>
              </div>
            )}
          </For>
        </div>
      </Show>

      <Show when={tab() === "db"}>
        <div class="ornate-card">
          <h3>🗄️ SQLite &amp; SQLx Studio</h3>
          <div class="forum-add-source">
            <input
              class="imperial-input"
              value={dbPath()}
              onInput={(e) => setDbPath(e.currentTarget.value)}
              placeholder="Path to .db / .sqlite file..."
            />
            <textarea
              class="imperial-input"
              rows={3}
              value={sqlText()}
              onInput={(e) => setSqlText(e.currentTarget.value)}
            />
            <div class="badge-row">
              <button
                type="button"
                class="imperial-btn primary"
                disabled={busy() || !dbPath().trim()}
                onClick={runSqlite}
              >
                Run SQLite Query
              </button>
              <button
                type="button"
                class="imperial-btn"
                disabled={busy() || !props.workspaceRoot}
                onClick={() => runSqlx("info")}
              >
                sqlx info
              </button>
              <button
                type="button"
                class="imperial-btn"
                disabled={busy() || !props.workspaceRoot}
                onClick={() => runSqlx("run")}
              >
                sqlx run
              </button>
              <button
                type="button"
                class="imperial-btn"
                disabled={busy() || !props.workspaceRoot}
                onClick={() => runSqlx("revert")}
              >
                sqlx revert
              </button>
            </div>
          </div>
          <Show when={dbReport()}>
            {(rep) => (
              <pre class={rep().success ? "oracle-stdout" : "oracle-stderr"}>
                {rep().success ? rep().rows_json : rep().output}
              </pre>
            )}
          </Show>
          <Show when={sqlxOut()}>
            {(out) => (
              <pre class={out().success ? "oracle-stdout" : "oracle-stderr"}>
                {out().output}
              </pre>
            )}
          </Show>
        </div>
      </Show>

      <Show when={tab() === "embedded"}>
        <div class="ornate-card">
          <h3>🔌 Embedded Studio (probe-rs)</h3>
          <div class="forum-add-source">
            <input
              class="imperial-input"
              value={chipName()}
              onInput={(e) => setChipName(e.currentTarget.value)}
              placeholder="Target chip (e.g. STM32F411CEUx)"
            />
            <div class="badge-row">
              <button
                type="button"
                class="imperial-btn"
                disabled={busy()}
                onClick={listProbes}
              >
                List Probes
              </button>
              <button
                type="button"
                class="imperial-btn primary"
                disabled={busy() || !props.workspaceRoot}
                onClick={flashProbe}
              >
                Flash &amp; Run
              </button>
            </div>
          </div>
          <Show when={probeOut()}>
            {(out) => (
              <pre class={out().success ? "oracle-stdout" : "oracle-stderr"}>
                {out().output}
              </pre>
            )}
          </Show>
        </div>
      </Show>

      <Show when={tab() === "remote"}>
        <div class="ornate-card">
          <h3>🌐 WSL2 &amp; Remote SSH Sanctum</h3>
          <div class="badge-row" style={{ "margin-bottom": "8px" }}>
            <button
              type="button"
              class={`imperial-btn ${remoteMode() === "wsl" ? "primary" : ""}`}
              onClick={() => setRemoteMode("wsl")}
            >
              WSL2
            </button>
            <button
              type="button"
              class={`imperial-btn ${remoteMode() === "ssh" ? "primary" : ""}`}
              onClick={() => setRemoteMode("ssh")}
            >
              SSH
            </button>
            <button
              type="button"
              class="imperial-btn"
              disabled={busy()}
              onClick={detectWsl}
            >
              Detect WSL2
            </button>
          </div>
          <Show when={wslDistros()}>
            {(w) => (
              <div class="badge-row" style={{ "margin-bottom": "6px" }}>
                <For each={w().distros}>
                  {(d) => (
                    <button
                      type="button"
                      class="gold-badge"
                      onClick={() => {
                        setRemoteMode("wsl");
                        setRemoteTarget(d);
                      }}
                    >
                      {d}
                    </button>
                  )}
                </For>
              </div>
            )}
          </Show>
          <div class="forum-add-source">
            <input
              class="imperial-input"
              value={remoteTarget()}
              onInput={(e) => setRemoteTarget(e.currentTarget.value)}
              placeholder={remoteMode() === "wsl" ? "WSL Distro (e.g. Ubuntu)" : "user@host"}
            />
            <input
              class="imperial-input"
              value={remotePath()}
              onInput={(e) => setRemotePath(e.currentTarget.value)}
              placeholder="Remote / WSL workspace path"
            />
            <input
              class="imperial-input"
              value={remoteCargoArgs()}
              onInput={(e) => setRemoteCargoArgs(e.currentTarget.value)}
              placeholder="Cargo subcommand (e.g. test)"
            />
            <button
              type="button"
              class="imperial-btn primary"
              disabled={busy()}
              onClick={runRemote}
            >
              Run Remote Cargo
            </button>
          </div>
          <Show when={remoteOut()}>
            {(out) => (
              <pre class={out().success ? "oracle-stdout" : "oracle-stderr"}>
                {out().output}
              </pre>
            )}
          </Show>
        </div>
      </Show>

      <Show when={tab() === "docker"}>
        <div class="ornate-card">
          <h3>🐳 Docker &amp; DevContainer Studio</h3>
          <div class="badge-row" style={{ "margin-bottom": "8px" }}>
            <button
              type="button"
              class="imperial-btn"
              disabled={busy() || !props.workspaceRoot}
              onClick={refreshDocker}
            >
              Refresh Containers
            </button>
            <Show when={dockerStat()}>
              {(ds) => (
                <>
                  {ds().has_dockerfile && <span class="gold-badge">Dockerfile</span>}
                  {ds().has_compose && <span class="gold-badge">Compose</span>}
                  {ds().has_devcontainer && <span class="gold-badge">DevContainer</span>}
                </>
              )}
            </Show>
          </div>
          <div class="forum-add-source" style={{ "margin-bottom": "8px" }}>
            <input
              class="imperial-input"
              value={dockerTarget()}
              onInput={(e) => setDockerTarget(e.currentTarget.value)}
              placeholder="Image tag or Container ID/Name..."
            />
            <div class="badge-row">
              <button type="button" class="imperial-btn primary" disabled={busy() || !props.workspaceRoot} onClick={() => runDocker("build")}>
                Build
              </button>
              <button type="button" class="imperial-btn" disabled={busy() || !props.workspaceRoot} onClick={() => runDocker("compose-up")}>
                Compose Up
              </button>
              <button type="button" class="imperial-btn" disabled={busy() || !props.workspaceRoot} onClick={() => runDocker("compose-down")}>
                Compose Down
              </button>
              <button type="button" class="imperial-btn" disabled={busy() || !dockerTarget().trim()} onClick={() => runDocker("logs")}>
                Logs
              </button>
              <button type="button" class="imperial-btn" disabled={busy() || !dockerTarget().trim()} onClick={() => runDocker("stop")}>
                Stop
              </button>
            </div>
          </div>
          <Show when={dockerStat()}>
            {(ds) => (
              <pre class={ds().docker_available ? "oracle-stdout" : "oracle-stderr"}>
                {ds().containers_output || "No running containers."}
              </pre>
            )}
          </Show>
          <Show when={dockerOut()}>
            {(out) => (
              <pre class={out().success ? "oracle-stdout" : "oracle-stderr"} style={{ "margin-top": "8px" }}>
                {out().output}
              </pre>
            )}
          </Show>
        </div>
      </Show>
    </div>
  );
}
