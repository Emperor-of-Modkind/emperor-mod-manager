import { Component, memo, useCallback, useEffect, useRef, useState, type ReactNode } from "react";
import { ToolsSkeleton, ToolsWorkspaceSkeleton } from "./Skeleton";
import { FontAwesomeIcon } from "@fortawesome/react-fontawesome";
import { faGear } from "@fortawesome/free-solid-svg-icons";
import { api } from "./api";
import { Modal } from "./Modal";
import { useNavSettledEffect } from "./perf";
import type {
  AutoHdrVkConfig,
  AutoHdrVkGlobal,
  GamePluginToolsGroup,
  GameToolOverrides,
  GameToolsResponse,
  LsfgVkConfig,
  LsfgVkGlobal,
  LsfgVkProfile,
  ManagedGame,
  PluginToolStatus,
  ToolsStatusResponse,
  ToolGameState,
  ToolStatus,
} from "./types";

type SettingsTool = "lsfg_vk" | "autohdr_vk";

const defaultToolState = (): ToolGameState => ({
  enabled: false,
  use_global_settings: true,
});

const defaultOverrides = (): GameToolOverrides => ({
  lsfg_vk: defaultToolState(),
  autohdr_vk: defaultToolState(),
  executables: [],
});

const defaultLsfgGlobal = (): LsfgVkGlobal => ({
  dll: null,
  allow_fp16: true,
});

const defaultLsfgProfile = (): LsfgVkProfile => ({
  name: "Default",
  active_in: [],
  multiplier: 2,
  target_fps: 0,
  flow_scale: 1,
  performance_mode: false,
  pacing: "none",
  gpu: null,
});

const defaultHdrGlobal = (): AutoHdrVkGlobal => ({
  intensity: 0.5,
  color_intensity: 0.33,
  expansion_shape: 0.55,
  black_floor: 0,
  highlight_stretch: 0.45,
  encoding: "auto",
  set_hdr_metadata: true,
  prefer_hdr_swapchain: true,
  enabled: true,
});

function normalizeLsfgConfig(raw: unknown): LsfgVkConfig {
  const r = raw as Record<string, unknown> | null | undefined;
  const profiles = (r?.profiles ?? r?.profile) as LsfgVkProfile[] | undefined;
  return {
    global: { ...defaultLsfgGlobal(), ...(r?.global as LsfgVkGlobal | undefined) },
    profiles:
      Array.isArray(profiles) && profiles.length > 0
        ? profiles
        : [defaultLsfgProfile()],
  };
}

function normalizeHdrConfig(raw: unknown): AutoHdrVkConfig {
  const r = raw as Record<string, unknown> | null | undefined;
  const profiles = (r?.profiles ?? r?.profile) as AutoHdrVkConfig["profiles"] | undefined;
  return {
    global: { ...defaultHdrGlobal(), ...(r?.global as AutoHdrVkGlobal | undefined) },
    profiles: Array.isArray(profiles) ? profiles : [],
  };
}

type ToolsWorkspaceState = "loading" | "error" | "not_linux" | "ready";

export class ToolsErrorBoundary extends Component<
  { children: ReactNode },
  { error: string | null }
> {
  state = { error: null as string | null };

  static getDerivedStateFromError(error: unknown) {
    return { error: String(error) };
  }

  render() {
    if (this.state.error) {
      return (
        <section className="panel">
          <div className="panel-head">
            <h1>Tools</h1>
          </div>
          <div className="detail-body">
            <p className="error-banner">Tools panel crashed: {this.state.error}</p>
            <button type="button" onClick={() => this.setState({ error: null })}>
              Try again
            </button>
          </div>
        </section>
      );
    }
    return this.props.children;
  }
}

function toolStatusBadge(status: ToolStatus): { label: string; kind: string } {
  if (!status.installed) return { label: "Not installed", kind: "muted" };
  if (status.update_available) return { label: "Update available", kind: "warn" };
  return { label: "Installed", kind: "ok" };
}

