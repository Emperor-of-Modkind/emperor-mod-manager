import { describe, expect, it } from "vitest";
import {
  buildMobilePairingUri,
  buildQrSvgData,
  parseMobilePairingUri,
} from "./pairingQr";

describe("pairingQr", () => {
  const sampleEndpointId =
    "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

  it("round-trips a desktop pairing session URI", () => {
    const uri = buildMobilePairingUri({
      desktop_endpoint_id: sampleEndpointId,
      code: "482-917",
      lan_addrs: ["192.168.1.42:54321", "10.0.0.5:54321"],
      host_name: "Gaming PC",
    });

    expect(uri.startsWith("emperor://pair?")).toBe(true);
    const parsed = parseMobilePairingUri(uri);
    expect(parsed).toEqual({
      desktopEndpointId: sampleEndpointId,
      code: "482917",
      lanAddrs: ["192.168.1.42:54321", "10.0.0.5:54321"],
      hostName: "Gaming PC",
    });
  });

  it("prioritizes IPv4 LAN addresses and caps at 4 entries", () => {
    const uri = buildMobilePairingUri({
      desktop_endpoint_id: sampleEndpointId,
      code: "123456",
      lan_addrs: [
        "[fe80::1]:54321",
        "192.168.1.10:54321",
        "192.168.1.10:54321",
        "10.0.0.2:54321",
        "172.16.0.3:54321",
        "192.168.50.4:54321",
        "192.168.50.5:54321",
      ],
      host_name: "Desk",
    });

    const parsed = parseMobilePairingUri(uri);
    expect(parsed?.lanAddrs).toEqual([
      "192.168.1.10:54321",
      "10.0.0.2:54321",
      "172.16.0.3:54321",
      "192.168.50.4:54321",
    ]);
  });

  it("supports triple-slash emperor:///pair and IPv6 socket addresses", () => {
    const parsed = parseMobilePairingUri(
      `emperor:///pair?v=1&id=${sampleEndpointId}&code=000-123&lan=%5Bfe80%3A%3A1%5D%3A54321`,
    );
    expect(parsed).toEqual({
      desktopEndpointId: sampleEndpointId,
      code: "000123",
      lanAddrs: ["[fe80::1]:54321"],
      hostName: null,
    });
  });

  it("rejects non-pairing URIs and invalid payloads", () => {
    expect(parseMobilePairingUri("https://example.com")).toBeNull();
    expect(parseMobilePairingUri("emperor://mod/nexus/skyrim/123")).toBeNull();
    expect(parseMobilePairingUri("emperor://pair?id=abc&code=12345")).toBeNull();
    expect(parseMobilePairingUri("emperor://pair?code=123456")).toBeNull();
    expect(
      parseMobilePairingUri("emperor://pair?id=has%20space&code=123456"),
    ).toBeNull();
  });

  it("filters out malformed LAN addresses while keeping valid ones", () => {
    const parsed = parseMobilePairingUri(
      `emperor://pair?id=${sampleEndpointId}&code=654321&lan=not-an-addr,192.168.1.9:99999,192.168.1.9:4321`,
    );
    expect(parsed?.lanAddrs).toEqual(["192.168.1.9:4321"]);
  });

  it("builds a non-empty SVG path for the pairing URI", () => {
    const uri = buildMobilePairingUri({
      desktop_endpoint_id: sampleEndpointId,
      code: "482-917",
      lan_addrs: ["192.168.1.42:54321"],
      host_name: "Gaming-PC",
    });
    const svg = buildQrSvgData(uri);
    expect(svg.size).toBeGreaterThan(25);
    expect(svg.path).toContain("M");
    expect(svg.path).toContain("z");
  });
});
