import type { SavedCollectionGameGroup } from "./savedCollectionGroups";
import type {
  CatalogCoverHit,
  CatalogCoverRequest,
  CatalogSuggestion,
  DetectedGame,
  GamePluginInfo,
  ManagedGame,
} from "./types";

export const COLLECTION_COVER_PREFIX = "collection:";

export function isDeferredIconPath(path: string): boolean {
  const parts = path.replace(/\\/g, "/").split("/");
  const file = parts[parts.length - 1]?.toLowerCase() ?? "";
  const parent = parts[parts.length - 2]?.toLowerCase() ?? "";
  return parent === "icons" || file.includes("_icon.");
}

export function needsCatalogPoster(
  coverPath?: string | null,
  coverUrl?: string | null,
  iconPath?: string | null,
): boolean {
  if (coverUrl) return false;
  if (!coverPath) return true;
  if (iconPath && coverPath === iconPath) return true;
  return isDeferredIconPath(coverPath);
}

function firstDomain(
  ...values: (string | null | undefined)[]
): string | null {
  for (const value of values) {
    if (value && value.trim()) return value;
  }
  return null;
}

function firstPositiveId(
  ...values: (number | null | undefined)[]
): number | null {
  for (const value of values) {
    if (value != null && value > 0) return value;
  }
  return null;
}

export type ResolvedCatalogCover =
  | string
  | {
      coverPath?: string | null;
      coverUrl?: string | null;
    };

/** Re-apply resolved catalog posters onto detected games that still lack a real local cover. */
export function applyCatalogCovers(
  games: DetectedGame[],
  resolved: ReadonlyMap<string, ResolvedCatalogCover>,
): DetectedGame[] {
  if (resolved.size === 0) return games;
  let changed = false;
  const next = games.map((game) => {
    const entry = resolved.get(game.id);
    if (!entry) return game;
    if (!needsCatalogPoster(game.cover_path, game.cover_url, game.icon_path)) {
      return game;
    }
    const resolvedPath = typeof entry === "string" ? null : entry.coverPath ?? null;
    const resolvedUrl = typeof entry === "string" ? entry : entry.coverUrl ?? null;
    if (resolvedPath) {
      if (game.cover_path === resolvedPath && (game.cover_url ?? null) === null) {
        return game;
      }
      changed = true;
      return {
        ...game,
        cover_path: resolvedPath,
        cover_url: null,
      };
    }
    if (!resolvedUrl) return game;
    const dropLocal =
      !game.cover_path ||
      game.cover_path === game.icon_path ||
      isDeferredIconPath(game.cover_path);
    const cover_path = dropLocal ? null : game.cover_path ?? null;
    if (game.cover_url === resolvedUrl && (game.cover_path ?? null) === cover_path) {
      return game;
    }
    changed = true;
    return {
      ...game,
      cover_url: resolvedUrl,
      cover_path,
    };
  });
  return changed ? next : games;
}

/** Games that still need a poster and have a stored or suggested catalog id. */
export function catalogCoverRequests(
  detected: DetectedGame[],
  managed: ManagedGame[],
  suggestions?: Record<string, CatalogSuggestion | null | undefined>,
): CatalogCoverRequest[] {
  const requests: CatalogCoverRequest[] = [];
  const seen = new Set<string>();
  for (const game of detected) {
    const managedMatch = managed.find((item) => item.id === game.id);
    const suggestion = suggestions?.[game.id];
    const domain = firstDomain(
      game.nexus_domain,
      managedMatch?.nexus_domain,
      suggestion?.nexus_domain,
    );
    const modio = firstPositiveId(
      managedMatch?.modio_game_id,
      suggestion?.modio_game_id,
    );
    const steamAppId = firstPositiveId(
      managedMatch?.steam_workshop_app_id,
      suggestion?.steam_workshop_app_id,
    );
    const raftmodding = Boolean(
      managedMatch?.raftmodding_enabled ||
        suggestion?.raftmodding_enabled ||
        game.plugin_id === "raft",
    );
    const coverPath =
      game.cover_path ||
      (managedMatch && !game.cover_url ? managedMatch.cover_path : null);
    const coverUrl = game.cover_url || managedMatch?.cover_url || null;
    if (!needsCatalogPoster(coverPath, coverUrl, game.icon_path)) continue;
    if (!domain && modio == null && steamAppId == null && !raftmodding) continue;
    seen.add(game.id);
    requests.push({
      id: game.id,
      nexus_domain: domain,
      modio_game_id: modio,
      steam_workshop_app_id: steamAppId,
      raftmodding_enabled: raftmodding,
      icon_path: game.icon_path ?? null,
    });
  }
  for (const game of managed) {
    if (seen.has(game.id)) continue;
    const suggestion = suggestions?.[game.id];
    const domain = firstDomain(game.nexus_domain, suggestion?.nexus_domain);
    const modio = firstPositiveId(game.modio_game_id, suggestion?.modio_game_id);
    const steamAppId = firstPositiveId(
      game.steam_workshop_app_id,
      suggestion?.steam_workshop_app_id,
    );
    const raftmodding = Boolean(
      game.raftmodding_enabled ||
        suggestion?.raftmodding_enabled ||
        game.plugin_id === "raft",
    );
    if (!needsCatalogPoster(game.cover_path, game.cover_url, null)) continue;
    if (!domain && modio == null && steamAppId == null && !raftmodding) continue;
    requests.push({
      id: game.id,
      nexus_domain: domain,
      modio_game_id: modio,
      steam_workshop_app_id: steamAppId,
      raftmodding_enabled: raftmodding,
      icon_path: null,
    });
  }
  return requests;
}

