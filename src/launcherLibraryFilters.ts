import type { LibraryGame, LibrarySection, LibrarySource } from "./types";

export type PlayStatusFilter = "all" | "played" | "unplayed" | "recent";
export type PlatformFilter = "all" | "windows" | "linux" | "macos";
export type SteamDeckFilter = "all" | "verified" | "playable_plus";
export type SizeBucketFilter =
  | "all"
  | "under_5gb"
  | "under_20gb"
  | "under_50gb"
  | "fits_disk";

export type LibrarySortKey =
  | "recommended"
  | "title"
  | "last_played"
  | "playtime"
  | "release_year"
  | "install_size"
  | "review_score";

export type SortDirection = "asc" | "desc";
export type LibraryViewMode = "grid" | "list";
export type LibraryGroupBy = "launcher" | "unified" | "collection";

export type LibraryFilterState = {
  query: string;
  sources: LibrarySource[];
  supportedOnly: boolean;
  favoritesOnly: boolean;
  hasSavedCollectionsOnly: boolean;
  playStatus: PlayStatusFilter;
  platform: PlatformFilter;
  steamDeck: SteamDeckFilter;
  collection: string;
  genres: string[];
  features: string[];
  sizeBucket: SizeBucketFilter;
  showHidden: boolean;
};

export const DEFAULT_LIBRARY_FILTERS: LibraryFilterState = {
  query: "",
  sources: [],
  supportedOnly: false,
  favoritesOnly: false,
  hasSavedCollectionsOnly: false,
  playStatus: "all",
  platform: "all",
  steamDeck: "all",
  collection: "",
  genres: [],
  features: [],
  sizeBucket: "all",
  showHidden: false,
};

export const LIBRARY_SORT_OPTIONS: {
  value: LibrarySortKey;
  label: string;
  defaultDir: SortDirection;
}[] = [
  { value: "recommended", label: "Recommended", defaultDir: "desc" },
  { value: "title", label: "Title", defaultDir: "asc" },
  { value: "last_played", label: "Recently Played", defaultDir: "desc" },
  { value: "playtime", label: "Playtime", defaultDir: "desc" },
  { value: "release_year", label: "Release Year", defaultDir: "desc" },
  { value: "install_size", label: "Install Size", defaultDir: "asc" },
  { value: "review_score", label: "Steam Rating", defaultDir: "desc" },
];

export const FEATURE_LABELS: Record<string, string> = {
  singleplayer: "Single-player",
  multiplayer: "Multi-player",
  coop: "Co-op",
  controller_full: "Full Controller",
  controller_partial: "Partial Controller",
  cloud_saves: "Cloud Saves",
  workshop: "Steam Workshop",
  achievements: "Achievements",
  vr: "VR",
  remote_play: "Remote Play",
};

const GB = 1024 * 1024 * 1024;
const RECENT_DAYS_SECS = 30 * 24 * 60 * 60;

export type LibraryFacets = {
  sources: { source: LibrarySource; label: string; count: number }[];
  genres: { value: string; count: number }[];
  features: { value: string; label: string; count: number }[];
  collections: { value: string; count: number }[];
  platforms: PlatformFilter[];
  favoriteCount: number;
  supportedCount: number;
  savedCollectionsCount: number;
  unplayedCount: number;
  hiddenCount: number;
  hasSteamDeckData: boolean;
  hasSizeData: boolean;
  hasDiskSpaceData: boolean;
  hasReviewData: boolean;
};

