import { useEffect, useState } from "react";
import { FontAwesomeIcon } from "@fortawesome/react-fontawesome";
import {
  faArrowUpRightFromSquare,
  faEye,
  faEyeSlash,
  faLayerGroup,
  faStar,
} from "@fortawesome/free-solid-svg-icons";
import { api } from "./api";
import {
  FEATURE_LABELS,
  formatBytesCompact,
  formatLastPlayed,
  formatPlaytime,
} from "./launcherLibraryFilters";
import { Modal } from "./Modal";
import type {
  InstallMethod,
  LauncherInstallOptions,
  LauncherInstallProgress,
  LauncherInstallResult,
  LibraryGame,
} from "./types";

const formatBytes = formatBytesCompact;

export type LauncherInstallModalProps = {
  game: LibraryGame;
  coverSrc: string | null;
  progress: LauncherInstallProgress | null;
  savedCollectionCount?: number;
  onClose: () => void;
  onRescan: () => void;
  onInstallStarted: (result: LauncherInstallResult) => void;
  onCancelInstall: (jobId: string) => void;
  onToggleFavorite?: (game: LibraryGame, next: boolean) => void;
  onToggleHidden?: (game: LibraryGame, next: boolean) => void;
  onOpenExternalUrl?: (url: string) => void;
  onOpenCollections?: () => void;
};

