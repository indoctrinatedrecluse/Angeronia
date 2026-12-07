import { createSignal, Show } from "solid-js";
import { invoke } from "@tauri-apps/api/core";
import { Eye, EyeOff, KeyRound, RefreshCw, ShieldAlert, Trash2, X } from "lucide-solid";
import { LicenseBadge, LicenseView } from "./LicenseBadge";

interface LicenseModalProps {
  open: boolean;
  license: LicenseView;
  onClose: () => void;
  onLicenseUpdated: (next: LicenseView) => void;
}

export function LicenseModal(props: LicenseModalProps) {
  const [keyInput, setKeyInput] = createSignal("");
  const [usernameInput, setUsernameInput] = createSignal("");
  const [passwordInput, setPasswordInput] = createSignal("");
  const [revealedKey, setRevealedKey] = createSignal<string | null>(null);
  const [busy, setBusy] = createSignal(false);
  const [feedback, setFeedback] = createSignal("");
  const [errMsg, setErrMsg] = createSignal("");

  const isAdmPrefix = () => keyInput().trim().toUpperCase().startsWith("ADM-");

  const handleToggleReveal = async () => {
    if (revealedKey() !== null) {
      setRevealedKey(null);
      return;
    }
    try {
      const plain = await invoke<string>("license_reveal_key");
      setRevealedKey(plain);
    } catch (e) {
      setErrMsg(String(e));
    }
  };

  const handleActivate = async (e: Event) => {
    e.preventDefault();
    setErrMsg("");
    setFeedback("");
    setBusy(true);
    try {
      const updated = await invoke<LicenseView>("license_activate", {
        licenseKey: keyInput(),
        username: usernameInput(),
        password: passwordInput(),
      });
      setRevealedKey(null);
      setPasswordInput("");
      setKeyInput("");
      setFeedback(updated.message || "License activated successfully.");
      props.onLicenseUpdated(updated);
    } catch (err) {
      setErrMsg(String(err));
    } finally {
      setBusy(false);
    }
  };

  const handleValidate = async () => {
    setErrMsg("");
    setFeedback("");
    setBusy(true);
    try {
      const updated = await invoke<LicenseView>("license_validate_heartbeat");
      setFeedback(updated.message);
      props.onLicenseUpdated(updated);
    } catch (err) {
      setErrMsg(String(err));
    } finally {
      setBusy(false);
    }
  };

  const handleRemove = async () => {
    setErrMsg("");
    setFeedback("");
    setBusy(true);
    try {
      const updated = await invoke<LicenseView>("license_remove", {
        password: passwordInput().trim() || null,
      });
      setRevealedKey(null);
      setFeedback(updated.message);
      props.onLicenseUpdated(updated);
    } catch (err) {
      setErrMsg(String(err));
    } finally {
      setBusy(false);
    }
  };

  return (
    <Show when={props.open || props.license.locked}>
      <div
        class="palette-backdrop"
        onClick={(e) => {
          if (!props.license.locked && e.target === e.currentTarget) {
            props.onClose();
          }
        }}
      >
        <div class="help-modal license-modal" role="dialog" aria-label="Angeronia License">
          <div class="help-modal-head">
            <div style={{ display: "flex", "align-items": "center", gap: "10px" }}>
              <KeyRound size={16} />
              <span>
                {props.license.locked
                  ? "🔒 License Required — Angeronia Locked"
                  : "👑 Sanctum License & Agreement"}
              </span>
              <LicenseBadge
                tier={props.license.tier}
                trialDaysLeft={props.license.trial_days_left}
              />
            </div>
            <Show when={!props.license.locked}>
              <button class="icon-btn" onClick={props.onClose} title="Close">
                <X size={16} />
              </button>
            </Show>
          </div>

          <div class="help-modal-body">
            <Show when={props.license.locked && props.license.lock_reason}>
              <div class="license-lock-banner">
                <ShieldAlert size={16} />
                <span>{props.license.lock_reason}</span>
              </div>
            </Show>

            <div class="ornate-card" style={{ "margin-bottom": "12px" }}>
              <div class="license-details-grid">
                <div>
                  <strong>License ID:</strong>{" "}
                  <code>
                    {revealedKey() !== null ? revealedKey() : props.license.masked_key}
                  </code>
                  <Show when={props.license.has_stored_key}>
                    <button
                      type="button"
                      class="icon-btn"
                      style={{ "margin-left": "6px" }}
                      onClick={handleToggleReveal}
                      title={revealedKey() !== null ? "Hide License Key" : "Reveal License Key"}
                    >
                      {revealedKey() !== null ? <EyeOff size={13} /> : <Eye size={13} />}
                    </button>
                  </Show>
                </div>
                <div>
                  <strong>User:</strong> {props.license.username || "—"}
                </div>
                <div>
                  <strong>Status:</strong>{" "}
                  <span class="gold-badge">{props.license.status}</span>
                </div>
                <div>
                  <strong>HWID:</strong> <code>{props.license.hwid}</code>
                </div>
                <Show when={props.license.expires_at}>
                  <div>
                    <strong>Expires:</strong> {props.license.expires_at}
                  </div>
                </Show>
                <Show when={!props.license.is_paid}>
                  <div>
                    <strong>Trial Remaining:</strong> {props.license.trial_days_left} days
                  </div>
                </Show>
              </div>

              <Show when={props.license.has_stored_key}>
                <div class="badge-row" style={{ "margin-top": "10px" }}>
                  <button
                    type="button"
                    class="imperial-btn"
                    disabled={busy()}
                    onClick={handleValidate}
                  >
                    <RefreshCw size={12} /> Verify Heartbeat
                  </button>
                  <button
                    type="button"
                    class="imperial-btn"
                    disabled={busy()}
                    onClick={handleRemove}
                  >
                    <Trash2 size={12} /> Remove License (Revert to Trial)
                  </button>
                </div>
              </Show>
            </div>

            <form class="ornate-card" onSubmit={handleActivate} style={{ "margin-bottom": "12px" }}>
              <h3>Activate Paid License (USER / DEV / ADM)</h3>
              <div class="forum-add-source">
                <input
                  class="imperial-input"
                  value={keyInput()}
                  onInput={(e) => setKeyInput(e.currentTarget.value)}
                  placeholder="License Key (ADM-xxxx-xxxx-xxxx, DEV-..., USER-...)"
                  required
                />
                <input
                  class="imperial-input"
                  value={usernameInput()}
                  onInput={(e) => setUsernameInput(e.currentTarget.value)}
                  placeholder="Assigned Username"
                  required
                />
                <input
                  type="password"
                  class="imperial-input"
                  value={passwordInput()}
                  onInput={(e) => setPasswordInput(e.currentTarget.value)}
                  placeholder={
                    isAdmPrefix()
                      ? "Password (Not required for ADM- licenses)"
                      : "Password (Required for USER- and DEV- licenses)"
                  }
                  required={!isAdmPrefix()}
                />
                <button type="submit" class="imperial-btn primary" disabled={busy()}>
                  {busy() ? "Verifying with Licensor..." : "Activate & Bind HWID"}
                </button>
              </div>
              <Show when={feedback()}>
                <p style={{ color: "#86efac", "font-size": "12px", "margin-top": "6px" }}>
                  {feedback()}
                </p>
              </Show>
              <Show when={errMsg()}>
                <p style={{ color: "#fca5a5", "font-size": "12px", "margin-top": "6px" }}>
                  {errMsg()}
                </p>
              </Show>
            </form>

            <div class="ornate-card">
              <h3>📜 End-User Proprietary License Agreement</h3>
              <pre class="license-agreement-pre">{props.license.license_text}</pre>
            </div>
          </div>
        </div>
      </div>
    </Show>
  );
}
