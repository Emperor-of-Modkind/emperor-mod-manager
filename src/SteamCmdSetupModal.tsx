import { useEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";

import { Modal } from "./Modal";
import type { SteamCmdLoginResult, SteamCmdStatus } from "./types";

export type SteamCmdSetupModalProps = {
  status: SteamCmdStatus | null;
  busy?: boolean;
  onClose: () => void;
  onInstall: () => Promise<SteamCmdStatus | void>;
  onSavePath: (path: string | null) => Promise<SteamCmdStatus | void>;
  onLogin: (args: {
    username: string;
    password: string;
    guardCode?: string | null;
  }) => Promise<SteamCmdLoginResult>;
  onCancelLogin: () => Promise<void>;
  onTestSession: () => Promise<SteamCmdLoginResult>;
  onLogout: () => Promise<SteamCmdStatus | void>;
};

export function SteamCmdSetupModal({
  status,
  busy = false,
  onClose,
  onInstall,
  onSavePath,
  onLogin,
  onCancelLogin,
  onTestSession,
  onLogout,
}: SteamCmdSetupModalProps) {
  const [installing, setInstalling] = useState(false);
  const [savingPath, setSavingPath] = useState(false);
  const [customPath, setCustomPath] = useState(
    status?.source === "custom" ? (status.path ?? "") : "",
  );
  const [username, setUsername] = useState(status?.username ?? "");
  const [password, setPassword] = useState("");
  const [guardCode, setGuardCode] = useState("");
  const [needsGuard, setNeedsGuard] = useState(false);
  const [showSignInForm, setShowSignInForm] = useState(!status?.username);
  const [authBusy, setAuthBusy] = useState(false);
  const [liveStatus, setLiveStatus] = useState<string | null>(null);
  const [feedback, setFeedback] = useState<{
    kind: "ok" | "warn" | "error";
    text: string;
  } | null>(null);

  const guardInputRef = useRef<HTMLInputElement>(null);

  useEffect(() => {
    if (status?.username && !username) {
      setUsername(status.username);
    }
  }, [status?.username, username]);

  useEffect(() => {
    let unlisten: (() => void) | null = null;
    let active = true;
    try {
      void listen<string>("steamcmd-login-status", (event) => {
        if (active && typeof event.payload === "string") {
          setLiveStatus(event.payload);
        }
      })
        .then((fn) => {
          if (active) {
            unlisten = fn;
          } else {
            fn();
          }
        })
        .catch(() => {});
    } catch {
      // Non-Tauri environment (e.g. unit tests)
    }
    return () => {
      active = false;
      unlisten?.();
    };
  }, []);

  useEffect(() => {
    if (needsGuard) {
      guardInputRef.current?.focus();
    }
  }, [needsGuard]);

  const anyBusy = busy || installing || savingPath || authBusy;
  const isInstalled = Boolean(status?.installed);
  const signedInUser = status?.username ?? null;

  function handleClose() {
    if (authBusy) {
      void onCancelLogin().catch(() => {});
    }
    setPassword("");
    setGuardCode("");
    onClose();
  }

  async function handleInstall() {
    setInstalling(true);
    setFeedback(null);
    try {
      await onInstall();
      setFeedback({
        kind: "ok",
        text: "SteamCMD installed. You can now sign in below or use anonymous mode.",
      });
    } catch (e) {
      setFeedback({ kind: "error", text: String(e) });
    } finally {
      setInstalling(false);
    }
  }

  async function handleSaveCustomPath() {
    setSavingPath(true);
    setFeedback(null);
    try {
      await onSavePath(customPath.trim() || null);
      setFeedback({ kind: "ok", text: "SteamCMD path updated." });
    } catch (e) {
      setFeedback({ kind: "error", text: String(e) });
    } finally {
      setSavingPath(false);
    }
  }

  async function handleLoginSubmit(e: React.FormEvent) {
    e.preventDefault();
    if (!username.trim() || !password) return;
    setAuthBusy(true);
    setLiveStatus("Starting SteamCMD…");
    setFeedback(null);
    try {
      const res = await onLogin({
        username: username.trim(),
        password,
        guardCode: guardCode.trim() || null,
      });
      if (res.kind === "success") {
        setPassword("");
        setGuardCode("");
        setNeedsGuard(false);
        setShowSignInForm(false);
        setFeedback({
          kind: "ok",
          text: `Connected SteamCMD as ${res.status.username ?? username.trim()}.`,
        });
      } else if (res.kind === "needs_guard_code") {
        setNeedsGuard(true);
        setGuardCode("");
        setFeedback({ kind: "warn", text: res.message });
      } else if (res.kind === "invalid_credentials") {
        setNeedsGuard(false);
        setFeedback({ kind: "error", text: res.message });
      } else {
        setFeedback({ kind: "error", text: res.message });
      }
    } catch (err) {
      setFeedback({ kind: "error", text: String(err) });
    } finally {
      setAuthBusy(false);
      setLiveStatus(null);
    }
  }

  async function handleTestSession() {
    setAuthBusy(true);
    setLiveStatus("Verifying cached SteamCMD session…");
    setFeedback(null);
    try {
      const res = await onTestSession();
      if (res.kind === "success") {
        setFeedback({
          kind: "ok",
          text: `Cached SteamCMD session for ${res.status.username ?? signedInUser} is active.`,
        });
      } else {
        setShowSignInForm(true);
        setFeedback({
          kind: "warn",
          text: `${res.message} Sign in again below to refresh your cached session.`,
        });
      }
    } catch (err) {
      setFeedback({ kind: "error", text: String(err) });
    } finally {
      setAuthBusy(false);
      setLiveStatus(null);
    }
  }

  async function handleLogout() {
    setAuthBusy(true);
    setFeedback(null);
    try {
      await onLogout();
      setPassword("");
      setGuardCode("");
      setNeedsGuard(false);
      setShowSignInForm(true);
      setFeedback({
        kind: "ok",
        text: "Signed out of SteamCMD. Downloads will use anonymous mode.",
      });
    } catch (err) {
      setFeedback({ kind: "error", text: String(err) });
    } finally {
      setAuthBusy(false);
    }
  }

  return (
    <Modal
      title="SteamCMD Setup"
      subtitle="Install SteamCMD and optionally connect your Steam account for Workshop downloads."
      onClose={handleClose}
      footer={
        <>
          <span className="note">
            Isolated from your desktop Steam client and libraries.
          </span>
          <div className="modal-foot-actions">
            <button type="button" onClick={handleClose}>
              Done
            </button>
          </div>
        </>
      }
    >
      <div style={{ display: "flex", flexDirection: "column", gap: "1rem" }}>
        {feedback && (
          <div
            className="status-card"
            data-testid="steamcmd-setup-feedback"
            role={feedback.kind === "error" ? "alert" : "status"}
          >
            <span
              className={
                feedback.kind === "ok"
                  ? "pill ok"
                  : feedback.kind === "warn"
                    ? "pill warn"
                    : "pill err"
              }
            >
              {feedback.kind === "ok"
                ? "Ready"
                : feedback.kind === "warn"
                  ? "Action needed"
                  : "Error"}
            </span>
            <span>{feedback.text}</span>
          </div>
        )}

        <section>
          <h3 style={{ margin: "0 0 0.5rem" }}>1. SteamCMD Runtime</h3>
          <div className="status-card" data-testid="steamcmd-modal-runtime">
            <span className={isInstalled ? "pill ok" : "pill warn"}>
              {isInstalled
                ? `Installed (${status?.source ?? "detected"})`
                : "Not installed"}
            </span>
            {status?.path && (
              <span className="pill muted" title={status.path}>
                {status.path}
              </span>
            )}
          </div>
          <div className="actions" style={{ marginTop: "0.5rem" }}>
            <button
              type="button"
              disabled={anyBusy}
              onClick={() => void handleInstall()}
            >
              {installing
                ? "Installing SteamCMD…"
                : isInstalled
                  ? "Reinstall managed SteamCMD"
                  : "Install SteamCMD"}
            </button>
          </div>
          <details style={{ marginTop: "0.75rem" }}>
            <summary style={{ cursor: "pointer" }}>
              Use a custom SteamCMD executable path
            </summary>
            <div className="row" style={{ marginTop: "0.5rem" }}>
              <input
                type="text"
                placeholder="/path/to/steamcmd (leave empty for auto)"
                value={customPath}
                onChange={(e) => setCustomPath(e.target.value)}
                disabled={anyBusy}
              />
              <button
                type="button"
                disabled={anyBusy}
                onClick={() => void handleSaveCustomPath()}
              >
                {savingPath ? "Saving…" : "Save path"}
              </button>
            </div>
          </details>
        </section>

        <section>
          <h3 style={{ margin: "0 0 0.5rem" }}>2. Steam Account (Optional)</h3>
          <p className="note" style={{ margin: "0 0 0.75rem" }}>
            Public Workshop games work in anonymous mode. Sign in once if you
            mod games that require Steam ownership to download via SteamCMD.
            Your password is never saved — SteamCMD stores a one-time session
            token inside Emperor&apos;s isolated folder.
          </p>

          {!isInstalled ? (
            <p className="note">Install SteamCMD in Step 1 to connect an account.</p>
          ) : signedInUser && !showSignInForm ? (
            <div style={{ display: "flex", flexDirection: "column", gap: "0.5rem" }}>
              <div className="status-card" data-testid="steamcmd-modal-account">
                <span className="pill ok">Signed in as {signedInUser}</span>
                {liveStatus && <span className="pill muted">{liveStatus}</span>}
              </div>
              <div className="actions">
                <button
                  type="button"
                  disabled={anyBusy}
                  onClick={() => void handleTestSession()}
                >
                  {authBusy ? "Checking…" : "Test connection"}
                </button>
                <button
                  type="button"
                  className="secondary"
                  disabled={anyBusy}
                  onClick={() => {
                    setShowSignInForm(true);
                    setFeedback(null);
                  }}
                >
                  Switch account / Re-authenticate
                </button>
                <button
                  type="button"
                  className="danger"
                  disabled={anyBusy}
                  onClick={() => void handleLogout()}
                >
                  Sign out
                </button>
              </div>
            </div>
          ) : (
            <form
              onSubmit={(e) => void handleLoginSubmit(e)}
              style={{ display: "flex", flexDirection: "column", gap: "0.6rem" }}
            >
              <label style={{ display: "flex", flexDirection: "column", gap: "0.25rem" }}>
                <span>Steam username (account name)</span>
                <input
                  type="text"
                  autoComplete="username"
                  placeholder="Steam account name"
                  value={username}
                  onChange={(e) => setUsername(e.target.value)}
                  disabled={anyBusy}
                  required
                />
              </label>
              <label style={{ display: "flex", flexDirection: "column", gap: "0.25rem" }}>
                <span>Steam password</span>
                <input
                  type="password"
                  autoComplete="current-password"
                  placeholder="Password (used once, never stored)"
                  value={password}
                  onChange={(e) => setPassword(e.target.value)}
                  disabled={anyBusy}
                  required
                />
              </label>
              <label style={{ display: "flex", flexDirection: "column", gap: "0.25rem" }}>
                <span>
                  Steam Guard code{" "}
                  {needsGuard ? "(required)" : "(optional — leave blank for Mobile App approval)"}
                </span>
                <input
                  ref={guardInputRef}
                  type="text"
                  inputMode="text"
                  autoComplete="one-time-code"
                  placeholder="5-character code (e.g. AB12C)"
                  value={guardCode}
                  onChange={(e) => setGuardCode(e.target.value.toUpperCase())}
                  disabled={anyBusy}
                  required={needsGuard}
                />
              </label>

              {liveStatus && (
                <p className="note" data-testid="steamcmd-live-status">
                  {liveStatus}
                </p>
              )}

              <div className="actions">
                <button
                  type="submit"
                  disabled={
                    anyBusy ||
                    !username.trim() ||
                    !password ||
                    (needsGuard && !guardCode.trim())
                  }
                >
                  {authBusy
                    ? "Signing in…"
                    : needsGuard
                      ? "Verify & Sign in"
                      : "Sign in to SteamCMD"}
                </button>
                {authBusy && (
                  <button
                    type="button"
                    className="danger"
                    onClick={() => void onCancelLogin()}
                  >
                    Cancel
                  </button>
                )}
                {signedInUser && !authBusy && (
                  <button
                    type="button"
                    className="secondary"
                    onClick={() => {
                      setShowSignInForm(false);
                      setPassword("");
                      setGuardCode("");
                      setNeedsGuard(false);
                    }}
                  >
                    Back
                  </button>
                )}
              </div>
            </form>
          )}
        </section>
      </div>
    </Modal>
  );
}
