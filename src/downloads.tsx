import { FontAwesomeIcon } from "@fortawesome/react-fontawesome";
import { faTrashCan } from "@fortawesome/free-solid-svg-icons";
import { memo, useEffect, useMemo, useRef, useState } from "react";
import { DownloadsSkeleton } from "./Skeleton";
import type { DownloadItem } from "./types";

const RECENT_PAGE_SIZE = 25;
const QUEUE_PAGE_SIZE = 30;

export type AssistQueueEntry = {
  id: string;
  gameId: string;
  domain: string;
  modId: number;
  fileId: number;
  name: string;
  version?: string | null;
  /** When set, staging replaces this existing staged mod (e.g. free-account update). */
  replaceStagedId?: string | null;
  /** File chooser title or archive name, when it differs from the mod title. */
  fileName?: string | null;
};

export type AssistQueueState = {
  batchId: string;
  label: string | null;
  entries: AssistQueueEntry[];
  head: number;
  completed: number;
  failures: { name: string; reason: string }[];
  cancelled: boolean;
  collection?: {
    slug: string;
    name: string;
    revision: number | null;
    existingModIds: string[];
    files: { modId: number; fileId: number }[];
  } | null;
  emperorShare?: {
    collectionId: string;
    name: string;
    code?: string | null;
    existingModIds: string[];
    memberIds: string[];
    files: { domain: string; modId: number; fileId: number }[];
    friendSync?: {
      peerId: string;
      friendCollectionId: string;
    } | null;
  } | null;
};

/** Batch still has in-flight downloads after Assist sequencing finished. */
export type ActiveDownloadBatch = {
  id: string;
  label: string | null;
  gameId?: string;
  collection?: AssistQueueState["collection"];
  emperorShare?: AssistQueueState["emperorShare"];
};

export function createQueueEntry(
  gameId: string,
  domain: string,
  modId: number,
  fileId: number,
  name: string,
  version?: string | null,
  replaceStagedId?: string | null,
  fileName?: string | null,
): AssistQueueEntry {
  return {
    id: crypto.randomUUID(),
    gameId,
    domain,
    modId,
    fileId,
    name,
    version,
    replaceStagedId: replaceStagedId ?? null,
    fileName: fileName ?? null,
  };
}

function statusLabel(status: string): string {
  switch (status) {
    case "queued":
      return "Queued";
    case "downloading":
      return "Downloading";
    case "extracting":
      return "Installing";
    case "awaiting_steam_subscribe":
      return "Waiting for Steam subscribe";
    case "paused":
      return "Paused";
    case "staged":
    case "done":
      return "Complete";
    case "failed":
      return "Failed";
    case "cancelled":
      return "Cancelled";
    default:
      return status;
  }
}

export function formatBytes(n: number): string {
  if (n < 1024) return `${n} B`;
  if (n < 1024 * 1024) return `${(n / 1024).toFixed(1)} KB`;
  if (n < 1024 * 1024 * 1024) return `${(n / (1024 * 1024)).toFixed(1)} MB`;
  return `${(n / (1024 * 1024 * 1024)).toFixed(2)} GB`;
}

function formatSpeed(bps: number): string {
  if (bps <= 0) return "";
  return `${formatBytes(bps)}/s`;
}

function formatEta(seconds: number): string {
  if (!Number.isFinite(seconds) || seconds < 0) return "";
  if (seconds < 60) return `~${Math.ceil(seconds)}s`;
  if (seconds < 3600) {
    const m = Math.floor(seconds / 60);
    const s = Math.ceil(seconds % 60);
    return `~${m}m ${s}s`;
  }
  const h = Math.floor(seconds / 3600);
  const m = Math.floor((seconds % 3600) / 60);
  return `~${h}h ${m}m`;
}

