import { createEffect, createSignal, Show } from "solid-js";
import { Channel, invoke } from "@tauri-apps/api/core";
import { Download, RefreshCw, Sparkles, X } from "lucide-solid";

export interface UpdateCheckResult {
  current_version: string;
  latest_version: string;
  update_available: boolean;
  release_notes_markdown: string;
  download_url?: string | null;
  asset_name?: string | null;
  asset_size: number;
  html_url?: string | null;
}

export interface UpdateProgress {
  stage: string;
  downloaded_bytes: number;
  total_bytes: number;
  percent: number;
  message: string;
}

interface RustdocPreviewReport {
  crate_doc_html: string;
}

interface UpdaterModalProps {
  open: boolean;
  initialCheck: UpdateCheckResult | null;
  onClose: () => void;
  onChecked: (res: UpdateCheckResult) => void;
}

export function UpdaterModal(props: UpdaterModalProps) {
  const [checkRes, setCheckRes] = createSignal<UpdateCheckResult | null>(
    props.initialCheck,
  );
  const [notesHtml, setNotesHtml] = createSignal("");
  const [checking, setChecking] = createSignal(false);
  const [downloading, setDownloading] = createSignal(false);
  const [progress, setProgress] = createSignal<UpdateProgress | null>(null);
  const [errMsg, setErrMsg] = createSignal("");

  createEffect(() => {
    if (props.initialCheck) {
      setCheckRes(props.initialCheck);
    }
  });

  createEffect(() => {
    const md = checkRes()?.release_notes_markdown;
    if (!md) {
      setNotesHtml("");
      return;
    }
    invoke<RustdocPreviewReport>("domain_render_rustdoc", {
      source: md,
      isMarkdown: true,
    })
      .then((rep) => setNotesHtml(rep.crate_doc_html))
      .catch(() => setNotesHtml(""));
  });

  const runCheck = async () => {
    setChecking(true);
    setErrMsg("");
    try {
      const res = await invoke<UpdateCheckResult>("updater_check");
      setCheckRes(res);
      props.onChecked(res);
    } catch (e) {
      setErrMsg(String(e));
    } finally {
      setChecking(false);
    }
  };

  const startDownload = async () => {
    const res = checkRes();
    if (!res?.download_url || !res.asset_name) {
      setErrMsg("No installer asset found on this release.");
      return;
    }
    setDownloading(true);
    setErrMsg("");
    const ch = new Channel<UpdateProgress>();
    ch.onmessage = (p) => setProgress(p);
    try {
      await invoke("updater_download_and_install", {
        downloadUrl: res.download_url,
        assetName: res.asset_name,
        onProgress: ch,
      });
    } catch (e) {
      setErrMsg(String(e));
      setDownloading(false);
    }
  };

  return (
    <Show when={props.open}>
      <div
        class="palette-backdrop"
        onClick={(e) => {
          if (e.target === e.currentTarget && !downloading()) props.onClose();
        }}
      >
        <div class="help-modal" role="dialog" aria-label="Check for Updates">
          <div class="help-modal-head">
            <div style={{ display: "flex", "align-items": "center", gap: "8px" }}>
              <Sparkles size={16} />
              <span>⚡ Sanctum Auto-Updater</span>
            </div>
            <button
              class="icon-btn"
              disabled={downloading()}
              onClick={props.onClose}
              title="Close"
            >
              <X size={16} />
            </button>
          </div>

          <div class="help-modal-body">
            <div class="badge-row" style={{ "justify-content": "space-between", "margin-bottom": "12px" }}>
              <div>
                <Show
                  when={checkRes()}
                  fallback={<span>Click Check Now to query GitHub Releases.</span>}
                >
                  {(res) => (
                    <span>
                      <strong>v{res().current_version}</strong> →{" "}
                      <strong class="gold-badge">v{res().latest_version}</strong>{" "}
                      {res().update_available ? "(Update Available)" : "(Up to Date)"}
                    </span>
                  )}
                </Show>
              </div>
              <button
                type="button"
                class="imperial-btn"
                disabled={checking() || downloading()}
                onClick={runCheck}
              >
                <RefreshCw size={12} /> {checking() ? "Checking..." : "Check Now"}
              </button>
            </div>

            <Show when={errMsg()}>
              <p style={{ color: "#fca5a5", "font-size": "12px", "margin-bottom": "8px" }}>
                {errMsg()}
              </p>
            </Show>

            <Show when={checkRes()}>
              {(res) => (
                <>
                  <div class="ornate-card" style={{ "margin-bottom": "12px" }}>
                    <h3>📜 Release Notes (v{res().latest_version})</h3>
                    <Show
                      when={notesHtml()}
                      fallback={<pre class="oracle-stdout">{res().release_notes_markdown}</pre>}
                    >
                      {/* eslint-disable-next-line solid/no-innerhtml */}
                      <div class="rustdoc-preview" innerHTML={notesHtml()} />
                    </Show>
                  </div>

                  <Show when={res().update_available && res().download_url}>
                    <div class="ornate-card">
                      <button
                        type="button"
                        class="imperial-btn primary"
                        disabled={downloading()}
                        onClick={startDownload}
                      >
                        <Download size={13} />{" "}
                        {downloading()
                          ? "Downloading & Installing..."
                          : `Download & Install (${res().asset_name})`}
                      </button>
                      <Show when={progress()}>
                        {(p) => (
                          <div style={{ "margin-top": "10px" }}>
                            <div class="updater-progress-track">
                              <div
                                class="updater-progress-fill"
                                style={{ width: `${Math.min(100, Math.max(0, p().percent))}%` }}
                              />
                            </div>
                            <p class="muted" style={{ "font-size": "11.5px", "margin-top": "4px" }}>
                              {p().message}
                            </p>
                          </div>
                        )}
                      </Show>
                    </div>
                  </Show>
                </>
              )}
            </Show>
          </div>
        </div>
      </div>
    </Show>
  );
}