function ToolInstallCard({
  label,
  status,
  repo,
  onInstall,
  onCheckUpdates,
  onOpenSettings,
  settingsDisabled,
  busy,
  checkingUpdates,
}: {
  label: string;
  status: ToolStatus;
  repo: string;
  onInstall: () => void;
  onCheckUpdates: () => void;
  onOpenSettings: () => void;
  settingsDisabled: boolean;
  busy: boolean;
  checkingUpdates: boolean;
}) {
  const badge = toolStatusBadge(status);
  return (
    <article className="panel tool-card">
      <div className="tool-card-head">
        <h2>{label}</h2>
        <span className={`tool-status-badge tool-status-badge-${badge.kind}`}>{badge.label}</span>
      </div>
      <div className="tool-card-body">
        {status.version && (
          <p>
            <strong>Version:</strong> {status.version}
          </p>
        )}
        {status.latest_version && (
          <p>
            <strong>Latest:</strong> {status.latest_version}
          </p>
        )}
        <p className="muted">
          <a href={`https://github.com/${repo}`} target="_blank" rel="noreferrer">
            github.com/{repo}
          </a>
        </p>
      </div>
      <div className="tool-card-actions">
        <button type="button" onClick={onCheckUpdates} disabled={busy || checkingUpdates}>
          {checkingUpdates ? "Checking…" : "Check updates"}
        </button>
        <button type="button" onClick={onInstall} disabled={busy || checkingUpdates}>
          {busy ? "Working…" : status.installed ? "Update" : "Install"}
        </button>
        <button
          type="button"
          className="icon-btn"
          onClick={onOpenSettings}
          disabled={settingsDisabled || busy}
          aria-label="Settings"
          title="Settings"
        >
          <FontAwesomeIcon icon={faGear} />
        </button>
      </div>
    </article>
  );
}

function LsfgSettingsForm({
  config,
  onChange,
}: {
  config: LsfgVkConfig;
  onChange: (cfg: LsfgVkConfig) => void;
}) {
  const global = config.global ?? defaultLsfgGlobal();
  const profile = config.profiles?.[0] ?? defaultLsfgProfile();
  const setProfile = (patch: Partial<LsfgVkProfile>) => {
    const profiles = [...(config.profiles ?? [defaultLsfgProfile()])];
    profiles[0] = { ...profile, ...patch };
    onChange({ ...config, global, profiles });
  };
  return (
    <div className="tool-settings">
      <label>
        Lossless.dll path
        <input
          value={global.dll ?? ""}
          onChange={(e) =>
            onChange({
              ...config,
              global: { ...global, dll: e.target.value || null },
              profiles: config.profiles ?? [defaultLsfgProfile()],
            })
          }
        />
      </label>
      <label className="checkbox">
        <input
          type="checkbox"
          checked={global.allow_fp16 ?? true}
          onChange={(e) =>
            onChange({
              ...config,
              global: { ...global, allow_fp16: e.target.checked },
              profiles: config.profiles ?? [defaultLsfgProfile()],
            })
          }
        />
        Allow half-precision (FP16)
      </label>
      <label>
        Multiplier
        <input
          type="number"
          min={2}
          value={profile.multiplier ?? 2}
          onChange={(e) => setProfile({ multiplier: Number(e.target.value) || 2 })}
        />
      </label>
      <label>
        Flow scale
        <input
          type="number"
          min={0.25}
          max={1}
          step={0.05}
          value={profile.flow_scale ?? 1}
          onChange={(e) => setProfile({ flow_scale: Number(e.target.value) || 1 })}
        />
      </label>
      <label>
        Target FPS (0 = off)
        <input
          type="number"
          min={0}
          value={profile.target_fps ?? 0}
          onChange={(e) => setProfile({ target_fps: Number(e.target.value) || 0 })}
        />
      </label>
      <label className="checkbox">
        <input
          type="checkbox"
          checked={profile.performance_mode ?? false}
          onChange={(e) => setProfile({ performance_mode: e.target.checked })}
        />
        Performance mode
      </label>
      <label>
        GPU
        <input
          value={profile.gpu ?? ""}
          onChange={(e) => setProfile({ gpu: e.target.value || null })}
        />
      </label>
    </div>
  );
}