export function extractLibraryFacets(
  sections: LibrarySection[],
  savedCollectionCounts: Record<string, number> = {},
): LibraryFacets {
  const genreCounts = new Map<string, number>();
  const featureCounts = new Map<string, number>();
  const collectionCounts = new Map<string, number>();
  const platformSet = new Set<PlatformFilter>();

  let favoriteCount = 0;
  let supportedCount = 0;
  let savedCollectionsCount = 0;
  let unplayedCount = 0;
  let hiddenCount = 0;
  let hasSteamDeckData = false;
  let hasSizeData = false;
  let hasDiskSpaceData = false;
  let hasReviewData = false;

  const sources = sections.map((sec) => {
    if (sec.free_disk_bytes != null && sec.free_disk_bytes > 0) {
      hasDiskSpaceData = true;
    }
    let visibleCount = 0;
    for (const g of sec.games) {
      if (g.is_hidden) {
        hiddenCount += 1;
        continue;
      }
      visibleCount += 1;
      if (g.is_favorite) favoriteCount += 1;
      if (g.supported) supportedCount += 1;
      if ((savedCollectionCounts[g.id] ?? 0) > 0) savedCollectionsCount += 1;
      if (!g.playtime_minutes || g.playtime_minutes <= 0) unplayedCount += 1;
      if (g.steam_deck) hasSteamDeckData = true;
      if (g.install_size_bytes != null && g.install_size_bytes > 0) hasSizeData = true;
      if (g.review_percentage != null) hasReviewData = true;

      for (const p of g.platforms) {
        const lower = p.toLowerCase();
        if (lower === "windows" || lower === "linux" || lower === "macos") {
          platformSet.add(lower);
        }
      }
      for (const genre of g.genres ?? []) {
        genreCounts.set(genre, (genreCounts.get(genre) ?? 0) + 1);
      }
      for (const feat of g.features ?? []) {
        featureCounts.set(feat, (featureCounts.get(feat) ?? 0) + 1);
      }
      for (const col of g.collections ?? []) {
        collectionCounts.set(col, (collectionCounts.get(col) ?? 0) + 1);
      }
    }
    return { source: sec.source, label: sec.label, count: visibleCount };
  });

  const genres = Array.from(genreCounts.entries())
    .map(([value, count]) => ({ value, count }))
    .sort((a, b) => b.count - a.count || a.value.localeCompare(b.value));

  const features = Array.from(featureCounts.entries())
    .map(([value, count]) => ({
      value,
      label: FEATURE_LABELS[value] ?? value,
      count,
    }))
    .sort((a, b) => b.count - a.count || a.label.localeCompare(b.label));

  const collections = Array.from(collectionCounts.entries())
    .map(([value, count]) => ({ value, count }))
    .sort((a, b) => a.value.localeCompare(b.value));

  const platformOrder: PlatformFilter[] = ["windows", "linux", "macos"];
  const platforms = platformOrder.filter((p) => platformSet.has(p));

  return {
    sources,
    genres,
    features,
    collections,
    platforms,
    favoriteCount,
    supportedCount,
    savedCollectionsCount,
    unplayedCount,
    hiddenCount,
    hasSteamDeckData,
    hasSizeData,
    hasDiskSpaceData,
    hasReviewData,
  };
}

export function countAdvancedFilters(filters: LibraryFilterState): number {
  let count = 0;
  if (filters.sources.length > 0) count += 1;
  if (filters.playStatus !== "all") count += 1;
  if (filters.platform !== "all") count += 1;
  if (filters.steamDeck !== "all") count += 1;
  if (filters.collection) count += 1;
  if (filters.genres.length > 0) count += filters.genres.length;
  if (filters.features.length > 0) count += filters.features.length;
  if (filters.sizeBucket !== "all") count += 1;
  if (filters.showHidden) count += 1;
  return count;
}

export function hasActiveFilters(filters: LibraryFilterState): boolean {
  return Boolean(
    filters.query.trim() ||
      filters.supportedOnly ||
      filters.favoritesOnly ||
      filters.hasSavedCollectionsOnly ||
      countAdvancedFilters(filters) > 0,
  );
}

export function filterLibraryGames(
  games: LibraryGame[],
  filters: LibraryFilterState,
  freeDiskBySource: Partial<Record<LibrarySource, number | null>> = {},
  savedCollectionCounts: Record<string, number> = {},
  nowUnixSecs: number = Math.floor(Date.now() / 1000),
): LibraryGame[] {
  const q = filters.query.trim().toLowerCase();
  const recentCutoff = nowUnixSecs - RECENT_DAYS_SECS;

  return games.filter((g) => {
    if (!filters.showHidden && g.is_hidden) return false;
    if (filters.sources.length > 0 && !filters.sources.includes(g.source)) return false;
    if (filters.supportedOnly && !g.supported) return false;
    if (filters.favoritesOnly && !g.is_favorite) return false;
    if (filters.hasSavedCollectionsOnly && (savedCollectionCounts[g.id] ?? 0) <= 0) {
      return false;
    }

    if (filters.playStatus !== "all") {
      const mins = g.playtime_minutes ?? 0;
      if (filters.playStatus === "played" && mins <= 0) return false;
      if (filters.playStatus === "unplayed" && mins > 0) return false;
      if (
        filters.playStatus === "recent" &&
        (!g.last_played || g.last_played < recentCutoff)
      ) {
        return false;
      }
    }

    if (filters.platform !== "all") {
      const hasPlat = g.platforms.some((p) => p.toLowerCase() === filters.platform);
      if (!hasPlat) return false;
    }

    if (filters.steamDeck !== "all") {
      const deck = g.steam_deck?.toLowerCase();
      if (filters.steamDeck === "verified" && deck !== "verified") return false;
      if (
        filters.steamDeck === "playable_plus" &&
        deck !== "verified" &&
        deck !== "playable"
      ) {
        return false;
      }
    }

    if (filters.collection) {
      if (!(g.collections ?? []).includes(filters.collection)) return false;
    }

    if (filters.genres.length > 0) {
      const gameGenres = g.genres ?? [];
      if (!filters.genres.every((req) => gameGenres.includes(req))) return false;
    }

    if (filters.features.length > 0) {
      const gameFeatures = g.features ?? [];
      if (!filters.features.every((req) => gameFeatures.includes(req))) return false;
    }

    if (filters.sizeBucket !== "all") {
      const sz = g.install_size_bytes;
      if (sz == null || sz <= 0) return false;
      if (filters.sizeBucket === "under_5gb" && sz > 5 * GB) return false;
      if (filters.sizeBucket === "under_20gb" && sz > 20 * GB) return false;
      if (filters.sizeBucket === "under_50gb" && sz > 50 * GB) return false;
      if (filters.sizeBucket === "fits_disk") {
        const free = freeDiskBySource[g.source];
        if (free == null || sz > free) return false;
      }
    }

    if (q) {
      const haystack = [
        g.title,
        g.developer ?? "",
        g.launcher,
        ...(g.genres ?? []),
        ...(g.collections ?? []),
      ]
        .join(" ")
        .toLowerCase();
      if (!haystack.includes(q)) return false;
    }

    return true;
  });
}

