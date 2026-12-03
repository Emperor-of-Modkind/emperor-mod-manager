import { describe, expect, it } from "vitest";
import {
  countAdvancedFilters,
  DEFAULT_LIBRARY_FILTERS,
  extractLibraryFacets,
  filterLibraryGames,
  formatLastPlayed,
  formatPlaytime,
  groupGamesByCollection,
  hasActiveFilters,
  pickRandomLibraryGame,
  sortLibraryGames,
} from "./launcherLibraryFilters";
import type { LibraryGame, LibrarySection } from "./types";

const GB = 1024 * 1024 * 1024;
const NOW = 1_750_000_000;

function makeGame(
  partial: Partial<LibraryGame> & Pick<LibraryGame, "id" | "title">,
): LibraryGame {
  return {
    source: "steam",
    launcher: "Steam",
    external_id: partial.id,
    supported: false,
    plugin_id: null,
    nexus_domain: null,
    cover_path: null,
    cover_url: null,
    install_size_bytes: null,
    platforms: ["windows"],
    can_cli_install: false,
    metadata: { dlcs: [], languages: [] },
    ...partial,
  };
}

const skyrim = makeGame({
  id: "skyrim",
  title: "Skyrim Special Edition",
  source: "steam",
  launcher: "Steam",
  supported: true,
  is_favorite: true,
  playtime_minutes: 1200,
  last_played: NOW - 5 * 86400,
  release_year: 2016,
  install_size_bytes: 15 * GB,
  review_percentage: 94,
  steam_deck: "playable",
  genres: ["RPG", "Adventure"],
  features: ["singleplayer", "controller_full", "workshop", "cloud_saves"],
  collections: ["Modded RPGs"],
  developer: "Bethesda Game Studios",
});

const hades = makeGame({
  id: "hades",
  title: "Hades",
  source: "steam",
  launcher: "Steam",
  supported: true,
  playtime_minutes: 0,
  release_year: 2020,
  install_size_bytes: 4 * GB,
  review_percentage: 98,
  steam_deck: "verified",
  platforms: ["windows", "macos"],
  genres: ["Action", "Indie"],
  features: ["singleplayer", "controller_full", "cloud_saves"],
  collections: ["Backlog"],
  developer: "Supergiant Games",
});

const control = makeGame({
  id: "control",
  title: "Control",
  source: "heroic_epic",
  launcher: "Heroic (Epic)",
  supported: true,
  install_size_bytes: 42 * GB,
  release_year: 2019,
  genres: ["Action"],
  features: ["cloud_saves"],
  developer: "Remedy Entertainment",
});

const hiddenBeta = makeGame({
  id: "beta",
  title: "Old Public Test Server",
  source: "steam",
  launcher: "Steam",
  is_hidden: true,
});

const allGames = [skyrim, hades, control, hiddenBeta];

