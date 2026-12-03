import { useCallback, useEffect, useMemo, useRef, useState, type RefObject } from "react";
import { FontAwesomeIcon } from "@fortawesome/react-fontawesome";
import {
  faArrowDownShortWide,
  faArrowUpWideShort,
  faCheck,
  faChevronDown,
  faChevronRight,
  faDice,
  faEyeSlash,
  faFilter,
  faGrip,
  faLayerGroup,
  faList,
  faRotate,
  faStar,
  faXmark,
} from "@fortawesome/free-solid-svg-icons";
import { BrowseVirtualGrid, BrowseVirtualList } from "./BrowseResults";
import { MediaCard } from "./MediaCard";
import { Collapse } from "./motion";
import {
  countAdvancedFilters,
  DEFAULT_LIBRARY_FILTERS,
  extractLibraryFacets,
  FEATURE_LABELS,
  filterLibraryGames,
  formatBytesCompact,
  formatLastPlayed,
  formatPlaytime,
  groupGamesByCollection,
  hasActiveFilters,
  LIBRARY_SORT_OPTIONS,
  pickRandomLibraryGame,
  sortLibraryGames,
  type LibraryFilterState,
  type LibraryGroupBy,
  type LibrarySortKey,
  type LibraryViewMode,
  type PlatformFilter,
  type PlayStatusFilter,
  type SizeBucketFilter,
  type SortDirection,
  type SteamDeckFilter,
} from "./launcherLibraryFilters";
import type {
  LauncherInstallProgress,
  LibraryGame,
  LibrarySection,
  LibrarySource,
} from "./types";

const EXPANDED_STORAGE_KEY = "emm.librarySections.expanded";
const PREFS_STORAGE_KEY = "emm.librarySections.prefs";

type StoredLibraryPrefs = {
  viewMode: LibraryViewMode;
  groupBy: LibraryGroupBy;
  sortKey: LibrarySortKey;
  sortDir: SortDirection;
};

const DEFAULT_PREFS: StoredLibraryPrefs = {
  viewMode: "grid",
  groupBy: "launcher",
  sortKey: "recommended",
  sortDir: "desc",
};

function loadExpandedSources(): Record<string, boolean> {
  try {
    const raw = localStorage.getItem(EXPANDED_STORAGE_KEY);
    if (!raw) return {};
    const parsed = JSON.parse(raw);
    if (parsed && typeof parsed === "object") return parsed as Record<string, boolean>;
  } catch {
    // ignore storage errors
  }
  return {};
}

function saveExpandedSources(map: Record<string, boolean>) {
  try {
    localStorage.setItem(EXPANDED_STORAGE_KEY, JSON.stringify(map));
  } catch {
    // ignore storage errors
  }
}

function loadPrefs(): StoredLibraryPrefs {
  try {
    const raw = localStorage.getItem(PREFS_STORAGE_KEY);
    if (!raw) return DEFAULT_PREFS;
    const parsed = JSON.parse(raw);
    if (parsed && typeof parsed === "object") {
      return {
        viewMode: parsed.viewMode === "list" ? "list" : "grid",
        groupBy:
          parsed.groupBy === "unified" || parsed.groupBy === "collection"
            ? parsed.groupBy
            : "launcher",
        sortKey: LIBRARY_SORT_OPTIONS.some((o) => o.value === parsed.sortKey)
          ? (parsed.sortKey as LibrarySortKey)
          : "recommended",
        sortDir: parsed.sortDir === "asc" ? "asc" : "desc",
      };
    }
  } catch {
    // ignore storage errors
  }
  return DEFAULT_PREFS;
}

function savePrefs(prefs: StoredLibraryPrefs) {
  try {
    localStorage.setItem(PREFS_STORAGE_KEY, JSON.stringify(prefs));
  } catch {
    // ignore storage errors
  }
}

