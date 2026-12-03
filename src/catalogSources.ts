import type { CatalogSource } from "./types";

export type CatalogSourceFilter =
  | "all"
  | "nexus"
  | "thunderstore"
  | "modio"
  | "steam"
  | "raftmodding";

export type CatalogCoverMark = {
  source: CatalogSource;
  label: string;
};

export type CatalogGameSources = {
  nexus_domain?: string | null;
  thunderstore_community?: string | null;
  modio_game_id?: number | null;
  steam_workshop_app_id?: number | null;
  raftmodding_enabled?: boolean | null;
};

export function hasNexusSource(
  game: CatalogGameSources | null | undefined,
): boolean {
  return Boolean(game?.nexus_domain);
}

export function hasThunderstoreSource(
  game: CatalogGameSources | null | undefined,
): boolean {
  return Boolean(game?.thunderstore_community);
}

export function hasModioSource(
  game: CatalogGameSources | null | undefined,
): boolean {
  return game?.modio_game_id != null && game.modio_game_id > 0;
}

export function hasSteamWorkshopSource(
  game: CatalogGameSources | null | undefined,
): boolean {
  return game?.steam_workshop_app_id != null && game.steam_workshop_app_id > 0;
}

export function hasRaftmoddingSource(
  game: CatalogGameSources | null | undefined,
): boolean {
  return Boolean(game?.raftmodding_enabled);
}

export function configuredCatalogLabels(
  game: CatalogGameSources | null | undefined,
): string[] {
  const labels: string[] = [];
  if (hasNexusSource(game)) {
    labels.push("Nexus");
  }
  if (hasThunderstoreSource(game)) {
    labels.push("Thunderstore");
  }
  if (hasModioSource(game)) {
    labels.push("mod.io");
  }
  if (hasSteamWorkshopSource(game)) {
    labels.push("Steam Workshop");
  }
  if (hasRaftmoddingSource(game)) {
    labels.push("RaftModding");
  }
  return labels;
}

export function configuredCatalogMarks(
  game: CatalogGameSources | null | undefined,
): CatalogCoverMark[] {
  const marks: CatalogCoverMark[] = [];
  if (hasNexusSource(game)) {
    marks.push({
      source: "nexus",
      label: `Nexus: ${game!.nexus_domain}`,
    });
  }
  if (hasThunderstoreSource(game)) {
    marks.push({
      source: "thunderstore",
      label: `Thunderstore: ${game!.thunderstore_community}`,
    });
  }
  if (hasModioSource(game)) {
    marks.push({
      source: "modio",
      label: `mod.io: ${String(game!.modio_game_id)}`,
    });
  }
  if (hasSteamWorkshopSource(game)) {
    marks.push({
      source: "steam",
      label: `Steam Workshop: ${String(game!.steam_workshop_app_id)}`,
    });
  }
  if (hasRaftmoddingSource(game)) {
    marks.push({
      source: "raftmodding",
      label: "RaftModding",
    });
  }
  return marks;
}

export function sourceFilterAllowed(
  filter: CatalogSourceFilter,
  game: CatalogGameSources | null | undefined,
  mode: "mods" | "collections",
): boolean {
  if (filter === "all") {
    return true;
  }
  if (filter === "nexus") {
    return hasNexusSource(game);
  }
  if (filter === "thunderstore") {
    return hasThunderstoreSource(game);
  }
  if (filter === "modio") {
    return mode === "mods" && hasModioSource(game);
  }
  if (filter === "steam") {
    return hasSteamWorkshopSource(game);
  }
  if (filter === "raftmodding") {
    return mode === "mods" && hasRaftmoddingSource(game);
  }
  return false;
}

export function clampCatalogSourceFilter(
  filter: CatalogSourceFilter,
  game: CatalogGameSources | null | undefined,
  mode: "mods" | "collections",
): CatalogSourceFilter {
  return sourceFilterAllowed(filter, game, mode) ? filter : "all";
}

function filterLabel(filter: CatalogSourceFilter): string {
  switch (filter) {
    case "nexus":
      return "Nexus";
    case "thunderstore":
      return "Thunderstore";
    case "modio":
      return "mod.io";
    case "steam":
      return "Steam Workshop";
    case "raftmodding":
      return "RaftModding";
    default:
      return filter;
  }
}

export function catalogFilterMismatchMessage(
  filter: CatalogSourceFilter,
  game: CatalogGameSources | null | undefined,
): string {
  const configured = configuredCatalogLabels(game);
  if (configured.length === 0) {
    return "No catalog sources configured. Set a Nexus domain, Thunderstore community, mod.io game ID, Steam App ID, or RaftModding.";
  }
  const label = filterLabel(filter);
  const joined = configured.join(" / ");
  return `No results for the ${label} filter — this game only has ${joined} configured. Switch source filter to All or ${joined}.`;
}