function progressDetail(d: DownloadItem): string {
  if (d.status === "extracting") {
    return "Installing…";
  }
  if (d.status === "awaiting_steam_subscribe") {
    return "Click Subscribe in Steam to finish downloading";
  }
  const parts: string[] = [];
  if (d.bytes_total != null && d.bytes_total > 0) {
    parts.push(`${formatBytes(d.bytes_downloaded)} / ${formatBytes(d.bytes_total)}`);
  } else if (d.bytes_downloaded > 0) {
    parts.push(formatBytes(d.bytes_downloaded));
  }
  if (d.status === "downloading" && d.speed_bps > 0) {
    parts.push(formatSpeed(d.speed_bps));
    if (d.bytes_total != null && d.bytes_total > d.bytes_downloaded) {
      const eta = (d.bytes_total - d.bytes_downloaded) / d.speed_bps;
      const etaLabel = formatEta(eta);
      if (etaLabel) parts.push(etaLabel);
    }
  }
  return parts.join(" · ");
}

function progressPercent(d: DownloadItem): number | null {
  if (d.bytes_total == null || d.bytes_total <= 0) return null;
  return Math.min(100, Math.round((d.bytes_downloaded / d.bytes_total) * 100));
}

type DownloadsWorkspaceProps = {
  downloads: DownloadItem[];
  queue: AssistQueueState | null;
  activeBatch: ActiveDownloadBatch | null;
  assistActive: boolean;
  assistHint: string | null;
  active?: boolean;
  loading?: boolean;
  onRefresh: () => void;
  onSkip: () => void;
  onCancel: () => void;
  onCancelRemaining: () => void;
  onCancelBatch?: (batchId: string) => void;
  onCancelDownload: (id: string) => void;
  onRestartDownload: (id: string) => void;
  onRetryAssistOpening: () => void;
  isDownloadStuck: (id: string, status: string) => boolean;
  onClearRecent: (ids: string[]) => void;
  onOpenRecent: (item: DownloadItem) => void;
  onRemoveDownload: (id: string) => void;
  onPauseDownload: (id: string) => void;
  onResumeDownload: (id: string) => void;
  onOpenSteamSubscribe?: (publishedFileId: number) => void;
  onAssistHost: (el: HTMLDivElement | null) => void;
};