function AutoHdrSettingsForm({
  config,
  onChange,
}: {
  config: AutoHdrVkConfig;
  onChange: (cfg: AutoHdrVkConfig) => void;
}) {
  const g = config.global ?? defaultHdrGlobal();
  const setGlobal = (patch: Partial<AutoHdrVkGlobal>) =>
    onChange({
      ...config,
      global: { ...g, ...patch },
      profiles: config.profiles ?? [],
    });
  return (
    <div className="tool-settings">
      <label>
        Intensity
        <input
          type="range"
          min={0}
          max={1}
          step={0.01}
          value={g.intensity ?? 0.5}
          onChange={(e) => setGlobal({ intensity: Number(e.target.value) })}
        />
        <span>{(g.intensity ?? 0).toFixed(2)}</span>
      </label>
      <label>
        Color intensity
        <input
          type="range"
          min={0}
          max={1}
          step={0.01}
          value={g.color_intensity ?? 0.33}
          onChange={(e) => setGlobal({ color_intensity: Number(e.target.value) })}
        />
      </label>
      <label>
        Expansion shape
        <input
          type="range"
          min={0}
          max={1}
          step={0.01}
          value={g.expansion_shape ?? 0.55}
          onChange={(e) => setGlobal({ expansion_shape: Number(e.target.value) })}
        />
      </label>
      <label>
        Black floor
        <input
          type="range"
          min={0}
          max={1}
          step={0.01}
          value={g.black_floor ?? 0}
          onChange={(e) => setGlobal({ black_floor: Number(e.target.value) })}
        />
      </label>
      <label>
        Highlight stretch
        <input
          type="range"
          min={0}
          max={2}
          step={0.05}
          value={g.highlight_stretch ?? 0.45}
          onChange={(e) => setGlobal({ highlight_stretch: Number(e.target.value) })}
        />
      </label>
      <label>
        Encoding
        <select
          value={g.encoding ?? "auto"}
          onChange={(e) => setGlobal({ encoding: e.target.value })}
        >
          <option value="auto">auto</option>
          <option value="pq">pq</option>
          <option value="scrgb">scrgb</option>
          <option value="sdr_preview">sdr_preview</option>
        </select>
      </label>
      <label className="checkbox">
        <input
          type="checkbox"
          checked={g.prefer_hdr_swapchain ?? true}
          onChange={(e) => setGlobal({ prefer_hdr_swapchain: e.target.checked })}
        />
        Prefer HDR swapchain
      </label>
      <label className="checkbox">
        <input
          type="checkbox"
          checked={g.set_hdr_metadata ?? true}
          onChange={(e) => setGlobal({ set_hdr_metadata: e.target.checked })}
        />
        Set HDR metadata
      </label>
    </div>
  );
}

function LsfgSettingsDialog({
  initial,
  onClose,
  onSaved,
}: {
  initial: LsfgVkConfig;
  onClose: () => void;
  onSaved: (cfg: LsfgVkConfig) => void;
}) {
  const [draft, setDraft] = useState(initial);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const save = async () => {
    setSaving(true);
    setError(null);
    try {
      await api.setLsfgVkConfig(draft);
      onSaved(draft);
      onClose();
    } catch (e) {
      setError(String(e));
    } finally {
      setSaving(false);
    }
  };

  const footer = (
    <div className="modal-foot-actions">
      <button type="button" className="linkish" onClick={onClose} disabled={saving}>
        Cancel
      </button>
      <button type="button" onClick={() => void save()} disabled={saving}>
        {saving ? "Saving…" : "Save"}
      </button>
    </div>
  );

  return (
    <Modal title="lsfg-vk settings" subtitle="Global defaults for all games" onClose={onClose} footer={footer}>
      {error ? <p className="error-banner">{error}</p> : null}
      <LsfgSettingsForm config={draft} onChange={setDraft} />
    </Modal>
  );
}

function AutoHdrSettingsDialog({
  initial,
  onClose,
  onSaved,
}: {
  initial: AutoHdrVkConfig;
  onClose: () => void;
  onSaved: (cfg: AutoHdrVkConfig) => void;
}) {
  const [draft, setDraft] = useState(initial);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const save = async () => {
    setSaving(true);
    setError(null);
    try {
      await api.setAutohdrVkConfig(draft);
      onSaved(draft);
      onClose();
    } catch (e) {
      setError(String(e));
    } finally {
      setSaving(false);
    }
  };

  const footer = (
    <div className="modal-foot-actions">
      <button type="button" className="linkish" onClick={onClose} disabled={saving}>
        Cancel
      </button>
      <button type="button" onClick={() => void save()} disabled={saving}>
        {saving ? "Saving…" : "Save"}
      </button>
    </div>
  );

  return (
    <Modal
      title="AutoHDR-VK settings"
      subtitle="Global defaults for all games"
      onClose={onClose}
      footer={footer}
    >
      {error ? <p className="error-banner">{error}</p> : null}
      <AutoHdrSettingsForm config={draft} onChange={setDraft} />
    </Modal>
  );
}