/** Collection game groups that still need a poster and have a stored or plugin catalog id. */
export function collectionCatalogCoverRequests(
  groups: SavedCollectionGameGroup[],
  plugins: GamePluginInfo[],
  detected: DetectedGame[] = [],
): CatalogCoverRequest[] {
  const iconPaths = new Set(
    detected.map((d) => d.icon_path).filter((p): p is string => Boolean(p)),
  );
  const requests: CatalogCoverRequest[] = [];
  for (const group of groups) {
    const cover = group.coverPath;
    if (cover) {
      if (/^https?:\/\//i.test(cover)) continue;
      if (!isDeferredIconPath(cover) && !iconPaths.has(cover)) continue;
    }
    const pluginDomain = group.collections
      .map((entry) =>
        plugins.find((p) => p.id && p.id === entry.game.plugin_id)?.nexus_domain,
      )
      .find((d) => Boolean(d && d.trim()));
    const domain = firstDomain(
      ...group.collections.map((c) => c.game.nexus_domain),
      pluginDomain,
    );
    const modio = firstPositiveId(
      ...group.collections.map((c) => c.game.modio_game_id),
    );
    const steamAppId = firstPositiveId(
      ...group.collections.map((c) => c.game.steam_workshop_app_id),
    );
    const raftmodding = group.collections.some(
      (c) => Boolean(c.game.raftmodding_enabled) || c.game.plugin_id === "raft",
    );
    if (!domain && modio == null && steamAppId == null && !raftmodding) continue;
    requests.push({
      id: `${COLLECTION_COVER_PREFIX}${group.key}`,
      nexus_domain: domain,
      modio_game_id: modio,
      steam_workshop_app_id: steamAppId,
      raftmodding_enabled: raftmodding,
      icon_path: null,
    });
  }
  return requests;
}

export function catalogCoverRequestKey(req: CatalogCoverRequest): string {
  return `${req.id}:${req.nexus_domain ?? ""}:${req.modio_game_id ?? ""}:${req.steam_workshop_app_id ?? ""}:${req.raftmodding_enabled ? "1" : ""}`;
}

export function mergeCollectionCatalogCovers(
  prev: Record<string, string>,
  hits: CatalogCoverHit[],
): Record<string, string> {
  if (hits.length === 0) return prev;
  let changed = false;
  const next = { ...prev };
  for (const hit of hits) {
    const groupKey = hit.id.startsWith(COLLECTION_COVER_PREFIX)
      ? hit.id.slice(COLLECTION_COVER_PREFIX.length)
      : hit.id;
    const cover = hit.cover_path || hit.cover_url;
    if (cover && next[groupKey] !== cover) {
      next[groupKey] = cover;
      changed = true;
    }
  }
  return changed ? next : prev;
}

export function mergeCollectionCatalogTitles(
  prev: Record<string, string>,
  hits: CatalogCoverHit[],
): Record<string, string> {
  if (hits.length === 0) return prev;
  let changed = false;
  const next = { ...prev };
  for (const hit of hits) {
    const title = hit.title?.trim();
    if (!title) continue;
    const groupKey = hit.id.startsWith(COLLECTION_COVER_PREFIX)
      ? hit.id.slice(COLLECTION_COVER_PREFIX.length)
      : hit.id;
    if (next[groupKey] !== title) {
      next[groupKey] = title;
      changed = true;
    }
  }
  return changed ? next : prev;
}