export const DownloadsWorkspace = memo(function DownloadsWorkspace(
  props: DownloadsWorkspaceProps,
) {
  const {
    downloads,
    queue,
    activeBatch,
    assistActive,
    assistHint,
    active = true,
    loading = false,
    onRefresh,
    onSkip,
    onCancel,
    onCancelRemaining,
    onCancelBatch,
    onCancelDownload,
    onRestartDownload,
    onRetryAssistOpening,
    isDownloadStuck,
    onClearRecent,
    onOpenRecent,
    onRemoveDownload,
    onPauseDownload,
    onResumeDownload,
    onOpenSteamSubscribe,
    onAssistHost,
  } = props;

  const hostRef = useRef<HTMLDivElement | null>(null);
  const [showAssistRetry, setShowAssistRetry] = useState(false);
  const [recentLimit, setRecentLimit] = useState(RECENT_PAGE_SIZE);
  const [queueLimit, setQueueLimit] = useState(QUEUE_PAGE_SIZE);

  useEffect(() => {
    if (!active) {
      onAssistHost(null);
      return;
    }
    onAssistHost(hostRef.current);
    return () => onAssistHost(null);
  }, [active, loading, onAssistHost]);

  const current =
    queue && queue.head < queue.entries.length ? queue.entries[queue.head] : null;

  useEffect(() => {
    if (!current || assistActive || queue?.cancelled) {
      setShowAssistRetry(false);
      return;
    }
    const timer = window.setTimeout(() => setShowAssistRetry(true), 30000);
    return () => window.clearTimeout(timer);
  }, [current, assistActive, queue?.cancelled, queue?.head]);

  const pending = useMemo(
    () => (queue ? queue.entries.slice(queue.head + 1) : []),
    [queue],
  );
  const activeDownloads = useMemo(
    () =>
      downloads.filter(
        (d) =>
          d.status === "downloading" ||
          d.status === "extracting" ||
          d.status === "awaiting_steam_subscribe" ||
          d.status === "paused",
      ),
    [downloads],
  );
  const queuedDownloads = useMemo(() => {
    const queued = downloads.filter((d) => d.status === "queued");
    // Backend stores newest-first; reverse so the Queue pane shows FIFO execution order.
    queued.reverse();
    return queued;
  }, [downloads]);
  const recentDownloads = useMemo(
    () =>
      downloads.filter(
        (d) =>
          d.status !== "queued" &&
          d.status !== "downloading" &&
          d.status !== "extracting" &&
          d.status !== "paused",
      ),
    [downloads],
  );
  const backendBatch = useMemo(() => {
    if (queue) return null;
    const anchor =
      activeDownloads.find((d) => d.batch_id) ??
      queuedDownloads.find((d) => d.batch_id);
    if (!anchor?.batch_id) return null;
    const id = anchor.batch_id;
    const members = downloads.filter((d) => d.batch_id === id);
    const completed = members.filter(
      (d) => d.status === "done" || d.status === "staged",
    ).length;
    const remaining = members.filter(
      (d) =>
        d.status === "queued" ||
        d.status === "downloading" ||
        d.status === "extracting" ||
        d.status === "awaiting_steam_subscribe" ||
        d.status === "paused",
    ).length;
    const label = members.find((d) => d.batch_label)?.batch_label ?? null;
    return { id, label, completed, total: members.length, remaining };
  }, [queue, activeDownloads, queuedDownloads, downloads]);
  const visibleRecent = useMemo(
    () => recentDownloads.slice(0, recentLimit),
    [recentDownloads, recentLimit],
  );
  const visiblePending = useMemo(
    () => pending.slice(0, queueLimit),
    [pending, queueLimit],
  );
  const visibleQueued = useMemo(
    () => queuedDownloads.slice(0, Math.max(0, queueLimit - visiblePending.length)),
    [queuedDownloads, queueLimit, visiblePending.length],
  );
  const totalQueuedOverflow =
    pending.length + queuedDownloads.length - visiblePending.length - visibleQueued.length;
  const showCancelRemaining =
    !queue &&
    !!activeBatch &&
    (activeDownloads.some((d) => d.batch_id === activeBatch.id) ||
      queuedDownloads.some((d) => d.batch_id === activeBatch.id));
  const showCancelBackendBatch =
    !queue &&
    !showCancelRemaining &&
    !!backendBatch &&
    backendBatch.remaining > 0 &&
    (backendBatch.total > 1 || queuedDownloads.some((d) => d.batch_id === backendBatch.id)) &&
    typeof onCancelBatch === "function";

  return (
    <section className="panel downloads-workspace">
      <div className="panel-head">
        <div>
          <h1>Downloads</h1>
          {queue?.label ? (
            <p className="downloads-subtitle">
              {queue.label} — {queue.completed}/{queue.entries.length} started
            </p>
          ) : showCancelRemaining && activeBatch?.label ? (
            <p className="downloads-subtitle">
              {activeBatch.label} — finishing remaining downloads
            </p>
          ) : backendBatch?.label && backendBatch.remaining > 0 ? (
            <p className="downloads-subtitle">
              {backendBatch.label} — {backendBatch.completed}/{backendBatch.total} complete
            </p>
          ) : null}
        </div>
        <div className="panel-head-actions">
          {queue && !queue.cancelled && current ? (
            <>
              {showAssistRetry ? (
                <button type="button" onClick={onRetryAssistOpening}>
                  Retry opening
                </button>
              ) : null}
              <button type="button" className="danger" onClick={onSkip}>
                Skip current
              </button>
              <button type="button" className="danger" onClick={onCancel}>
                Cancel queue
              </button>
            </>
          ) : null}
          {showCancelRemaining ? (
            <button type="button" className="danger" onClick={onCancelRemaining}>
              Cancel remaining downloads
            </button>
          ) : showCancelBackendBatch && backendBatch ? (
            <button
              type="button"
              className="danger"
              onClick={() => onCancelBatch!(backendBatch.id)}
            >
              Cancel remaining downloads
            </button>
          ) : null}
          <button type="button" onClick={onRefresh}>
            Refresh
          </button>
        </div>
      </div>

      {loading && downloads.length === 0 && !queue ? (
        <DownloadsSkeleton />
      ) : (
      <div className="downloads-layout">
        <div className="downloads-active">
          <h2>Downloading & installing</h2>
          <ul className="list">
            {activeDownloads.map((d) => {
              const pct = progressPercent(d);
              const detail = progressDetail(d);
              const stuck = isDownloadStuck(d.id, d.status);
              return (
                <li key={d.id} className="downloads-active-item">
                  <div className="downloads-active-row">
                    <div className="downloads-active-meta">
                      <strong>{d.label}</strong>
                      {d.file_name ? (
                        <small
                          className="downloads-active-filename"
                          title={d.file_name}
                        >
                          {d.file_name}
                        </small>
                      ) : null}
                      <small>
                        {statusLabel(d.status)}
                        {pct != null ? ` · ${pct}%` : ""}
                        {detail ? ` · ${detail}` : ""}
                      </small>
                      {stuck ? (
                        <small className="downloads-stuck-hint">
                          No progress — try Restart
                        </small>
                      ) : null}
                    </div>
                    <div className="downloads-active-actions">
                      {d.status === "awaiting_steam_subscribe" &&
                      d.page?.source === "steam" &&
                      onOpenSteamSubscribe ? (() => {
                        const pubId = d.page.published_file_id;
                        return (
                          <button
                            type="button"
                            className="downloads-control-one"
                            onClick={() => onOpenSteamSubscribe(pubId)}
                          >
                            Open Steam page
                          </button>
                        );
                      })() : null}
                      <button
                        type="button"
                        className="downloads-control-one"
                        onClick={() => onRestartDownload(d.id)}
                      >
                        Restart
                      </button>
                      {d.status === "downloading" ? (
                        <button
                          type="button"
                          className="downloads-control-one"
                          onClick={() => onPauseDownload(d.id)}
                        >
                          Pause
                        </button>
                      ) : null}
                      {d.status === "paused" ? (
                        <button
                          type="button"
                          className="downloads-control-one"
                          onClick={() => onResumeDownload(d.id)}
                        >
                          Resume
                        </button>
                      ) : null}
                      <button
                        type="button"
                        className="danger downloads-cancel-one"
                        onClick={() => onCancelDownload(d.id)}
                      >
                        Cancel
                      </button>
                    </div>
                  </div>
                  <div
                    className={
                      pct != null
                        ? "downloads-progress"
                        : "downloads-progress downloads-progress-indeterminate"
                    }
                    role="progressbar"
                    aria-valuemin={0}
                    aria-valuemax={100}
                    aria-valuenow={pct ?? undefined}
                  >
                    <div
                      className="downloads-progress-bar"
                      style={
                        pct != null
                          ? { transform: `scaleX(${Math.min(100, Math.max(0, pct)) / 100})` }
                          : undefined
                      }
                    />
                  </div>
                </li>
              );
            })}
            {activeDownloads.length === 0 && (
              <li className="empty">Nothing downloading right now.</li>
            )}
          </ul>
          {recentDownloads.length > 0 && (
            <>
              <div className="downloads-recent-head">
                <h2 className="downloads-recent-heading">Recent</h2>
                <button
                  type="button"
                  className="downloads-recent-clear"
                  onClick={() => onClearRecent(recentDownloads.map((d) => d.id))}
                >
                  Clear
                </button>
              </div>
              <ul className="list downloads-recent">
                {visibleRecent.map((d) => {
                  const openable = d.page != null;
                  const recoverable = d.status === "failed" || d.status === "cancelled";
                  const canRetry = recoverable && Boolean(d.can_restart);
                  const canOpenMod = recoverable && !d.can_restart && openable;
                  const identity = (
                    <>
                      <strong>{d.label}</strong>
                      {d.file_name ? <small>{d.file_name}</small> : null}
                      <small className={d.status === "failed" ? "downloads-recent-error" : undefined}>
                        {statusLabel(d.status)}
                        {d.error ? ` · ${d.error}` : ""}
                      </small>
                    </>
                  );
                  return (
                    <li key={d.id}>
                      {openable ? (
                        <div
                          className="downloads-recent-page"
                          role="button"
                          tabIndex={0}
                          onClick={() => onOpenRecent(d)}
                          onKeyDown={(e) => {
                            if (e.key === "Enter" || e.key === " ") {
                              e.preventDefault();
                              onOpenRecent(d);
                            }
                          }}
                        >
                          {identity}
                        </div>
                      ) : (
                        <div>{identity}</div>
                      )}
                      <div className="downloads-recent-actions">
                        {canRetry ? (
                          <button
                            type="button"
                            className="downloads-control-one"
                            onClick={() => onRestartDownload(d.id)}
                          >
                            Retry
                          </button>
                        ) : canOpenMod ? (
                          <button
                            type="button"
                            className="downloads-control-one"
                            onClick={() => onOpenRecent(d)}
                          >
                            Open mod
                          </button>
                        ) : null}
                        <button
                          type="button"
                          className="downloads-recent-remove icon-btn"
                          onClick={() => onRemoveDownload(d.id)}
                          aria-label={`Remove ${d.label}`}
                          title="Remove"
                        >
                          <FontAwesomeIcon icon={faTrashCan} />
                        </button>
                      </div>
                    </li>
                  );
                })}
              </ul>
              {recentDownloads.length > visibleRecent.length && (
                <div className="list-load-more">
                  <button
                    type="button"
                    className="linkish"
                    onClick={() => setRecentLimit((n) => n + RECENT_PAGE_SIZE)}
                  >
                    Show more ({recentDownloads.length - visibleRecent.length} remaining)
                  </button>
                </div>
              )}
            </>
          )}
        </div>

        <div className="downloads-right">
          <div className="downloads-assist-pane">
            <div className="downloads-assist-head">
              <h2>Download Assist</h2>
              {current ? <span className="pill">{current.name}</span> : null}
            </div>
            <div className="downloads-assist-frame">
              <div
                ref={hostRef}
                className={assistActive ? "downloads-assist-host active" : "downloads-assist-host"}
              >
                {!assistActive && (
                  <p className="note downloads-assist-placeholder">
                    {current
                      ? "Assist panel will appear here when a free download is queued."
                      : "Install a mod to start a download, or queue collection mods below."}
                  </p>
                )}
              </div>
            </div>
            {assistHint ? <p className="note downloads-assist-hint">{assistHint}</p> : null}
          </div>

          <div className="downloads-queue-pane">
            <h2>Queue</h2>
            <ul className="list">
              {current && (
                <li className="downloads-queue-current">
                  <div>
                    <strong>{current.name}</strong>
                    <small>Current — opening in Assist above</small>
                  </div>
                </li>
              )}
              {visiblePending.map((entry, i) => (
                <li key={entry.id}>
                  <div>
                    <strong>{entry.name}</strong>
                    <small>
                      Up next · #{queue!.head + i + 2}
                      {entry.version ? ` · v${entry.version}` : ""}
                    </small>
                  </div>
                </li>
              ))}
              {visibleQueued.map((d, i) => (
                <li key={d.id} className="downloads-queue-item">
                  <div>
                    <strong>{d.label}</strong>
                    <small>
                      Queued · #{visiblePending.length + i + 1}
                      {d.batch_label ? ` · ${d.batch_label}` : ""}
                    </small>
                  </div>
                  <button
                    type="button"
                    className="danger downloads-cancel-one"
                    onClick={() => onCancelDownload(d.id)}
                  >
                    Cancel
                  </button>
                </li>
              ))}
              {!current && pending.length === 0 && queuedDownloads.length === 0 && (
                <li className="empty">Queue is empty.</li>
              )}
            </ul>
            {totalQueuedOverflow > 0 && (
              <div className="list-load-more">
                <button
                  type="button"
                  className="linkish"
                  onClick={() => setQueueLimit((n) => n + QUEUE_PAGE_SIZE)}
                >
                  Show more ({totalQueuedOverflow} remaining)
                </button>
              </div>
            )}
          </div>
        </div>
      </div>
      )}
    </section>
  );
});