const TOOLS_REFRESH_TTL_MS = 60_000;
const gameToolsCache = new Map<string, GameToolsResponse>();

export function invalidateGameToolsCache(gameId?: string): void {
  if (gameId) {
    gameToolsCache.delete(gameId);
  } else {
    gameToolsCache.clear();
  }
}

function PluginToolCard({
  tool,
  isBusy,
  anyBusy,
  checkingUpdates,
  onCheckUpdates,
  onInstall,
  onUninstall,
}: {
  tool: PluginToolStatus;
  isBusy: boolean;
  anyBusy: boolean;
  checkingUpdates: boolean;
  onCheckUpdates: () => void;
  onInstall: () => void;
  onUninstall: () => void;
}) {
  const badge = !tool.installed
    ? { label: "Not installed", kind: "muted" }
    : tool.update_available
      ? { label: "Update available", kind: "warn" }
      : { label: "Installed", kind: "ok" };
  return (
    <article className="panel tool-card">
      <div className="tool-card-head">
        <h3>{tool.name}</h3>
        <span className={`tool-status-badge tool-status-badge-${badge.kind}`}>{badge.label}</span>
      </div>
      <div className="tool-card-body">
        <p className="muted">{tool.description}</p>
        {tool.installed_version && (
          <p>
            <strong>Installed:</strong> {tool.installed_version}
          </p>
        )}
        {tool.latest_version && (
          <p>
            <strong>Latest:</strong> {tool.latest_version}
          </p>
        )}
        {tool.status_detail && <p className="muted">{tool.status_detail}</p>}
        {(tool.notes ?? []).map((note) => (
          <p key={note} className="muted">
            {note}
          </p>
        ))}
        {tool.homepage_url && (
          <p className="muted">
            <a href={tool.homepage_url} target="_blank" rel="noreferrer">
              {tool.homepage_url.replace(/^https?:\/\//, "")}
            </a>
          </p>
        )}
      </div>
      <div className="tool-card-actions">
        <button type="button" onClick={onCheckUpdates} disabled={anyBusy}>
          {checkingUpdates ? "Checking…" : "Check updates"}
        </button>
        <button type="button" onClick={onInstall} disabled={anyBusy}>
          {isBusy
            ? "Working…"
            : tool.update_available
              ? "Update"
              : tool.installed
                ? "Reinstall"
                : "Install"}
        </button>
        {tool.installed && tool.can_uninstall && (
          <button type="button" className="danger" onClick={onUninstall} disabled={anyBusy}>
            Uninstall
          </button>
        )}
      </div>
    </article>
  );
}

export const ToolsWorkspace = memo(function ToolsWorkspace({
  active = true,
  onGameModsChanged,
}: {
  active?: boolean;
  onGameModsChanged?: (gameId: string) => void;
}) {
  const [uiState, setUiState] = useState<ToolsWorkspaceState>("loading");
  const [status, setStatus] = useState<ToolsStatusResponse | null>(null);
  const [lsfgConfig, setLsfgConfig] = useState<LsfgVkConfig | null>(null);
  const [hdrConfig, setHdrConfig] = useState<AutoHdrVkConfig | null>(null);
  const [gameGroups, setGameGroups] = useState<GamePluginToolsGroup[]>([]);
  const [busy, setBusy] = useState<string | null>(null);
  const [checkingUpdates, setCheckingUpdates] = useState(false);
  const [checkingGameId, setCheckingGameId] = useState<string | null>(null);
  const [pluginNotice, setPluginNotice] = useState<string | null>(null);
  const [pluginWarnings, setPluginWarnings] = useState<string[]>([]);
  const [error, setError] = useState<string | null>(null);
  const [settingsOpen, setSettingsOpen] = useState<SettingsTool | null>(null);
  const lastLoadedAtRef = useRef<number>(0);
  const inFlightRef = useRef<Promise<void> | null>(null);
  const mountedRef = useRef(true);

  useEffect(() => {
    mountedRef.current = true;
    return () => {
      mountedRef.current = false;
    };
  }, []);

  const refresh = useCallback(async (force = true) => {
    if (
      !force &&
      lastLoadedAtRef.current > 0 &&
      Date.now() - lastLoadedAtRef.current < TOOLS_REFRESH_TTL_MS
    ) {
      return;
    }
    if (inFlightRef.current) return inFlightRef.current;
    const isCold = lastLoadedAtRef.current === 0;
    setError(null);
    if (isCold) setUiState("loading");
    const job = (async () => {
      try {
        const [statusRes, lsfgRes, hdrRes, groupsRes] = await Promise.allSettled([
          api.getToolsStatus(),
          api.getLsfgVkConfig(),
          api.getAutohdrVkConfig(),
          api.getAllGamePluginTools(),
        ]);
        if (!mountedRef.current) return;
        const s = statusRes.status === "fulfilled" ? statusRes.value : null;
        const groups = groupsRes.status === "fulfilled" ? groupsRes.value : [];
        if (!s && groupsRes.status === "rejected") {
          throw groupsRes.reason;
        }
        lastLoadedAtRef.current = Date.now();
        setStatus(s);
        setLsfgConfig(lsfgRes.status === "fulfilled" ? normalizeLsfgConfig(lsfgRes.value) : null);
        setHdrConfig(hdrRes.status === "fulfilled" ? normalizeHdrConfig(hdrRes.value) : null);
        setGameGroups(groups);
        setUiState("ready");
      } catch (e) {
        if (!mountedRef.current) return;
        setError(String(e));
        if (isCold) setUiState("error");
      } finally {
        inFlightRef.current = null;
      }
    })();
    inFlightRef.current = job;
    return job;
  }, []);

  useNavSettledEffect(
    active,
    lastLoadedAtRef.current === 0 ? 0 : 150,
    () => {
      void refresh(false);
    },
    [refresh],
  );

  async function checkUpdates() {
    setCheckingUpdates(true);
    setError(null);
    try {
      const updates = await api.checkToolUpdates();
      setStatus((prev) =>
        prev
          ? {
              ...prev,
              lsfg_vk: { ...prev.lsfg_vk, ...updates.lsfg_vk },
              autohdr_vk: { ...prev.autohdr_vk, ...updates.autohdr_vk },
            }
          : prev,
      );
    } catch (e) {
      setError(String(e));
    } finally {
      setCheckingUpdates(false);
    }
  }

  async function install(tool: SettingsTool) {
    setBusy(tool);
    setError(null);
    try {
      const s = await api.installTool(tool);
      setStatus(s);
      await refresh();
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(null);
    }
  }

  async function checkGameToolUpdates(gameId: string) {
    setCheckingGameId(gameId);
    setError(null);
    setPluginNotice(null);
    setPluginWarnings([]);
    try {
      const updated = await api.checkGamePluginToolUpdates(gameId);
      setGameGroups((prev) =>
        prev.map((g) => (g.game_id === gameId ? { ...g, tools: updated } : g)),
      );
      invalidateGameToolsCache(gameId);
    } catch (e) {
      setError(String(e));
    } finally {
      setCheckingGameId(null);
    }
  }

  async function installGamePluginTool(gameId: string, tool: PluginToolStatus) {
    const key = `${gameId}:${tool.id}`;
    setBusy(key);
    setError(null);
    setPluginNotice(null);
    setPluginWarnings([]);
    try {
      const res = await api.installGamePluginTool(gameId, tool.id);
      setPluginNotice(res.message);
      setPluginWarnings(res.warnings ?? []);
      invalidateGameToolsCache(gameId);
      await refresh(true);
      onGameModsChanged?.(gameId);
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(null);
    }
  }

  async function uninstallGamePluginTool(gameId: string, tool: PluginToolStatus) {
    if (!window.confirm(`Uninstall ${tool.name}?`)) {
      return;
    }
    const key = `${gameId}:${tool.id}`;
    setBusy(key);
    setError(null);
    setPluginNotice(null);
    setPluginWarnings([]);
    try {
      const res = await api.uninstallGamePluginTool(gameId, tool.id);
      setPluginNotice(res.message);
      setPluginWarnings(res.warnings ?? []);
      invalidateGameToolsCache(gameId);
      await refresh(true);
      onGameModsChanged?.(gameId);
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(null);
    }
  }

  if (uiState === "loading") {
    return <ToolsWorkspaceSkeleton />;
  }

  if (uiState === "error") {
    return (
      <section className="panel page-panel">
        <div className="page-chrome">
        <div className="panel-head">
          <h1>Tools</h1>
        </div>
        </div>
        <div className="page-scroll">
        <div className="detail-body">
          {error && <p className="error-banner">{error}</p>}
          <button type="button" onClick={() => void refresh()}>
            Retry
          </button>
        </div>
        </div>
      </section>
    );
  }

  const showLinuxVulkan = Boolean(status?.platform_linux);

  return (
    <section className="panel page-panel tools-workspace">
      <div className="page-chrome">
      <div className="panel-head page-head">
        <h1>Tools</h1>
        <p className="muted">
          {showLinuxVulkan
            ? "Manage game loaders, frameworks, and Linux Vulkan tools (lsfg-vk, AutoHDR-VK)."
            : "Manage mod loaders and frameworks for your managed games."}
        </p>
      </div>
      </div>
      <div className="page-scroll">
      {error && <p className="error-banner">{error}</p>}
      {pluginNotice && <p className="status-banner">{pluginNotice}</p>}
      {pluginWarnings.map((warning) => (
        <p key={warning} className="warn-banner">
          {warning}
        </p>
      ))}
      {showLinuxVulkan && status && (
        <div className="tools-grid">
          <ToolInstallCard
            label="lsfg-vk"
            status={status.lsfg_vk}
            repo={status.lsfg_vk_repo}
            onInstall={() => void install("lsfg_vk")}
            onCheckUpdates={() => void checkUpdates()}
            onOpenSettings={() => setSettingsOpen("lsfg_vk")}
            settingsDisabled={!lsfgConfig}
            busy={busy === "lsfg_vk"}
            checkingUpdates={checkingUpdates}
          />
          <ToolInstallCard
            label="AutoHDR-VK"
            status={status.autohdr_vk}
            repo={status.autohdr_vk_repo}
            onInstall={() => void install("autohdr_vk")}
            onCheckUpdates={() => void checkUpdates()}
            onOpenSettings={() => setSettingsOpen("autohdr_vk")}
            settingsDisabled={!hdrConfig}
            busy={busy === "autohdr_vk"}
            checkingUpdates={checkingUpdates}
          />
        </div>
      )}
      {gameGroups.length > 0 ? (
        <div className="game-plugin-tools-sections">
          {gameGroups.map((group) => (
            <section key={group.game_id} className="game-plugin-tools-group">
              <h2>{group.game_title}</h2>
              <div className="tools-grid">
                {group.tools.map((tool) => {
                  const key = `${group.game_id}:${tool.id}`;
                  const isToolBusy = busy === key;
                  const anyGroupBusy =
                    busy !== null || checkingGameId === group.game_id;
                  return (
                    <PluginToolCard
                      key={key}
                      tool={tool}
                      isBusy={isToolBusy}
                      anyBusy={anyGroupBusy}
                      checkingUpdates={checkingGameId === group.game_id}
                      onCheckUpdates={() => void checkGameToolUpdates(group.game_id)}
                      onInstall={() => void installGamePluginTool(group.game_id, tool)}
                      onUninstall={() => void uninstallGamePluginTool(group.game_id, tool)}
                    />
                  );
                })}
              </div>
            </section>
          ))}
        </div>
      ) : (
        !showLinuxVulkan && (
          <div className="detail-body">
            <p className="muted">
              No managed games with mod loaders or frameworks yet. Manage a game in Library to configure its tools here.
            </p>
          </div>
        )
      )}
      {settingsOpen === "lsfg_vk" && lsfgConfig && (
        <LsfgSettingsDialog
          initial={lsfgConfig}
          onClose={() => setSettingsOpen(null)}
          onSaved={setLsfgConfig}
        />
      )}
      {settingsOpen === "autohdr_vk" && hdrConfig && (
        <AutoHdrSettingsDialog
          initial={hdrConfig}
          onClose={() => setSettingsOpen(null)}
          onSaved={setHdrConfig}
        />
      )}
      </div>
    </section>
  );
});

export const GameToolsPanel = memo(function GameToolsPanel({
  game,
  entered = true,
  onModsChanged,
}: {
  game: ManagedGame;
  /** False while the tools view is still entering. The form waits, the fetch does not. */
  entered?: boolean;
  /** Called after a plugin tool install/uninstall changes the game's staged mods. */
  onModsChanged?: () => void;
}) {
  const cached = gameToolsCache.get(game.id) ?? null;
  const [data, setData] = useState<GameToolsResponse | null>(cached);
  const [overrides, setOverrides] = useState<GameToolOverrides>(
    cached?.overrides ?? defaultOverrides(),
  );
  const [busy, setBusy] = useState(false);
  const [pluginToolBusy, setPluginToolBusy] = useState<string | null>(null);
  const [checkingPluginUpdates, setCheckingPluginUpdates] = useState(false);
  const [pluginNotice, setPluginNotice] = useState<string | null>(null);
  const [pluginWarnings, setPluginWarnings] = useState<string[]>([]);
  const [error, setError] = useState<string | null>(null);
  const reqIdRef = useRef(0);

  const load = useCallback(
    async (force = false) => {
      if (!force) {
        const hit = gameToolsCache.get(game.id);
        if (hit) {
          setData(hit);
          setOverrides(hit.overrides ?? defaultOverrides());
          return;
        }
      }
      const reqId = ++reqIdRef.current;
      setError(null);
      try {
        const res = await api.getGameTools(game.id);
        if (reqId !== reqIdRef.current) return;
        gameToolsCache.set(game.id, res);
        setData(res);
        setOverrides(res.overrides ?? defaultOverrides());
      } catch (e) {
        if (reqId !== reqIdRef.current) return;
        setError(String(e));
      }
    },
    [game.id],
  );

  useEffect(() => {
    const hit = gameToolsCache.get(game.id) ?? null;
    setData(hit);
    setOverrides(hit?.overrides ?? defaultOverrides());
    if (!hit) {
      void load(false);
    }
  }, [game.id, load]);

  async function save(patch?: Partial<GameToolOverrides>) {
    const next = { ...overrides, ...patch };
    setOverrides(next);
    setBusy(true);
    setError(null);
    try {
      const res = await api.setGameTools(game.id, next);
      gameToolsCache.set(game.id, res);
      setData(res);
      setOverrides(res.overrides ?? defaultOverrides());
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  }

  function toggleTool(tool: "lsfg_vk" | "autohdr_vk", enabled: boolean) {
    void save({
      [tool]: { ...(overrides[tool] ?? defaultToolState()), enabled },
    } as Partial<GameToolOverrides>);
  }

  function toggleGlobal(tool: "lsfg_vk" | "autohdr_vk", useGlobal: boolean) {
    void save({
      [tool]: { ...(overrides[tool] ?? defaultToolState()), use_global_settings: useGlobal },
    } as Partial<GameToolOverrides>);
  }

  async function checkPluginToolUpdates() {
    setCheckingPluginUpdates(true);
    setError(null);
    setPluginNotice(null);
    setPluginWarnings([]);
    try {
      const updated = await api.checkGamePluginToolUpdates(game.id);
      setData((prev) => {
        if (!prev) return prev;
        const next = { ...prev, plugin_tools: updated };
        gameToolsCache.set(game.id, next);
        return next;
      });
    } catch (e) {
      setError(String(e));
    } finally {
      setCheckingPluginUpdates(false);
    }
  }

  async function installPluginTool(tool: PluginToolStatus) {
    setPluginToolBusy(tool.id);
    setError(null);
    setPluginNotice(null);
    setPluginWarnings([]);
    try {
      const res = await api.installGamePluginTool(game.id, tool.id);
      setPluginNotice(res.message);
      setPluginWarnings(res.warnings ?? []);
      await load(true);
      onModsChanged?.();
    } catch (e) {
      setError(String(e));
    } finally {
      setPluginToolBusy(null);
    }
  }

  async function uninstallPluginTool(tool: PluginToolStatus) {
    if (!window.confirm(`Uninstall ${tool.name}?`)) {
      return;
    }
    setPluginToolBusy(tool.id);
    setError(null);
    setPluginNotice(null);
    setPluginWarnings([]);
    try {
      const res = await api.uninstallGamePluginTool(game.id, tool.id);
      setPluginNotice(res.message);
      setPluginWarnings(res.warnings ?? []);
      await load(true);
      onModsChanged?.();
    } catch (e) {
      setError(String(e));
    } finally {
      setPluginToolBusy(null);
    }
  }

  if (!data && error) {
    return (
      <div className="detail-body game-tools">
        <p className="error-banner">{error}</p>
      </div>
    );
  }
  if (!entered || !data) {
    return <ToolsSkeleton />;
  }

  const pluginTools = data.plugin_tools ?? [];
  const showLinuxTools = data.platform_linux !== false;

  return (
    <div className="detail-body game-tools results-fill">
      {error && <p className="error-banner">{error}</p>}
      {pluginNotice && <p className="status-banner">{pluginNotice}</p>}
      {pluginWarnings.map((warning) => (
        <p key={warning} className="warn-banner">
          {warning}
        </p>
      ))}

      {pluginTools.length > 0 &&
        pluginTools.map((tool) => (
          <PluginToolCard
            key={tool.id}
            tool={tool}
            isBusy={pluginToolBusy === tool.id}
            anyBusy={pluginToolBusy !== null || checkingPluginUpdates}
            checkingUpdates={checkingPluginUpdates}
            onCheckUpdates={() => void checkPluginToolUpdates()}
            onInstall={() => void installPluginTool(tool)}
            onUninstall={() => void uninstallPluginTool(tool)}
          />
        ))}

      {showLinuxTools && (
        <>
          <div className="panel">
            <h3>Executables</h3>
            <p className="muted">Matched against lsfg-vk profiles and AutoHDR-VK per-exe overrides.</p>
            <ul>
              {(data?.executables ?? []).map((exe) => (
                <li key={exe}>{exe}</li>
              ))}
              {(data?.executables ?? []).length === 0 && (
                <li className="muted">No .exe files detected</li>
              )}
            </ul>
            {data?.steam_app_id && (
              <p className="muted">Steam App ID: {data.steam_app_id}</p>
            )}
            {data?.launch_options && (
              <p className="muted launch-options-preview">Launch options: {data.launch_options}</p>
            )}
            <button type="button" onClick={() => void load(true)} disabled={busy}>
              Refresh detection
            </button>
            <button
              type="button"
              onClick={() => void api.syncGameTools(game.id).then(() => load(true))}
              disabled={busy}
            >
              Re-sync Steam launch options
            </button>
          </div>

          <div className="panel tool-toggle-panel">
            <h3>lsfg-vk</h3>
            <label className="checkbox">
              <input
                type="checkbox"
                checked={overrides.lsfg_vk?.enabled ?? false}
                onChange={(e) => toggleTool("lsfg_vk", e.target.checked)}
                disabled={busy}
              />
              Enable for this game
            </label>
            <label className="checkbox">
              <input
                type="checkbox"
                checked={overrides.lsfg_vk?.use_global_settings ?? true}
                onChange={(e) => toggleGlobal("lsfg_vk", e.target.checked)}
                disabled={busy || !overrides.lsfg_vk?.enabled}
              />
              Use global settings
            </label>
          </div>

          <div className="panel tool-toggle-panel">
            <h3>AutoHDR-VK</h3>
            <label className="checkbox">
              <input
                type="checkbox"
                checked={overrides.autohdr_vk?.enabled ?? false}
                onChange={(e) => toggleTool("autohdr_vk", e.target.checked)}
                disabled={busy}
              />
              Enable for this game
            </label>
            <label className="checkbox">
              <input
                type="checkbox"
                checked={overrides.autohdr_vk?.use_global_settings ?? true}
                onChange={(e) => toggleGlobal("autohdr_vk", e.target.checked)}
                disabled={busy || !overrides.autohdr_vk?.enabled}
              />
              Use global settings
            </label>
          </div>
        </>
      )}
    </div>
  );
});