describe("launcherLibraryFilters", () => {
  it("excludes hidden games by default and includes them when showHidden is true", () => {
    const visible = filterLibraryGames(allGames, DEFAULT_LIBRARY_FILTERS, {}, {}, NOW);
    expect(visible.map((g) => g.id)).toEqual(["skyrim", "hades", "control"]);

    const withHidden = filterLibraryGames(
      allGames,
      { ...DEFAULT_LIBRARY_FILTERS, showHidden: true },
      {},
      {},
      NOW,
    );
    expect(withHidden.map((g) => g.id)).toContain("beta");
  });

  it("filters by query across title, developer, genres, collections, and launcher", () => {
    expect(
      filterLibraryGames(allGames, { ...DEFAULT_LIBRARY_FILTERS, query: "bethesda" }, {}, {}, NOW).map(
        (g) => g.id,
      ),
    ).toEqual(["skyrim"]);

    expect(
      filterLibraryGames(allGames, { ...DEFAULT_LIBRARY_FILTERS, query: "modded rpgs" }, {}, {}, NOW).map(
        (g) => g.id,
      ),
    ).toEqual(["skyrim"]);

    expect(
      filterLibraryGames(allGames, { ...DEFAULT_LIBRARY_FILTERS, query: "heroic" }, {}, {}, NOW).map(
        (g) => g.id,
      ),
    ).toEqual(["control"]);
  });

  it("filters by favorites, saved collections, play status, platform, steam deck, genres, features, and disk fit", () => {
    expect(
      filterLibraryGames(allGames, { ...DEFAULT_LIBRARY_FILTERS, favoritesOnly: true }, {}, {}, NOW).map(
        (g) => g.id,
      ),
    ).toEqual(["skyrim"]);

    expect(
      filterLibraryGames(
        allGames,
        { ...DEFAULT_LIBRARY_FILTERS, hasSavedCollectionsOnly: true },
        {},
        { skyrim: 2 },
        NOW,
      ).map((g) => g.id),
    ).toEqual(["skyrim"]);

    expect(
      filterLibraryGames(allGames, { ...DEFAULT_LIBRARY_FILTERS, playStatus: "unplayed" }, {}, {}, NOW).map(
        (g) => g.id,
      ),
    ).toEqual(["hades", "control"]);

    expect(
      filterLibraryGames(allGames, { ...DEFAULT_LIBRARY_FILTERS, playStatus: "recent" }, {}, {}, NOW).map(
        (g) => g.id,
      ),
    ).toEqual(["skyrim"]);

    expect(
      filterLibraryGames(allGames, { ...DEFAULT_LIBRARY_FILTERS, platform: "macos" }, {}, {}, NOW).map(
        (g) => g.id,
      ),
    ).toEqual(["hades"]);

    expect(
      filterLibraryGames(allGames, { ...DEFAULT_LIBRARY_FILTERS, steamDeck: "verified" }, {}, {}, NOW).map(
        (g) => g.id,
      ),
    ).toEqual(["hades"]);

    expect(
      filterLibraryGames(allGames, { ...DEFAULT_LIBRARY_FILTERS, steamDeck: "playable_plus" }, {}, {}, NOW).map(
        (g) => g.id,
      ),
    ).toEqual(["skyrim", "hades"]);

    expect(
      filterLibraryGames(
        allGames,
        { ...DEFAULT_LIBRARY_FILTERS, features: ["workshop", "cloud_saves"] },
        {},
        {},
        NOW,
      ).map((g) => g.id),
    ).toEqual(["skyrim"]);

    expect(
      filterLibraryGames(
        allGames,
        { ...DEFAULT_LIBRARY_FILTERS, sizeBucket: "fits_disk" },
        { steam: 20 * GB, heroic_epic: 20 * GB },
        {},
        NOW,
      ).map((g) => g.id),
    ).toEqual(["skyrim", "hades"]);
  });

  it("sorts by recommended, title, playtime, install size, release year, and review score", () => {
    const visible = [control, hades, skyrim];
    expect(sortLibraryGames(visible, "recommended", "desc").map((g) => g.id)).toEqual([
      "skyrim",
      "control",
      "hades",
    ]);
    expect(sortLibraryGames(visible, "title", "asc").map((g) => g.id)).toEqual([
      "control",
      "hades",
      "skyrim",
    ]);
    expect(sortLibraryGames(visible, "install_size", "asc").map((g) => g.id)).toEqual([
      "hades",
      "skyrim",
      "control",
    ]);
    expect(sortLibraryGames(visible, "release_year", "desc").map((g) => g.id)).toEqual([
      "hades",
      "control",
      "skyrim",
    ]);
    expect(sortLibraryGames(visible, "review_score", "desc").map((g) => g.id)).toEqual([
      "hades",
      "skyrim",
      "control",
    ]);
  });

  it("extracts dynamic facets and groups by collection", () => {
    const sections: LibrarySection[] = [
      {
        source: "steam",
        label: "Steam",
        total_owned: 3,
        games: [skyrim, hades, hiddenBeta],
        warning: null,
        free_disk_bytes: 100 * GB,
      },
      {
        source: "heroic_epic",
        label: "Heroic — Epic",
        total_owned: 1,
        games: [control],
        warning: null,
        free_disk_bytes: 50 * GB,
      },
    ];
    const facets = extractLibraryFacets(sections, { skyrim: 1 });
    expect(facets.hiddenCount).toBe(1);
    expect(facets.favoriteCount).toBe(1);
    expect(facets.savedCollectionsCount).toBe(1);
    expect(facets.hasSteamDeckData).toBe(true);
    expect(facets.hasDiskSpaceData).toBe(true);
    expect(facets.collections.map((c) => c.value)).toEqual(["Backlog", "Modded RPGs"]);

    const grouped = groupGamesByCollection([skyrim, hades, control]);
    expect(grouped.map((g) => g.label)).toEqual(["Backlog", "Modded RPGs", "Uncategorized"]);
  });

  it("counts active filters and formats playtime/last played/random pick", () => {
    expect(hasActiveFilters(DEFAULT_LIBRARY_FILTERS)).toBe(false);
    expect(
      countAdvancedFilters({
        ...DEFAULT_LIBRARY_FILTERS,
        genres: ["RPG", "Action"],
        steamDeck: "verified",
      }),
    ).toBe(3);

    expect(formatPlaytime(0)).toBe("Unplayed");
    expect(formatPlaytime(45)).toBe("45m");
    expect(formatPlaytime(150)).toBe("2.5h");
    expect(formatLastPlayed(NOW - 3 * 86400, NOW)).toBe("3d ago");
    expect(pickRandomLibraryGame([skyrim, hades], () => 0.9)?.id).toBe("hades");
    expect(pickRandomLibraryGame([])).toBeNull();
  });
});
