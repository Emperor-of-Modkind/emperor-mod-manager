import { createRoot, type Root } from "react-dom/client";
import { act, createRef } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { LauncherLibrariesSection } from "./LauncherLibrariesSection";
import type { LibraryGame, LibrarySection } from "./types";

function makeGame(partial: Partial<LibraryGame> & Pick<LibraryGame, "id" | "title">): LibraryGame {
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

const sections: LibrarySection[] = [
  {
    source: "steam",
    label: "Steam",
    total_owned: 3,
    warning: "Showing locally cached Steam titles.",
    free_disk_bytes: 100_000_000_000,
    games: [
      makeGame({
        id: "489830",
        title: "Skyrim Special Edition",
        supported: true,
        is_favorite: true,
        genres: ["RPG"],
        features: ["singleplayer", "workshop"],
        steam_deck: "playable",
        collections: ["Modded RPGs"],
        install_size_bytes: 15_000_000_000,
      }),
      makeGame({
        id: "999",
        title: "Random Indie",
        supported: false,
        genres: ["Indie"],
      }),
      makeGame({
        id: "777",
        title: "Hidden Test Build",
        is_hidden: true,
      }),
    ],
  },
  {
    source: "heroic_epic",
    label: "Heroic — Epic",
    total_owned: 1,
    warning: null,
    free_disk_bytes: 200_000_000_000,
    games: [
      makeGame({
        id: "Crab",
        title: "Control",
        source: "heroic_epic",
        launcher: "Heroic (Epic)",
        supported: true,
        can_cli_install: true,
        genres: ["Action"],
        install_size_bytes: 42_000_000_000,
      }),
    ],
  },
];

describe("LauncherLibrariesSection", () => {
  let host: HTMLDivElement;
  let root: Root;

  beforeEach(() => {
    (globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;
    try {
      globalThis.localStorage?.removeItem?.("emm.librarySections.expanded");
      globalThis.localStorage?.removeItem?.("emm.librarySections.prefs");
    } catch {
      // ignore in test env without localStorage
    }
    host = document.createElement("div");
    document.body.appendChild(host);
    root = createRoot(host);
  });

  afterEach(async () => {
    await act(async () => {
      root.unmount();
    });
    host.remove();
  });

  it("renders collapsed per-launcher sections excluding hidden games by default and expands on click", async () => {
    const scrollRef = createRef<HTMLDivElement>();
    await act(async () => {
      root.render(
        <LauncherLibrariesSection
          sections={sections}
          loading={false}
          active
          scrollRef={scrollRef}
          installsByGameId={{}}
          resolveCoverSrc={() => null}
          onSelectGame={() => {}}
          onRefresh={() => {}}
          onOpenSettings={() => {}}
        />,
      );
    });

    const steamToggle = host.querySelector<HTMLButtonElement>(
      '[data-testid="library-section-steam"] .launcher-library-toggle',
    );
    expect(steamToggle).not.toBeNull();
    expect(steamToggle?.getAttribute("aria-expanded")).toBe("false");
    expect(steamToggle?.textContent).toContain("Steam");
    expect(steamToggle?.textContent).toContain("2 uninstalled");
    expect(host.textContent).toContain("1 hidden");

    await act(async () => {
      steamToggle?.click();
    });
    expect(steamToggle?.getAttribute("aria-expanded")).toBe("true");
    expect(host.textContent).toContain("Showing locally cached Steam titles.");
  });

  it("exposes always-visible search, quick-filter chips, advanced filter drawer, and auto-expands matching sections", async () => {
    const scrollRef = createRef<HTMLDivElement>();
    const onRefresh = vi.fn();
    await act(async () => {
      root.render(
        <LauncherLibrariesSection
          sections={sections}
          loading={false}
          active
          scrollRef={scrollRef}
          installsByGameId={{}}
          savedCollectionCounts={{ "489830": 2 }}
          resolveCoverSrc={() => null}
          onSelectGame={() => {}}
          onRefresh={onRefresh}
          onOpenSettings={() => {}}
        />,
      );
    });

    // Always-visible search input
    const searchInput = host.querySelector<HTMLInputElement>(
      'input[aria-label="Filter uninstalled games"]',
    );
    expect(searchInput).not.toBeNull();

    // Quick-filter Supported only chip
    const supportedSwitch = host.querySelector<HTMLButtonElement>('button[role="switch"]');
    expect(supportedSwitch).not.toBeNull();
    expect(supportedSwitch?.getAttribute("aria-checked")).toBe("false");

    await act(async () => {
      supportedSwitch?.click();
    });

    expect(supportedSwitch?.getAttribute("aria-checked")).toBe("true");
    const steamToggle = host.querySelector<HTMLButtonElement>(
      '[data-testid="library-section-steam"] .launcher-library-toggle',
    );
    expect(steamToggle?.textContent).toContain("1 / 2 uninstalled");
    // Auto-expanded because filter is active with matches
    expect(steamToggle?.getAttribute("aria-expanded")).toBe("true");

    // Open advanced filters drawer
    const filtersToggle = host.querySelector<HTMLButtonElement>('button[aria-label="Filters"]');
    expect(filtersToggle?.getAttribute("aria-expanded")).toBe("false");
    await act(async () => {
      filtersToggle?.click();
    });
    expect(filtersToggle?.getAttribute("aria-expanded")).toBe("true");
    expect(host.textContent).toContain("Show hidden (1)");

    // Clear filters
    const clearBtn = host.querySelector<HTMLButtonElement>(".filters-clear");
    expect(clearBtn).not.toBeNull();
    await act(async () => {
      clearBtn?.click();
    });

    expect(supportedSwitch?.getAttribute("aria-checked")).toBe("false");
    expect(steamToggle?.textContent).toContain("2 uninstalled");

    // Sync button
    const syncBtn = Array.from(host.querySelectorAll("button")).find((b) =>
      b.textContent?.includes("Sync libraries"),
    );
    await act(async () => {
      syncBtn?.click();
    });
    expect(onRefresh).toHaveBeenCalledWith(true);
  });

  it("supports Unified view, List view, Active Installs Strip, and Surprise Me picker", async () => {
    const scrollRef = createRef<HTMLDivElement>();
    const onSelectGame = vi.fn();
    const onCancelInstall = vi.fn();
    await act(async () => {
      root.render(
        <LauncherLibrariesSection
          sections={sections}
          loading={false}
          active
          scrollRef={scrollRef}
          installsByGameId={{
            Crab: {
              job_id: "job-1",
              game_id: "Crab",
              title: "Control",
              source: "heroic_epic",
              phase: "downloading",
              percent: 42.5,
              speed_bps: 10_000_000,
              message: "Downloading…",
              error: null,
            },
          }}
          resolveCoverSrc={() => null}
          onSelectGame={onSelectGame}
          onCancelInstall={onCancelInstall}
          onRefresh={() => {}}
          onOpenSettings={() => {}}
        />,
      );
    });

    // Active installs strip
    const installsStrip = host.querySelector('[data-testid="library-active-installs"]');
    expect(installsStrip).not.toBeNull();
    expect(installsStrip?.textContent).toContain("Control");
    expect(installsStrip?.textContent).toContain("42.5%");

    const cancelBtn = installsStrip?.querySelector<HTMLButtonElement>(".library-install-cancel-btn");
    await act(async () => {
      cancelBtn?.click();
    });
    expect(onCancelInstall).toHaveBeenCalledWith("job-1");

    // Switch to Unified grouping via custom dropdown
    const groupTrigger = host.querySelector<HTMLButtonElement>(
      'button[aria-label="Group uninstalled games"]',
    );
    expect(groupTrigger).not.toBeNull();
    await act(async () => {
      groupTrigger?.click();
    });
    const unifiedOption = Array.from(
      host.querySelectorAll<HTMLButtonElement>('[role="option"]'),
    ).find((b) => b.textContent?.includes("All Libraries"));
    expect(unifiedOption).toBeDefined();
    await act(async () => {
      unifiedOption?.click();
    });
    expect(host.querySelector('[data-testid="library-unified-view"]')).not.toBeNull();

    // Switch to List view
    const listBtn = host.querySelector<HTMLButtonElement>('button[aria-label="List view"]');
    await act(async () => {
      listBtn?.click();
    });
    expect(host.querySelector('[data-testid="library-list-view"]')).not.toBeNull();

    // Surprise Me random picker
    const randomBtn = host.querySelector<HTMLButtonElement>('button[aria-label="Pick a random game"]');
    await act(async () => {
      randomBtn?.click();
    });
    expect(onSelectGame).toHaveBeenCalledTimes(1);
  });
});