export function LauncherInstallModal({
  game,
  coverSrc,
  progress,
  savedCollectionCount = 0,
  onClose,
  onRescan,
  onInstallStarted,
  onCancelInstall,
  onToggleFavorite,
  onToggleHidden,
  onOpenExternalUrl,
  onOpenCollections,
}: LauncherInstallModalProps) {
  const [options, setOptions] = useState<LauncherInstallOptions | null>(null);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [submitting, setSubmitting] = useState(false);
  const [handoffSent, setHandoffSent] = useState<LauncherInstallResult | null>(null);

  // Form state for Heroic CLI options
  const [method, setMethod] = useState<InstallMethod>("handoff");
  const [installDir, setInstallDir] = useState("");
  const [platform, setPlatform] = useState("windows");
  const [language, setLanguage] = useState("");
  const [selectedDlcs, setSelectedDlcs] = useState<string[]>([]);

  useEffect(() => {
    let cancelled = false;
    setLoading(true);
    setError(null);
    setHandoffSent(null);

    api
      .getLauncherInstallOptions(game.source, game.external_id)
      .then((opts) => {
        if (cancelled) return;
        setOptions(opts);
        setMethod(opts.cli_available ? "heroic_cli" : "handoff");
        setInstallDir(opts.default_install_dir ?? "");
        setPlatform(opts.platforms[0] ?? "windows");
        setLanguage(opts.languages[0] ?? "");
        setSelectedDlcs([]);
      })
      .catch((err) => {
        if (cancelled) return;
        setError(String(err));
      })
      .finally(() => {
        if (!cancelled) setLoading(false);
      });

    return () => {
      cancelled = true;
    };
  }, [game.source, game.external_id]);

  const isHeroic =
    game.source === "heroic_epic" ||
    game.source === "heroic_gog" ||
    game.source === "heroic_amazon";

  const isInstalling =
    progress != null &&
    (progress.phase === "starting" ||
      progress.phase === "downloading" ||
      progress.phase === "verifying");

  async function pickInstallFolder() {
    try {
      const { open } = await import("@tauri-apps/plugin-dialog");
      const selected = await open({
        directory: true,
        multiple: false,
        defaultPath: installDir || undefined,
        title: `Choose install folder for ${game.title}`,
      });
      if (typeof selected === "string" && selected.trim()) {
        setInstallDir(selected);
      }
    } catch (err) {
      setError(`Could not open folder picker: ${String(err)}`);
    }
  }

  function toggleDlc(appName: string) {
    setSelectedDlcs((prev) =>
      prev.includes(appName) ? prev.filter((id) => id !== appName) : [...prev, appName],
    );
  }

  async function handleStartInstall() {
    setSubmitting(true);
    setError(null);
    try {
      const res = await api.requestLauncherInstall({
        game_id: game.id,
        source: game.source,
        external_id: game.external_id,
        title: game.title,
        method,
        install_dir: method === "heroic_cli" ? installDir.trim() || null : null,
        platform: method === "heroic_cli" ? platform : null,
        language: method === "heroic_cli" && language ? language : null,
        dlc_ids: method === "heroic_cli" ? selectedDlcs : [],
        metadata: game.metadata,
      });
      onInstallStarted(res);
      if (res.method === "handoff") {
        setHandoffSent(res);
      }
    } catch (err) {
      setError(String(err));
    } finally {
      setSubmitting(false);
    }
  }

  const primaryLabel =
    method === "heroic_cli"
      ? `Install via ${options?.cli_name ?? "Heroic CLI"}`
      : `Install in ${game.launcher}`;

  const footer = (
    <div className="row-actions">
      {isInstalling && progress ? (
        <>
          <button
            type="button"
            className="danger"
            onClick={() => onCancelInstall(progress.job_id)}
          >
            Cancel install
          </button>
          <button type="button" onClick={onClose}>
            Continue in background
          </button>
        </>
      ) : handoffSent ? (
        <>
          <button
            type="button"
            onClick={() => {
              onRescan();
              onClose();
            }}
          >
            Rescan library
          </button>
          <button type="button" className="secondary" onClick={onClose}>
            Done
          </button>
        </>
      ) : (
        <>
          <button type="button" className="secondary" onClick={onClose}>
            Cancel
          </button>
          <button
            type="button"
            disabled={
              loading ||
              submitting ||
              (method === "heroic_cli" && !installDir.trim())
            }
            onClick={() => void handleStartInstall()}
          >
            {submitting ? "Requesting…" : primaryLabel}
          </button>
        </>
      )}
    </div>
  );

  return (
    <Modal
      title={game.title}
      subtitle={`Install via ${game.launcher}`}
      kicker="Uninstalled Library Title"
      className="launcher-install-modal"
      onClose={onClose}
      footer={footer}
    >
      <div className="install-modal-hero">
        {coverSrc ? (
          <img src={coverSrc} alt={game.title} className="install-modal-poster" />
        ) : (
          <div className="install-modal-poster install-modal-poster-placeholder" />
        )}
        <div className="install-modal-meta">
          <div className="row" style={{ gap: "0.45rem", flexWrap: "wrap" }}>
            <span className="pill">{game.launcher}</span>
            {game.supported ? (
              <span className="pill ok">Supported by Emperor</span>
            ) : (
              <span className="pill">No built-in plugin (UE/Unity detectable after install)</span>
            )}
            {game.install_size_bytes ? (
              <span className="pill" title="Estimated install size">
                ~{formatBytes(game.install_size_bytes)}
              </span>
            ) : null}
            {game.review_percentage != null && (
              <span className="pill">{game.review_percentage}% Positive</span>
            )}
            {game.steam_deck === "verified" && (
              <span className="pill ok">Deck Verified</span>
            )}
            {game.steam_deck === "playable" && (
              <span className="pill">Deck Playable</span>
            )}
          </div>

          {(game.developer ||
            game.release_year ||
            (game.playtime_minutes != null && game.playtime_minutes > 0) ||
            game.last_played) && (
            <div className="install-modal-facts note">
              {game.developer && <span>{game.developer}</span>}
              {game.release_year && <span>{game.release_year}</span>}
              <span>Playtime: {formatPlaytime(game.playtime_minutes)}</span>
              {game.last_played ? (
                <span>Last played: {formatLastPlayed(game.last_played)}</span>
              ) : null}
            </div>
          )}

          {game.description && (
            <p className="note install-modal-description">{game.description}</p>
          )}

          {((game.genres && game.genres.length > 0) ||
            (game.features && game.features.length > 0)) && (
            <div className="row" style={{ gap: "0.35rem", flexWrap: "wrap" }}>
              {(game.genres ?? []).map((genre) => (
                <span key={genre} className="pill muted">
                  {genre}
                </span>
              ))}
              {(game.features ?? []).slice(0, 6).map((feat) => (
                <span key={feat} className="pill muted">
                  {FEATURE_LABELS[feat] ?? feat}
                </span>
              ))}
            </div>
          )}

          <div className="install-modal-quick-actions">
            {onToggleFavorite && (
              <button
                type="button"
                className={game.is_favorite ? "library-chip active" : "library-chip"}
                aria-pressed={Boolean(game.is_favorite)}
                onClick={() => onToggleFavorite(game, !game.is_favorite)}
              >
                <FontAwesomeIcon icon={faStar} />{" "}
                {game.is_favorite ? "Favorited" : "Favorite"}
              </button>
            )}
            {onToggleHidden && (
              <button
                type="button"
                className={game.is_hidden ? "library-chip active" : "library-chip"}
                aria-pressed={Boolean(game.is_hidden)}
                onClick={() => onToggleHidden(game, !game.is_hidden)}
              >
                <FontAwesomeIcon icon={game.is_hidden ? faEye : faEyeSlash} />{" "}
                {game.is_hidden ? "Unhide" : "Hide"}
              </button>
            )}
            {onOpenExternalUrl && game.nexus_domain && (
              <button
                type="button"
                className="library-chip"
                onClick={() =>
                  onOpenExternalUrl(`https://www.nexusmods.com/${game.nexus_domain}`)
                }
              >
                Nexus Mods <FontAwesomeIcon icon={faArrowUpRightFromSquare} />
              </button>
            )}
            {onOpenExternalUrl && game.store_url && (
              <button
                type="button"
                className="library-chip"
                onClick={() => onOpenExternalUrl(game.store_url!)}
              >
                Store page <FontAwesomeIcon icon={faArrowUpRightFromSquare} />
              </button>
            )}
            {onOpenExternalUrl && game.source === "steam" && (
              <>
                <button
                  type="button"
                  className="library-chip"
                  onClick={() =>
                    onOpenExternalUrl(`https://www.protondb.com/app/${game.external_id}`)
                  }
                >
                  ProtonDB <FontAwesomeIcon icon={faArrowUpRightFromSquare} />
                </button>
                <button
                  type="button"
                  className="library-chip"
                  onClick={() =>
                    onOpenExternalUrl(`https://steamdb.info/app/${game.external_id}/`)
                  }
                >
                  SteamDB <FontAwesomeIcon icon={faArrowUpRightFromSquare} />
                </button>
              </>
            )}
          </div>

          {options?.handoff_note && <p className="note">{options.handoff_note}</p>}
        </div>
      </div>

      {savedCollectionCount > 0 && (
        <div className="status-card install-modal-collections-callout">
          <div className="row" style={{ justifyContent: "space-between", alignItems: "center" }}>
            <span>
              <FontAwesomeIcon icon={faLayerGroup} /> You have{" "}
              <strong>
                {savedCollectionCount} saved mod{" "}
                {savedCollectionCount === 1 ? "collection" : "collections"}
              </strong>{" "}
              ready for this game.
            </span>
            {onOpenCollections && (
              <button
                type="button"
                className="link-button"
                onClick={() => {
                  onOpenCollections();
                  onClose();
                }}
              >
                View collections
              </button>
            )}
          </div>
        </div>
      )}

      {loading && <p className="note">Loading installation options…</p>}
      {error && <p className="error-text">{error}</p>}

      {handoffSent && (
        <div className="status-card" data-testid="install-handoff-confirmation">
          <strong>{handoffSent.message}</strong>
          <p className="note">
            Once the launcher finishes downloading, click <strong>Rescan library</strong> to
            manage this game in Emperor.
          </p>
        </div>
      )}

      {progress && (
        <div className="install-progress-card" data-testid="install-progress-card">
          <div className="install-progress-head">
            <strong>
              {progress.phase === "completed"
                ? "Installation complete"
                : progress.phase === "failed"
                  ? "Installation failed"
                  : progress.phase === "cancelled"
                    ? "Installation cancelled"
                    : progress.phase === "verifying"
                      ? "Verifying files…"
                      : "Downloading…"}
            </strong>
            <span>
              {progress.percent != null ? `${progress.percent.toFixed(1)}%` : ""}
              {progress.speed_bps ? ` · ${formatBytes(progress.speed_bps)}/s` : ""}
            </span>
          </div>
          <div className="install-progress-track">
            <div
              className="install-progress-fill"
              style={{ width: `${Math.min(100, Math.max(0, progress.percent ?? 0))}%` }}
            />
          </div>
          {progress.message && <p className="note">{progress.message}</p>}
          {progress.error && <p className="error-text">{progress.error}</p>}
        </div>
      )}

      {!loading && options && !handoffSent && !isInstalling && (
        <div className="install-options-form">
          {options.steam_libraries.length > 0 && (
            <div className="install-option-group">
              <h4>Detected Steam Library Folders</h4>
              <ul className="steam-library-folders">
                {options.steam_libraries.map((lib) => {
                  const fits =
                    game.install_size_bytes != null &&
                    game.install_size_bytes > 0 &&
                    lib.free_bytes != null
                      ? lib.free_bytes >= game.install_size_bytes
                      : null;
                  return (
                    <li key={lib.path}>
                      <code>{lib.path}</code>
                      <span className="row" style={{ gap: "0.4rem", alignItems: "center" }}>
                        <span className="note">
                          {lib.free_bytes != null ? `${formatBytes(lib.free_bytes)} free` : ""}
                        </span>
                        {fits === true && <span className="pill ok">Fits</span>}
                        {fits === false && <span className="pill warn">Low space</span>}
                      </span>
                    </li>
                  );
                })}
              </ul>
            </div>
          )}

          {isHeroic && (
            <>
              <div className="install-option-group">
                <h4>Install Method</h4>
                <div className="row" style={{ gap: "0.75rem", flexWrap: "wrap" }}>
                  <label className="radio-option">
                    <input
                      type="radio"
                      name="heroic-install-method"
                      checked={method === "heroic_cli"}
                      disabled={!options.cli_available}
                      onChange={() => setMethod("heroic_cli")}
                    />
                    <span>
                      Direct install via {options.cli_name ?? "Heroic CLI"}
                      {!options.cli_available ? " (CLI not found)" : ""}
                    </span>
                  </label>
                  <label className="radio-option">
                    <input
                      type="radio"
                      name="heroic-install-method"
                      checked={method === "handoff"}
                      onChange={() => setMethod("handoff")}
                    />
                    <span>Open in Heroic Launcher</span>
                  </label>
                </div>
              </div>

              {method === "heroic_cli" && (
                <>
                  <div className="install-option-group">
                    <label htmlFor="heroic-install-dir">Install Folder</label>
                    <div className="row">
                      <input
                        id="heroic-install-dir"
                        type="text"
                        value={installDir}
                        onChange={(e) => setInstallDir(e.target.value)}
                        placeholder="/path/to/Games/Heroic"
                      />
                      <button type="button" className="secondary" onClick={() => void pickInstallFolder()}>
                        Browse…
                      </button>
                    </div>
                    {options.default_dir_free_bytes != null && (
                      <p className="note">
                        Available space: {formatBytes(options.default_dir_free_bytes)}
                      </p>
                    )}
                  </div>

                  {options.platforms.length > 1 && (
                    <div className="install-option-group">
                      <label htmlFor="heroic-platform">Platform</label>
                      <select
                        id="heroic-platform"
                        value={platform}
                        onChange={(e) => setPlatform(e.target.value)}
                      >
                        {options.platforms.map((p) => (
                          <option key={p} value={p}>
                            {p.charAt(0).toUpperCase() + p.slice(1)}
                          </option>
                        ))}
                      </select>
                    </div>
                  )}

                  {options.languages.length > 1 && (
                    <div className="install-option-group">
                      <label htmlFor="heroic-language">Language</label>
                      <select
                        id="heroic-language"
                        value={language}
                        onChange={(e) => setLanguage(e.target.value)}
                      >
                        {options.languages.map((lang) => (
                          <option key={lang} value={lang}>
                            {lang}
                          </option>
                        ))}
                      </select>
                    </div>
                  )}

                  {options.dlcs.length > 0 && (
                    <div className="install-option-group">
                      <div className="row" style={{ justifyContent: "space-between" }}>
                        <h4>DLCs ({selectedDlcs.length}/{options.dlcs.length})</h4>
                        <div className="row" style={{ gap: "0.5rem" }}>
                          <button
                            type="button"
                            className="link-button"
                            onClick={() => setSelectedDlcs(options.dlcs.map((d) => d.app_name))}
                          >
                            Select all
                          </button>
                          <button
                            type="button"
                            className="link-button"
                            onClick={() => setSelectedDlcs([])}
                          >
                            Clear
                          </button>
                        </div>
                      </div>
                      <ul className="install-dlc-list">
                        {options.dlcs.map((dlc) => (
                          <li key={dlc.app_name}>
                            <label>
                              <input
                                type="checkbox"
                                checked={selectedDlcs.includes(dlc.app_name)}
                                onChange={() => toggleDlc(dlc.app_name)}
                              />
                              <span>{dlc.title}</span>
                            </label>
                          </li>
                        ))}
                      </ul>
                    </div>
                  )}
                </>
              )}
            </>
          )}
        </div>
      )}
    </Modal>
  );
}