function LibraryDropdown<T extends string>({
  ariaLabel,
  prefix,
  value,
  options,
  onChange,
  variant = "pill",
}: {
  ariaLabel: string;
  prefix?: string;
  value: T;
  options: { value: T; label: string }[];
  onChange: (next: T) => void;
  variant?: "pill" | "field";
}) {
  const [open, setOpen] = useState(false);
  const rootRef = useRef<HTMLDivElement | null>(null);

  useEffect(() => {
    if (!open) return;
    const onPointerDown = (e: PointerEvent) => {
      if (!rootRef.current?.contains(e.target as Node)) {
        setOpen(false);
      }
    };
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        setOpen(false);
      }
    };
    document.addEventListener("pointerdown", onPointerDown);
    document.addEventListener("keydown", onKeyDown);
    return () => {
      document.removeEventListener("pointerdown", onPointerDown);
      document.removeEventListener("keydown", onKeyDown);
    };
  }, [open]);

  const activeOption = options.find((o) => o.value === value) ?? options[0];

  return (
    <div
      ref={rootRef}
      className={
        variant === "field"
          ? "library-dropdown library-dropdown-field"
          : "library-dropdown"
      }
      data-open={open ? "true" : "false"}
    >
      <button
        type="button"
        className="library-dropdown-trigger"
        aria-label={ariaLabel}
        aria-haspopup="listbox"
        aria-expanded={open}
        onClick={() => setOpen((prev) => !prev)}
      >
        <span className="library-dropdown-label">
          {prefix ? `${prefix}${activeOption?.label ?? ""}` : (activeOption?.label ?? "")}
        </span>
        <FontAwesomeIcon
          icon={faChevronDown}
          className="library-dropdown-chevron"
          aria-hidden="true"
        />
      </button>
      {open && (
        <div className="library-dropdown-popup" role="listbox" aria-label={ariaLabel}>
          {options.map((opt) => {
            const selected = opt.value === value;
            return (
              <button
                key={opt.value}
                type="button"
                role="option"
                aria-selected={selected}
                className={
                  selected
                    ? "library-dropdown-option is-selected"
                    : "library-dropdown-option"
                }
                onClick={() => {
                  onChange(opt.value);
                  setOpen(false);
                }}
              >
                <span>{opt.label}</span>
                {selected && (
                  <FontAwesomeIcon
                    icon={faCheck}
                    className="library-dropdown-check"
                    aria-hidden="true"
                  />
                )}
              </button>
            );
          })}
        </div>
      )}
    </div>
  );
}

export type LauncherLibrariesSectionProps = {
  sections: LibrarySection[];
  loading: boolean;
  active: boolean;
  scrollRef: RefObject<HTMLElement | null>;
  installsByGameId: Record<string, LauncherInstallProgress>;
  savedCollectionCounts?: Record<string, number>;
  resolveCoverSrc: (game: LibraryGame) => string | null;
  onSelectGame: (game: LibraryGame) => void;
  onCoverExhausted?: (game: LibraryGame) => void;
  onRefresh: (refreshRemote?: boolean) => void;
  onOpenSettings: () => void;
  onToggleFavorite?: (game: LibraryGame, next: boolean) => void;
  onToggleHidden?: (game: LibraryGame, next: boolean) => void;
  onCancelInstall?: (jobId: string) => void;
};