export function sortLibraryGames(
  games: LibraryGame[],
  sortKey: LibrarySortKey,
  direction: SortDirection,
): LibraryGame[] {
  const dir = direction === "asc" ? 1 : -1;
  const copy = [...games];
  copy.sort((a, b) => {
    if (sortKey === "recommended") {
      const favDiff = Number(Boolean(b.is_favorite)) - Number(Boolean(a.is_favorite));
      if (favDiff !== 0) return favDiff * (direction === "desc" ? 1 : -1);
      const supDiff = Number(b.supported) - Number(a.supported);
      if (supDiff !== 0) return supDiff * (direction === "desc" ? 1 : -1);
      return a.title.localeCompare(b.title, undefined, { sensitivity: "base" });
    }
    if (sortKey === "title") {
      return a.title.localeCompare(b.title, undefined, { sensitivity: "base" }) * dir;
    }
    const numCompare = (av: number | null | undefined, bv: number | null | undefined): number => {
      const aHas = av != null && av > 0;
      const bHas = bv != null && bv > 0;
      if (!aHas && !bHas) {
        return a.title.localeCompare(b.title, undefined, { sensitivity: "base" });
      }
      if (!aHas) return 1; // always keep missing values at the bottom
      if (!bHas) return -1;
      if (av === bv) {
        return a.title.localeCompare(b.title, undefined, { sensitivity: "base" });
      }
      return ((av as number) - (bv as number)) * dir;
    };
    switch (sortKey) {
      case "last_played":
        return numCompare(a.last_played, b.last_played);
      case "playtime":
        return numCompare(a.playtime_minutes, b.playtime_minutes);
      case "release_year":
        return numCompare(a.release_year, b.release_year);
      case "install_size":
        return numCompare(a.install_size_bytes, b.install_size_bytes);
      case "review_score":
        return numCompare(a.review_percentage, b.review_percentage);
    }
  });
  return copy;
}

export function groupGamesByCollection(
  games: LibraryGame[],
): { key: string; label: string; games: LibraryGame[] }[] {
  const map = new Map<string, LibraryGame[]>();
  const uncategorized: LibraryGame[] = [];

  for (const g of games) {
    const cols = g.collections ?? [];
    if (cols.length === 0) {
      uncategorized.push(g);
    } else {
      for (const col of cols) {
        const list = map.get(col) ?? [];
        list.push(g);
        map.set(col, list);
      }
    }
  }

  const groups = Array.from(map.entries())
    .sort(([a], [b]) => a.localeCompare(b))
    .map(([name, items]) => ({
      key: `col:${name}`,
      label: name,
      games: items,
    }));

  if (uncategorized.length > 0) {
    groups.push({
      key: "col:__uncategorized__",
      label: "Uncategorized",
      games: uncategorized,
    });
  }
  return groups;
}

export function pickRandomLibraryGame(
  games: LibraryGame[],
  rng: () => number = Math.random,
): LibraryGame | null {
  if (games.length === 0) return null;
  const idx = Math.min(games.length - 1, Math.floor(rng() * games.length));
  return games[idx] ?? null;
}

export function formatPlaytime(minutes: number | null | undefined): string {
  if (minutes == null || minutes <= 0) return "Unplayed";
  if (minutes < 60) return `${minutes}m`;
  const hours = minutes / 60;
  return hours >= 100 ? `${Math.round(hours)}h` : `${hours.toFixed(1)}h`;
}

export function formatLastPlayed(
  unixSecs: number | null | undefined,
  nowUnixSecs: number = Math.floor(Date.now() / 1000),
): string {
  if (unixSecs == null || unixSecs <= 0) return "Never";
  const diff = Math.max(0, nowUnixSecs - unixSecs);
  const days = Math.floor(diff / 86400);
  if (days === 0) return "Today";
  if (days === 1) return "Yesterday";
  if (days < 30) return `${days}d ago`;
  const months = Math.floor(days / 30);
  if (months < 12) return `${months}mo ago`;
  const years = Math.floor(days / 365);
  return `${years}y ago`;
}

export function formatBytesCompact(bytes: number | null | undefined): string {
  if (bytes == null || bytes <= 0) return "—";
  const units = ["B", "KB", "MB", "GB", "TB"];
  let value = bytes;
  let idx = 0;
  while (value >= 1024 && idx < units.length - 1) {
    value /= 1024;
    idx += 1;
  }
  return `${value.toFixed(value >= 100 ? 0 : 1)} ${units[idx]}`;
}
