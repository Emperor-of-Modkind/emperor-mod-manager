// @vitest-environment jsdom
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, describe, expect, it, vi } from "vitest";
import { renderToStaticMarkup } from "react-dom/server";
import { MobileStatusBar } from "./MobileStatusBar";
import { PairMobileModal } from "./PairMobileModal";
import { MobilePairingView } from "./MobilePairingView";
import { buildMobilePairingUri } from "./pairingQr";
import type { MobileConnectionState, MobilePairingSession } from "./types";

const invokeMock = vi.fn();

vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}));

vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(() => Promise.resolve(() => {})),
}));

vi.mock("@tauri-apps/plugin-deep-link", () => ({
  getCurrent: vi.fn(() => Promise.resolve(null)),
  onOpenUrl: vi.fn(() => Promise.resolve(() => {})),
}));

const mountedRoots: Array<{ root: Root; container: HTMLDivElement }> = [];

function mount() {
  const container = document.createElement("div");
  document.body.appendChild(container);
  const root = createRoot(container);
  mountedRoots.push({ root, container });
  return { root, container };
}

afterEach(() => {
  for (const { root, container } of mountedRoots.splice(0)) {
    act(() => {
      root.unmount();
    });
    container.remove();
  }
  vi.clearAllMocks();
});

describe("MobileStatusBar", () => {
  it("renders LAN direct connection pill", () => {
    const html = renderToStaticMarkup(
      <MobileStatusBar
        state={{
          paired: true,
          desktop_name: "Gaming-PC",
          desktop_peer_id: "peer-1",
          mode: "lan_direct",
          last_synced_at: "2026-11-23T19:00:00Z",
          last_error: null,
          allow_remote_launch: false,
        }}
      />,
    );
    expect(html).toContain("Connected · LAN (Gaming-PC)");
    expect(html).toContain("mode-lan_direct");
  });

  it("renders iroh relay and offline cached states", () => {
    const relayHtml = renderToStaticMarkup(
      <MobileStatusBar
        state={{
          paired: true,
          desktop_name: "Gaming-PC",
          desktop_peer_id: "peer-1",
          mode: "iroh_relay",
          last_synced_at: null,
          last_error: null,
          allow_remote_launch: true,
        }}
      />,
    );
    expect(relayHtml).toContain("Connected · Relay (Gaming-PC)");

    const offlineHtml = renderToStaticMarkup(
      <MobileStatusBar
        state={{
          paired: true,
          desktop_name: "Gaming-PC",
          desktop_peer_id: "peer-1",
          mode: "disconnected",
          last_synced_at: null,
          last_error: "unreachable",
          allow_remote_launch: false,
        }}
      />,
    );
    expect(offlineHtml).toContain("Offline · Cached");
  });

  it("renders nothing when unpaired", () => {
    const html = renderToStaticMarkup(
      <MobileStatusBar
        state={{
          paired: false,
          desktop_name: null,
          desktop_peer_id: null,
          mode: "disconnected",
          last_synced_at: null,
          last_error: null,
          allow_remote_launch: false,
        }}
      />,
    );
    expect(html).toBe("");
  });
});

describe("PairMobileModal", () => {
  it("renders scannable QR SVG alongside 6-digit pairing code", async () => {
    const session: MobilePairingSession = {
      code: "482-917",
      expires_at: "2026-12-02T06:00:00Z",
      ttl_secs: 300,
      host_name: "Gaming-PC",
      desktop_endpoint_id:
        "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef",
      lan_addrs: ["192.168.1.42:54321"],
      remaining_attempts: 5,
    };

    invokeMock.mockImplementation((cmd: string) => {
      if (cmd === "start_mobile_pairing") return Promise.resolve(session);
      if (cmd === "cancel_mobile_pairing") return Promise.resolve();
      return Promise.resolve(null);
    });

    const { root } = mount();
    await act(async () => {
      root.render(<PairMobileModal onClose={() => {}} />);
    });

    expect(document.body.textContent).toContain("482-917");
    expect(document.body.textContent).toContain("LAN: 192.168.1.42:54321");
    const svg = document.body.querySelector("svg.pair-mobile-qr-svg");
    expect(svg).not.toBeNull();
    const path = svg?.querySelector("path");
    expect(path?.getAttribute("d")).toContain("M");
  });
});

describe("MobilePairingView QR scan", () => {
  it("scans a pairing QR code and automatically invokes pair_with_desktop", async () => {
    const endpointId =
      "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
    const uri = buildMobilePairingUri({
      desktop_endpoint_id: endpointId,
      code: "482-917",
      lan_addrs: ["192.168.1.42:54321"],
      host_name: "Gaming-PC",
    });
    const pairedState: MobileConnectionState = {
      paired: true,
      desktop_name: "Gaming-PC",
      desktop_peer_id: endpointId,
      mode: "lan_direct",
      last_synced_at: "2026-12-02T05:30:00Z",
      last_error: null,
      allow_remote_launch: false,
    };

    invokeMock.mockImplementation((cmd: string) => {
      if (cmd === "discover_lan_desktops") return Promise.resolve([]);
      if (cmd === "scan_pairing_qr") return Promise.resolve(uri);
      if (cmd === "pair_with_desktop") return Promise.resolve(pairedState);
      return Promise.resolve(null);
    });

    const onPaired = vi.fn();
    const { root, container } = mount();
    await act(async () => {
      root.render(<MobilePairingView onPaired={onPaired} />);
    });

    const scanBtn = container.querySelector<HTMLButtonElement>(
      "button.mobile-scan-qr-btn",
    );
    expect(scanBtn).not.toBeNull();

    await act(async () => {
      scanBtn!.click();
    });

    expect(invokeMock).toHaveBeenCalledWith("scan_pairing_qr");
    expect(invokeMock).toHaveBeenCalledWith(
      "pair_with_desktop",
      expect.objectContaining({
        desktopEndpointId: endpointId,
        lanAddrs: ["192.168.1.42:54321"],
        code: "482917",
      }),
    );
    expect(onPaired).toHaveBeenCalledWith(pairedState);
  });
});