export function LauncherLibrariesSection({
  sections,
  loading,
  active,
  scrollRef,
  installsByGameId,
  savedCollectionCounts = {},
  resolveCoverSrc,
  onSelectGame,
  onCoverExhausted,
  onRefresh,
  onOpenSettings,
  onToggleFavorite,
  onCancelInstall,
}: LauncherLibrariesSectionProps) {
  const [filtersOpen, setFiltersOpen] = useState(false);
  const [filters, setFilters] = useState<LibraryFilterState>(DEFAULT_LIBRARY_FILTERS);
  const [prefs, setPrefs] = useState<StoredLibraryPrefs>(loadPrefs);
  const [expanded, setExpanded] = useState<Record<string, boolean>>(loadExpandedSources);

  const updatePrefs = useCallback((patch: Partial<StoredLibraryPrefs>) => {
    setPrefs((prev) => {
      const next = { ...prev, ...patch };
      savePrefs(next);
      return next;
    });
  }, []);

  const toggleSection = useCallback((key: string) => {
    setExpanded((prev) => {
      const next = { ...prev, [key]: !prev[key] };
      saveExpandedSources(next);
      return next;
    });
  }, []);

  const freeDiskBySource = useMemo(() => {
    const map: Partial<Record<LibrarySource, number | null>> = {};
    for (const s of sections) {
      map[s.source] = s.free_disk_bytes ?? null;
    }
    return map;
  }, [sections]);

  const facets = useMemo(
    () => extractLibraryFacets(sections, savedCollectionCounts),
    [sections, savedCollectionCounts],
  );

  const allGames = useMemo(
    () => sections.flatMap((s) => s.games),
    [sections],
  );

  const totalVisible = useMemo(
    () => allGames.filter((g) => !g.is_hidden).length,
    [allGames],
  );

  const filteredAllGames = useMemo(() => {
    const matched = filterLibraryGames(
      allGames,
      filters,
      freeDiskBySource,
      savedCollectionCounts,
    );
    return sortLibraryGames(matched, prefs.sortKey, prefs.sortDir);
  }, [allGames, filters, freeDiskBySource, savedCollectionCounts, prefs.sortKey, prefs.sortDir]);

  const filteredByLauncher = useMemo(() => {
    return sections
      .filter((sec) => filters.sources.length === 0 || filters.sources.includes(sec.source))
      .map((sec) => {
        const matched = filterLibraryGames(
          sec.games,
          filters,
          freeDiskBySource,
          savedCollectionCounts,
        );
        const sorted = sortLibraryGames(matched, prefs.sortKey, prefs.sortDir);
        const visibleInSec = sec.games.filter((g) => !g.is_hidden).length;
        return { ...sec, visibleInSec, filteredGames: sorted };
      });
  }, [sections, filters, freeDiskBySource, savedCollectionCounts, prefs.sortKey, prefs.sortDir]);

  const collectionGroups = useMemo(
    () => (prefs.groupBy === "collection" ? groupGamesByCollection(filteredAllGames) : []),
    [prefs.groupBy, filteredAllGames],
  );

  const filtersActive = hasActiveFilters(filters);
  const advancedCount = countAdvancedFilters(filters);

  const activeInstalls = useMemo(() => {
    const list = Object.values(installsByGameId).filter(
      (p) =>
        p.phase === "starting" ||
        p.phase === "downloading" ||
        p.phase === "verifying",
    );
    return list;
  }, [installsByGameId]);

  const gamesById = useMemo(() => {
    const map = new Map<string, LibraryGame>();
    for (const g of allGames) map.set(g.id, g);
    return map;
  }, [allGames]);

  const clearAllFilters = useCallback(() => {
    setFilters(DEFAULT_LIBRARY_FILTERS);
  }, []);

  const toggleSourceFilter = useCallback((source: LibrarySource) => {
    setFilters((prev) => ({
      ...prev,
      sources: prev.sources.includes(source)
        ? prev.sources.filter((s) => s !== source)
        : [...prev.sources, source],
    }));
  }, []);

  const toggleGenreFilter = useCallback((genre: string) => {
    setFilters((prev) => ({
      ...prev,
      genres: prev.genres.includes(genre)
        ? prev.genres.filter((g) => g !== genre)
        : [...prev.genres, genre],
    }));
  }, []);

  const toggleFeatureFilter = useCallback((feature: string) => {
    setFilters((prev) => ({
      ...prev,
      features: prev.features.includes(feature)
        ? prev.features.filter((f) => f !== feature)
        : [...prev.features, feature],
    }));
  }, []);

  const handleSurpriseMe = useCallback(() => {
    const picked = pickRandomLibraryGame(filteredAllGames);
    if (picked) onSelectGame(picked);
  }, [filteredAllGames, onSelectGame]);

  const getKey = useCallback((g: LibraryGame) => g.id, []);

  const renderSkeleton = useCallback(
    () => (
      <div className="media-card" aria-hidden="true">
        <div className="media-cover-stack">
          <div className="media-cover skeleton" />
        </div>
      </div>
    ),
    [],
  );

  const showLauncherOverlay = prefs.groupBy !== "launcher";

  const renderGameCard = useCallback(
    (g: LibraryGame) => {
      const progress = installsByGameId[g.id];
      const isInstalling =
        progress &&
        (progress.phase === "starting" ||
          progress.phase === "downloading" ||
          progress.phase === "verifying");
      const savedCount = savedCollectionCounts[g.id] ?? 0;
      const coverMarks = g.nexus_domain
        ? [{ source: "nexus" as const, label: "Nexus Mods" }]
        : undefined;
      const badge = isInstalling
        ? progress.percent != null
          ? `${Math.round(progress.percent)}%`
          : "Installing…"
        : g.is_hidden
          ? "Hidden"
          : savedCount > 0
            ? `${savedCount} collection${savedCount === 1 ? "" : "s"}`
            : null;
      const overlay = showLauncherOverlay ? g.launcher : null;

      return (
        <MediaCard
          key={g.id}
          plain
          title={g.title}
          imageSrc={resolveCoverSrc(g)}
          fallbackImageSrcs={g.cover_fallbacks}
          onImageExhausted={onCoverExhausted ? () => onCoverExhausted(g) : undefined}
          overlay={overlay}
          badge={badge}
          coverMarks={coverMarks}
          hoverLabel={isInstalling ? "View progress" : "Install"}
          onClick={() => onSelectGame(g)}
        />
      );
    },
    [
      installsByGameId,
      onCoverExhausted,
      onSelectGame,
      resolveCoverSrc,
      savedCollectionCounts,
      showLauncherOverlay,
    ],
  );

  const renderGameListRow = useCallback(
    (g: LibraryGame) => {
      const progress = installsByGameId[g.id];
      const isInstalling =
        progress &&
        (progress.phase === "starting" ||
          progress.phase === "downloading" ||
          progress.phase === "verifying");
      const cover = resolveCoverSrc(g);
      const savedCount = savedCollectionCounts[g.id] ?? 0;
      const subParts = [g.developer, g.release_year ? String(g.release_year) : null].filter(Boolean);

      return (
        <div
          key={g.id}
          className={g.is_hidden ? "library-list-row is-hidden-game" : "library-list-row"}
          role="button"
          tabIndex={0}
          onClick={() => onSelectGame(g)}
          onKeyDown={(e) => {
            if (e.key === "Enter" || e.key === " ") {
              e.preventDefault();
              onSelectGame(g);
            }
          }}
        >
          <div className="library-list-thumb">
            {cover ? <img src={cover} alt="" loading="lazy" decoding="async" /> : null}
          </div>
          <div className="library-list-main">
            <div className="library-list-title-line">
              <span className="library-list-title">{g.title}</span>
              {g.is_hidden && (
                <span className="pill muted" title="Hidden">
                  <FontAwesomeIcon icon={faEyeSlash} /> Hidden
                </span>
              )}
              {g.supported && <span className="pill ok">Supported</span>}
              {savedCount > 0 && (
                <span className="pill accent">
                  {savedCount} saved {savedCount === 1 ? "collection" : "collections"}
                </span>
              )}
              {g.steam_deck === "verified" && <span className="pill">Deck Verified</span>}
              {g.steam_deck === "playable" && <span className="pill">Deck Playable</span>}
              {g.review_percentage != null && (
                <span className="pill">{g.review_percentage}%</span>
              )}
            </div>
            <div className="library-list-sub note">
              <span>{g.launcher}</span>
              {subParts.length > 0 && <span>· {subParts.join(" · ")}</span>}
              {g.genres && g.genres.length > 0 && (
                <span>· {g.genres.slice(0, 3).join(", ")}</span>
              )}
            </div>
          </div>
          <div className="library-list-stats">
            <span className="library-list-stat" title="Playtime">
              {formatPlaytime(g.playtime_minutes)}
            </span>
            <span className="library-list-stat note" title="Last played">
              {formatLastPlayed(g.last_played)}
            </span>
            <span className="library-list-stat" title="Estimated install size">
              {formatBytesCompact(g.install_size_bytes)}
            </span>
          </div>
          <div
            className="library-list-actions"
            onClick={(e) => e.stopPropagation()}
            onKeyDown={(e) => e.stopPropagation()}
          >
            {onToggleFavorite && (
              <button
                type="button"
                className={
                  g.is_favorite ? "library-icon-btn is-favorite" : "library-icon-btn"
                }
                aria-label={g.is_favorite ? `Unfavorite ${g.title}` : `Favorite ${g.title}`}
                aria-pressed={Boolean(g.is_favorite)}
                onClick={() => onToggleFavorite(g, !g.is_favorite)}
              >
                <FontAwesomeIcon icon={faStar} />
              </button>
            )}
            <button
              type="button"
              className="secondary"
              onClick={() => onSelectGame(g)}
            >
              {isInstalling
                ? progress.percent != null
                  ? `${Math.round(progress.percent)}%`
                  : "Installing…"
                : "Install"}
            </button>
          </div>
        </div>
      );
    },
    [installsByGameId, onSelectGame, onToggleFavorite, resolveCoverSrc, savedCollectionCounts],
  );

  const renderGamesCollection = useCallback(
    (items: LibraryGame[], isVisible: boolean) => {
      if (prefs.viewMode === "list") {
        return (
          <div className="library-list-wrap" data-testid="library-list-view">
            <BrowseVirtualList
              items={items}
              scrollRef={scrollRef}
              active={active && isVisible}
              estimateSize={66}
              rowClassName="library-list-vrow"
              getKey={getKey}
              renderItem={renderGameListRow}
            />
          </div>
        );
      }
      return (
        <div className="library-posters">
          <BrowseVirtualGrid
            items={items}
            scrollRef={scrollRef}
            minCardPx={160}
            fixedRowHeight
            hasMeta={false}
            active={active && isVisible}
            trackScrollMargin
            getKey={getKey}
            renderItem={renderGameCard}
            renderSkeletonItem={renderSkeleton}
          />
        </div>
      );
    },
    [active, getKey, prefs.viewMode, renderGameCard, renderGameListRow, renderSkeleton, scrollRef],
  );

  if (sections.length === 0 && !loading) {
    return null;
  }

  return (
    <div className="launcher-libraries-root" data-testid="launcher-libraries-root">
      <div className="launcher-libraries-header">
        <div>
          <h2>Launcher Libraries</h2>
          <p className="note">
            Uninstalled titles from your connected launchers ({totalVisible} available
            {facets.hiddenCount > 0 ? ` · ${facets.hiddenCount} hidden` : ""})
          </p>
        </div>
        <div className="launcher-libraries-toolbar">
          <div className="library-search-box">
            <input
              type="search"
              placeholder="Search library…"
              value={filters.query}
              onChange={(e) => setFilters((prev) => ({ ...prev, query: e.target.value }))}
              aria-label="Filter uninstalled games"
            />
          </div>

          <LibraryDropdown
            ariaLabel="Sort uninstalled games"
            prefix="Sort: "
            value={prefs.sortKey}
            options={LIBRARY_SORT_OPTIONS.map((o) => ({ value: o.value, label: o.label }))}
            onChange={(nextKey) => {
              const opt = LIBRARY_SORT_OPTIONS.find((o) => o.value === nextKey);
              updatePrefs({ sortKey: nextKey, sortDir: opt?.defaultDir ?? "desc" });
            }}
          />

          <button
            type="button"
            className="mods-toolbar-icon-btn"
            aria-label={prefs.sortDir === "asc" ? "Sort ascending" : "Sort descending"}
            title={prefs.sortDir === "asc" ? "Ascending (click to flip)" : "Descending (click to flip)"}
            onClick={() =>
              updatePrefs({ sortDir: prefs.sortDir === "asc" ? "desc" : "asc" })
            }
          >
            <FontAwesomeIcon
              icon={prefs.sortDir === "asc" ? faArrowDownShortWide : faArrowUpWideShort}
            />
          </button>

          <LibraryDropdown
            ariaLabel="Group uninstalled games"
            prefix="Group: "
            value={prefs.groupBy}
            options={[
              { value: "launcher" as LibraryGroupBy, label: "By Launcher" },
              { value: "unified" as LibraryGroupBy, label: "All Libraries" },
              ...(facets.collections.length > 0
                ? [{ value: "collection" as LibraryGroupBy, label: "By Collection" }]
                : []),
            ]}
            onChange={(next) => updatePrefs({ groupBy: next })}
          />

          <div className="library-view-toggle" role="group" aria-label="View mode">
            <button
              type="button"
              className={
                prefs.viewMode === "grid"
                  ? "mods-toolbar-icon-btn active"
                  : "mods-toolbar-icon-btn"
              }
              aria-label="Grid view"
              aria-pressed={prefs.viewMode === "grid"}
              title="Poster grid view"
              onClick={() => updatePrefs({ viewMode: "grid" })}
            >
              <FontAwesomeIcon icon={faGrip} />
            </button>
            <button
              type="button"
              className={
                prefs.viewMode === "list"
                  ? "mods-toolbar-icon-btn active"
                  : "mods-toolbar-icon-btn"
              }
              aria-label="List view"
              aria-pressed={prefs.viewMode === "list"}
              title="Compact list view"
              onClick={() => updatePrefs({ viewMode: "list" })}
            >
              <FontAwesomeIcon icon={faList} />
            </button>
          </div>

          <button
            type="button"
            className="mods-toolbar-icon-btn"
            disabled={filteredAllGames.length === 0}
            onClick={handleSurpriseMe}
            aria-label="Pick a random game"
            title="Surprise me — pick a random game from the current list"
          >
            <FontAwesomeIcon icon={faDice} />
          </button>

          <button
            type="button"
            className={
              filtersOpen || advancedCount > 0
                ? "mods-toolbar-icon-btn mods-filters-toggle active"
                : "mods-toolbar-icon-btn mods-filters-toggle"
            }
            aria-label="Filters"
            aria-expanded={filtersOpen}
            aria-pressed={filtersActive}
            title="Advanced filters"
            onClick={() => setFiltersOpen((open) => !open)}
          >
            <FontAwesomeIcon icon={faFilter} />
            {advancedCount > 0 && <span className="filter-count-dot">{advancedCount}</span>}
          </button>

          <button
            type="button"
            disabled={loading}
            onClick={() => onRefresh(true)}
            title="Rescan local launcher caches and refresh remote Steam sync"
          >
            <FontAwesomeIcon icon={faRotate} spin={loading} /> Sync libraries
          </button>
        </div>
      </div>

      {/* Quick-filter chips */}
      <div className="library-quick-chips" role="group" aria-label="Quick filters">
        {(facets.favoriteCount > 0 || filters.favoritesOnly) && (
          <button
            type="button"
            className={filters.favoritesOnly ? "library-chip active" : "library-chip"}
            aria-pressed={filters.favoritesOnly}
            onClick={() =>
              setFilters((prev) => ({ ...prev, favoritesOnly: !prev.favoritesOnly }))
            }
          >
            <FontAwesomeIcon icon={faStar} /> Favorites ({facets.favoriteCount})
          </button>
        )}
        <button
          type="button"
          role="switch"
          aria-checked={filters.supportedOnly}
          className={filters.supportedOnly ? "library-chip active" : "library-chip"}
          onClick={() =>
            setFilters((prev) => ({ ...prev, supportedOnly: !prev.supportedOnly }))
          }
        >
          Supported only ({facets.supportedCount})
        </button>
        {(facets.savedCollectionsCount > 0 || filters.hasSavedCollectionsOnly) && (
          <button
            type="button"
            className={filters.hasSavedCollectionsOnly ? "library-chip active" : "library-chip"}
            aria-pressed={filters.hasSavedCollectionsOnly}
            onClick={() =>
              setFilters((prev) => ({
                ...prev,
                hasSavedCollectionsOnly: !prev.hasSavedCollectionsOnly,
              }))
            }
          >
            <FontAwesomeIcon icon={faLayerGroup} /> Saved Collections ({facets.savedCollectionsCount})
          </button>
        )}
        <button
          type="button"
          className={filters.playStatus === "unplayed" ? "library-chip active" : "library-chip"}
          aria-pressed={filters.playStatus === "unplayed"}
          onClick={() =>
            setFilters((prev) => ({
              ...prev,
              playStatus: prev.playStatus === "unplayed" ? "all" : "unplayed",
            }))
          }
        >
          Unplayed ({facets.unplayedCount})
        </button>
        {facets.hasSizeData && facets.hasDiskSpaceData && (
          <button
            type="button"
            className={filters.sizeBucket === "fits_disk" ? "library-chip active" : "library-chip"}
            aria-pressed={filters.sizeBucket === "fits_disk"}
            onClick={() =>
              setFilters((prev) => ({
                ...prev,
                sizeBucket: prev.sizeBucket === "fits_disk" ? "all" : "fits_disk",
              }))
            }
          >
            Fits on disk
          </button>
        )}
      </div>

      {/* Collapsible Advanced Filters */}
      <Collapse show={filtersOpen}>
        <div className="filters library-advanced-filters">
          {facets.sources.length > 1 && (
            <div className="library-filter-group">
              <span className="library-filter-label">Launchers</span>
              <div className="library-chip-row">
                {facets.sources.map((s) => {
                  const selected = filters.sources.includes(s.source);
                  return (
                    <button
                      key={s.source}
                      type="button"
                      className={selected ? "library-chip active" : "library-chip"}
                      aria-pressed={selected}
                      onClick={() => toggleSourceFilter(s.source)}
                    >
                      {s.label} ({s.count})
                    </button>
                  );
                })}
              </div>
            </div>
          )}

          <div className="library-filter-selects">
            <div className="library-filter-field">
              <span className="library-filter-field-label">Play status</span>
              <LibraryDropdown
                variant="field"
                ariaLabel="Play status"
                value={filters.playStatus}
                options={[
                  { value: "all" as PlayStatusFilter, label: "Any" },
                  { value: "played" as PlayStatusFilter, label: "Played" },
                  { value: "unplayed" as PlayStatusFilter, label: "Unplayed (Backlog)" },
                  { value: "recent" as PlayStatusFilter, label: "Played in last 30 days" },
                ]}
                onChange={(playStatus) => setFilters((prev) => ({ ...prev, playStatus }))}
              />
            </div>

            {facets.platforms.length > 1 && (
              <div className="library-filter-field">
                <span className="library-filter-field-label">Platform</span>
                <LibraryDropdown
                  variant="field"
                  ariaLabel="Platform"
                  value={filters.platform}
                  options={[
                    { value: "all" as PlatformFilter, label: "All platforms" },
                    ...(facets.platforms.includes("windows")
                      ? [{ value: "windows" as PlatformFilter, label: "Windows" }]
                      : []),
                    ...(facets.platforms.includes("linux")
                      ? [{ value: "linux" as PlatformFilter, label: "Linux Native" }]
                      : []),
                    ...(facets.platforms.includes("macos")
                      ? [{ value: "macos" as PlatformFilter, label: "macOS" }]
                      : []),
                  ]}
                  onChange={(platform) => setFilters((prev) => ({ ...prev, platform }))}
                />
              </div>
            )}

            {facets.hasSteamDeckData && (
              <div className="library-filter-field">
                <span className="library-filter-field-label">Steam Deck</span>
                <LibraryDropdown
                  variant="field"
                  ariaLabel="Steam Deck"
                  value={filters.steamDeck}
                  options={[
                    { value: "all" as SteamDeckFilter, label: "Any" },
                    { value: "verified" as SteamDeckFilter, label: "Verified" },
                    { value: "playable_plus" as SteamDeckFilter, label: "Verified & Playable" },
                  ]}
                  onChange={(steamDeck) => setFilters((prev) => ({ ...prev, steamDeck }))}
                />
              </div>
            )}

            {facets.collections.length > 0 && (
              <div className="library-filter-field">
                <span className="library-filter-field-label">Collection</span>
                <LibraryDropdown
                  variant="field"
                  ariaLabel="Collection"
                  value={filters.collection}
                  options={[
                    { value: "", label: "All collections" },
                    ...facets.collections.map((c) => ({
                      value: c.value,
                      label: `${c.value} (${c.count})`,
                    })),
                  ]}
                  onChange={(collection) => setFilters((prev) => ({ ...prev, collection }))}
                />
              </div>
            )}

            {facets.hasSizeData && (
              <div className="library-filter-field">
                <span className="library-filter-field-label">Install size</span>
                <LibraryDropdown
                  variant="field"
                  ariaLabel="Install size"
                  value={filters.sizeBucket}
                  options={[
                    { value: "all" as SizeBucketFilter, label: "Any size" },
                    { value: "under_5gb" as SizeBucketFilter, label: "Under 5 GB" },
                    { value: "under_20gb" as SizeBucketFilter, label: "Under 20 GB" },
                    { value: "under_50gb" as SizeBucketFilter, label: "Under 50 GB" },
                    ...(facets.hasDiskSpaceData
                      ? [{ value: "fits_disk" as SizeBucketFilter, label: "Fits on available disk" }]
                      : []),
                  ]}
                  onChange={(sizeBucket) => setFilters((prev) => ({ ...prev, sizeBucket }))}
                />
              </div>
            )}
          </div>

          {facets.genres.length > 0 && (
            <div className="library-filter-group">
              <span className="library-filter-label">Genres</span>
              <div className="library-chip-row">
                {facets.genres.slice(0, 14).map((genre) => {
                  const selected = filters.genres.includes(genre.value);
                  return (
                    <button
                      key={genre.value}
                      type="button"
                      className={selected ? "library-chip active" : "library-chip"}
                      aria-pressed={selected}
                      onClick={() => toggleGenreFilter(genre.value)}
                    >
                      {genre.value} ({genre.count})
                    </button>
                  );
                })}
              </div>
            </div>
          )}

          {facets.features.length > 0 && (
            <div className="library-filter-group">
              <span className="library-filter-label">Features</span>
              <div className="library-chip-row">
                {facets.features.map((feat) => {
                  const selected = filters.features.includes(feat.value);
                  return (
                    <button
                      key={feat.value}
                      type="button"
                      className={selected ? "library-chip active" : "library-chip"}
                      aria-pressed={selected}
                      onClick={() => toggleFeatureFilter(feat.value)}
                    >
                      {feat.label} ({feat.count})
                    </button>
                  );
                })}
              </div>
            </div>
          )}

          <div className="library-filter-footer">
            {(facets.hiddenCount > 0 || filters.showHidden) && (
              <button
                type="button"
                role="switch"
                aria-checked={filters.showHidden}
                className="filter-switch-toggle"
                onClick={() =>
                  setFilters((prev) => ({ ...prev, showHidden: !prev.showHidden }))
                }
              >
                <span className="switch-track" aria-hidden="true">
                  <span className="switch-thumb" />
                </span>
                <span>Show hidden ({facets.hiddenCount})</span>
              </button>
            )}
            {filtersActive && (
              <button
                type="button"
                className="filters-clear"
                onClick={clearAllFilters}
              >
                Clear filters
              </button>
            )}
          </div>
        </div>
      </Collapse>

      {/* Active filter summary & removable chips */}
      {filtersActive && (
        <div className="library-active-bar" data-testid="library-active-filters">
          <span className="note">
            Showing {filteredAllGames.length} of {filters.showHidden ? allGames.length : totalVisible}
          </span>
          <div className="library-active-chips">
            {filters.query.trim() && (
              <button
                type="button"
                className="library-chip active"
                onClick={() => setFilters((p) => ({ ...p, query: "" }))}
              >
                “{filters.query.trim()}” <FontAwesomeIcon icon={faXmark} />
              </button>
            )}
            {filters.collection && (
              <button
                type="button"
                className="library-chip active"
                onClick={() => setFilters((p) => ({ ...p, collection: "" }))}
              >
                Collection: {filters.collection} <FontAwesomeIcon icon={faXmark} />
              </button>
            )}
            {filters.genres.map((g) => (
              <button
                key={g}
                type="button"
                className="library-chip active"
                onClick={() => toggleGenreFilter(g)}
              >
                {g} <FontAwesomeIcon icon={faXmark} />
              </button>
            ))}
            {filters.features.map((f) => (
              <button
                key={f}
                type="button"
                className="library-chip active"
                onClick={() => toggleFeatureFilter(f)}
              >
                {FEATURE_LABELS[f] ?? f} <FontAwesomeIcon icon={faXmark} />
              </button>
            ))}
            <button type="button" className="filters-clear" onClick={clearAllFilters}>
              Clear filters
            </button>
          </div>
        </div>
      )}

      {/* Active background installs strip */}
      {activeInstalls.length > 0 && (
        <div className="library-active-installs" data-testid="library-active-installs">
          {activeInstalls.map((prog) => {
            const game = gamesById.get(prog.game_id);
            return (
              <div key={prog.job_id} className="library-install-strip-item">
                <div className="library-install-strip-head">
                  <button
                    type="button"
                    className="link-button"
                    onClick={() => {
                      if (game) onSelectGame(game);
                    }}
                  >
                    <strong>{prog.title}</strong>
                  </button>
                  <span className="note">
                    {prog.phase === "verifying" ? "Verifying" : "Installing"}
                    {prog.percent != null ? ` · ${prog.percent.toFixed(1)}%` : "…"}
                    {prog.speed_bps ? ` · ${formatBytesCompact(prog.speed_bps)}/s` : ""}
                  </span>
                  {onCancelInstall && (
                    <button
                      type="button"
                      className="danger library-install-cancel-btn"
                      onClick={() => onCancelInstall(prog.job_id)}
                    >
                      Cancel
                    </button>
                  )}
                </div>
                <div className="install-progress-track">
                  <div
                    className="install-progress-fill"
                    style={{ width: `${Math.min(100, Math.max(0, prog.percent ?? 0))}%` }}
                  />
                </div>
              </div>
            );
          })}
        </div>
      )}

      {/* Unified All-Libraries view */}
      {prefs.groupBy === "unified" && (
        <div className="launcher-library-unified" data-testid="library-unified-view">
          {filteredAllGames.length === 0 ? (
            <p className="note">No uninstalled titles match your current filters.</p>
          ) : (
            renderGamesCollection(filteredAllGames, true)
          )}
        </div>
      )}

      {/* Grouped by Collection view */}
      {prefs.groupBy === "collection" && (
        <div data-testid="library-collection-view">
          {collectionGroups.length === 0 ? (
            <p className="note">No uninstalled titles match your current filters.</p>
          ) : (
            collectionGroups.map((grp) => {
              const isOpen = filtersActive ? true : Boolean(expanded[grp.key]);
              return (
                <section key={grp.key} className="launcher-library-section">
                  <button
                    type="button"
                    className="launcher-library-toggle"
                    aria-expanded={isOpen}
                    onClick={() => toggleSection(grp.key)}
                  >
                    <FontAwesomeIcon icon={isOpen ? faChevronDown : faChevronRight} />
                    <span className="launcher-library-title">{grp.label}</span>
                    <span className="pill">{grp.games.length}</span>
                  </button>
                  {isOpen && (
                    <div className="launcher-library-body">
                      {renderGamesCollection(grp.games, isOpen)}
                    </div>
                  )}
                </section>
              );
            })
          )}
        </div>
      )}

      {/* Grouped by Launcher view */}
      {prefs.groupBy === "launcher" &&
        filteredByLauncher.map((sec) => {
          const autoExpanded = filtersActive && sec.filteredGames.length > 0;
          const isOpen = autoExpanded || Boolean(expanded[sec.source]);
          const countLabel = filtersActive
            ? `${sec.filteredGames.length} / ${sec.visibleInSec}`
            : `${sec.visibleInSec}`;
          return (
            <section
              key={sec.source}
              className="launcher-library-section"
              data-testid={`library-section-${sec.source}`}
            >
              <button
                type="button"
                className="launcher-library-toggle"
                aria-expanded={isOpen}
                onClick={() => toggleSection(sec.source)}
              >
                <FontAwesomeIcon icon={isOpen ? faChevronDown : faChevronRight} />
                <span className="launcher-library-title">{sec.label}</span>
                {sec.free_disk_bytes != null && sec.free_disk_bytes > 0 && (
                  <span className="pill muted">
                    {formatBytesCompact(sec.free_disk_bytes)} free
                  </span>
                )}
                <span className="pill">{countLabel} uninstalled</span>
              </button>

              {isOpen && (
                <div className="launcher-library-body">
                  {sec.warning && (
                    <p className="note launcher-library-warning">
                      {sec.warning}{" "}
                      {sec.source === "steam" && (
                        <button
                          type="button"
                          className="link-button"
                          onClick={onOpenSettings}
                        >
                          Open Settings
                        </button>
                      )}
                    </p>
                  )}

                  {sec.filteredGames.length === 0 ? (
                    <p className="note">
                      {sec.games.length === 0
                        ? "All detected titles from this library are already installed."
                        : "No uninstalled titles match your current filter."}
                    </p>
                  ) : (
                    renderGamesCollection(sec.filteredGames, isOpen)
                  )}
                </div>
              )}
            </section>
          );
        })}
    </div>
  );
}
