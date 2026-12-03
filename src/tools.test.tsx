import { createRoot, type Root } from "react-dom/client";
import { act, type ReactElement } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { api } from "./api";
import { GameToolsPanel, ToolsWorkspace } from "./tools";
import type {
  GamePluginToolsGroup,
  GameToolsResponse,
  ManagedGame,
  PluginToolStatus,
} from "./types";

const sampleGame: ManagedGame = {
  id: "game-pz-test",
  title: "Project Zomboid",
  launcher: "steam",
  install_path: "/games/ProjectZomboid",
  plugin_id: "projectzomboid",
  nexus_domain: "projectzomboid",
  cover_path: null,
};

const sampleTool: PluginToolStatus = {
  id: "pz3d",
  name: "PZ3D (3D Mod)",
  description: "Standalone 3D mod + ZombieBuddy setup.",
  homepage_url: "https://pz3d.dev/install/guide.html",
  installed: false,
  installed_version: null,
  latest_version: null,
  update_available: false,
  status_detail: null,
  notes: [],
  can_uninstall: true,
};

let mountedRoot: Root | null = null;
let mountedContainer: HTMLDivElement | null = null;

function renderPanel(element: ReactElement) {
  mountedContainer = document.createElement("div");
  document.body.appendChild(mountedContainer);
  mountedRoot = createRoot(mountedContainer);
  act(() => {
    mountedRoot!.render(element);
  });
  return mountedContainer;
}

beforeEach(() => {
  vi.restoreAllMocks();
});

afterEach(() => {
  if (mountedRoot) {
    act(() => {
      mountedRoot!.unmount();
    });
    mountedRoot = null;
  }
  if (mountedContainer) {
    mountedContainer.remove();
    mountedContainer = null;
  }
});

describe("GameToolsPanel plugin tools", () => {
  it("renders plugin tool cards, runs install, and hides Linux Vulkan panels on non-Linux", async () => {
    const initial: GameToolsResponse = {
      platform_linux: false,
      overrides: {
        lsfg_vk: { enabled: false, use_global_settings: true },
        autohdr_vk: { enabled: false, use_global_settings: true },
        executables: [],
      },
      executables: [],
      steam_app_id: null,
      launch_options: null,
      plugin_tools: [sampleTool],
    };
    const installedTool: PluginToolStatus = {
      ...sampleTool,
      installed: true,
      installed_version: "0.10.4",
      status_detail: "ZombieBuddy v2.3.4 · JVM heap: -Xmx6144m",
    };

    const getSpy = vi
      .spyOn(api, "getGameTools")
      .mockResolvedValueOnce(initial)
      .mockResolvedValueOnce({ ...initial, plugin_tools: [installedTool] });
    const installSpy = vi.spyOn(api, "installGamePluginTool").mockResolvedValue({
      tool: installedTool,
      message: "Installed PZ3D 0.10.4 with ZombieBuddy.",
      warnings: [],
    });

    const onModsChanged = vi.fn();
    const container = renderPanel(
      <GameToolsPanel game={sampleGame} onModsChanged={onModsChanged} />,
    );
    await act(async () => {
      await Promise.resolve();
    });

    expect(getSpy).toHaveBeenCalledWith(sampleGame.id);
    expect(container.textContent).toContain("PZ3D (3D Mod)");
    expect(container.textContent).toContain("Not installed");
    expect(container.textContent).not.toContain("lsfg-vk");
    expect(container.textContent).not.toContain("AutoHDR-VK");

    const installBtn = Array.from(container.querySelectorAll("button")).find(
      (b) => b.textContent === "Install",
    );
    expect(installBtn).toBeTruthy();

    await act(async () => {
      installBtn!.dispatchEvent(new MouseEvent("click", { bubbles: true }));
      await Promise.resolve();
      await Promise.resolve();
    });

    expect(installSpy).toHaveBeenCalledWith(sampleGame.id, "pz3d");
    expect(onModsChanged).toHaveBeenCalledTimes(1);
    expect(container.textContent).toContain("Installed PZ3D 0.10.4 with ZombieBuddy.");
    expect(container.textContent).toContain("0.10.4");
    expect(container.textContent).toContain("Uninstall");
  });
});

describe("ToolsWorkspace game plugin tools", () => {
  it("renders per-game plugin tools on non-Linux and triggers onGameModsChanged on install", async () => {
    const groups: GamePluginToolsGroup[] = [
      {
        game_id: "game-er",
        game_title: "Elden Ring",
        plugin_id: "eldenring",
        tools: [
          {
            id: "me3",
            name: "Mod Engine 3 (me3)",
            description: "Mod loader for FromSoftware titles.",
            homepage_url: "https://github.com/garyttierney/me3",
            installed: false,
            installed_version: null,
            latest_version: null,
            update_available: false,
            status_detail: null,
            notes: [],
            can_uninstall: false,
          },
        ],
      },
      {
        game_id: "game-dt",
        game_title: "Warhammer 40,000: Darktide",
        plugin_id: "warhammer40kdarktide",
        tools: [
          {
            id: "darktide_mod_loader",
            name: "Darktide Mod Loader",
            description: "Patches Darktide bundle database.",
            homepage_url: "https://github.com/Darktide-Mod-Framework/Darktide-Mod-Loader",
            installed: true,
            installed_version: "v1.0.0",
            latest_version: null,
            update_available: false,
            status_detail: "Staged in Emperor (deploy mods to apply to the game folder).",
            notes: [],
            can_uninstall: true,
          },
        ],
      },
    ];

    vi.spyOn(api, "getToolsStatus").mockRejectedValue(new Error("Linux only"));
    vi.spyOn(api, "getLsfgVkConfig").mockRejectedValue(new Error("Linux only"));
    vi.spyOn(api, "getAutohdrVkConfig").mockRejectedValue(new Error("Linux only"));
    const allToolsSpy = vi
      .spyOn(api, "getAllGamePluginTools")
      .mockResolvedValue(groups);
    const installSpy = vi.spyOn(api, "installGamePluginTool").mockResolvedValue({
      tool: { ...groups[0].tools[0], installed: true, installed_version: "v0.9.0" },
      message: "Installed Mod Engine 3 (v0.9.0).",
      warnings: [],
    });

    const onGameModsChanged = vi.fn();
    const container = renderPanel(
      <ToolsWorkspace active onGameModsChanged={onGameModsChanged} />,
    );
    await act(async () => {
      await Promise.resolve();
      await Promise.resolve();
    });

    expect(allToolsSpy).toHaveBeenCalledTimes(1);
    expect(container.textContent).toContain("Elden Ring");
    expect(container.textContent).toContain("Mod Engine 3 (me3)");
    expect(container.textContent).toContain("Warhammer 40,000: Darktide");
    expect(container.textContent).toContain("Darktide Mod Loader");
    expect(container.textContent).not.toContain("lsfg-vk");

    const installBtn = Array.from(container.querySelectorAll("button")).find(
      (b) => b.textContent === "Install",
    );
    expect(installBtn).toBeTruthy();

    await act(async () => {
      installBtn!.dispatchEvent(new MouseEvent("click", { bubbles: true }));
      await Promise.resolve();
      await Promise.resolve();
    });

    expect(installSpy).toHaveBeenCalledWith("game-er", "me3");
    expect(onGameModsChanged).toHaveBeenCalledWith("game-er");
    expect(container.textContent).toContain("Installed Mod Engine 3 (v0.9.0).");
  });
});
