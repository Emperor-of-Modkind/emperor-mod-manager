import { encode } from "uqr";
import type { MobilePairingSession } from "./types";

export const PAIRING_QR_VERSION = "1";
const MAX_QR_LAN_ADDRS = 4;
const MAX_QR_HOST_LEN = 48;

export type ParsedMobilePairingQr = {
  desktopEndpointId: string;
  code: string;
  lanAddrs: string[];
  hostName: string | null;
};

function isIpv4SocketAddr(addr: string): boolean {
  return /^\d{1,3}(?:\.\d{1,3}){3}:\d{1,5}$/.test(addr);
}

function isValidSocketAddrShape(addr: string): boolean {
  if (isIpv4SocketAddr(addr)) {
    const port = Number(addr.slice(addr.lastIndexOf(":") + 1));
    return port >= 1 && port <= 65535;
  }
  const v6Match = /^\[([0-9a-fA-F:]+)\]:(\d{1,5})$/.exec(addr);
  if (v6Match) {
    const port = Number(v6Match[2]);
    return port >= 1 && port <= 65535;
  }
  return false;
}

/**
 * Build a compact `emperor://pair?...` URI suitable for encoding in a QR code
 * and launching via Android deep-link intent or in-app QR scanner.
 */
export function buildMobilePairingUri(
  session: Pick<
    MobilePairingSession,
    "desktop_endpoint_id" | "code" | "lan_addrs" | "host_name"
  >,
): string {
  const endpointId = session.desktop_endpoint_id.trim();
  const digits = session.code.replace(/\D/g, "");
  const uniqueAddrs = Array.from(
    new Set(session.lan_addrs.map((a) => a.trim()).filter(Boolean)),
  );
  // Prioritize IPv4 LAN addresses first since they are the most reliable across
  // consumer Wi-Fi routers and Android devices, then cap count for QR clarity.
  const orderedAddrs = [
    ...uniqueAddrs.filter(isIpv4SocketAddr),
    ...uniqueAddrs.filter((a) => !isIpv4SocketAddr(a)),
  ].slice(0, MAX_QR_LAN_ADDRS);

  const params = new URLSearchParams();
  params.set("v", PAIRING_QR_VERSION);
  params.set("id", endpointId);
  params.set("code", digits);
  if (orderedAddrs.length > 0) {
    params.set("lan", orderedAddrs.join(","));
  }
  const host = session.host_name.trim().slice(0, MAX_QR_HOST_LEN);
  if (host) {
    params.set("host", host);
  }
  return `emperor://pair?${params.toString()}`;
}

/**
 * Parse an `emperor://pair?...` (or `emperor:///pair?...`) URI scanned from a
 * desktop pairing QR code or opened via Android system camera deep link.
 */
export function parseMobilePairingUri(raw: string): ParsedMobilePairingQr | null {
  const trimmed = raw.trim();
  if (!/^emperor:\/\//i.test(trimmed)) {
    return null;
  }
  let url: URL;
  try {
    url = new URL(trimmed);
  } catch {
    return null;
  }
  if (url.protocol.toLowerCase() !== "emperor:") {
    return null;
  }

  const host = url.hostname.toLowerCase();
  const pathname = url.pathname.replace(/^\/+|\/+$/g, "").toLowerCase();
  const isPairRoute =
    (host === "pair" && pathname === "") ||
    (host === "" && pathname === "pair");
  if (!isPairRoute) {
    return null;
  }

  const desktopEndpointId = (url.searchParams.get("id") ?? "").trim();
  if (
    !desktopEndpointId ||
    desktopEndpointId.length > 128 ||
    /\s/.test(desktopEndpointId)
  ) {
    return null;
  }

  const rawCode = (url.searchParams.get("code") ?? "").replace(/\D/g, "");
  if (rawCode.length !== 6) {
    return null;
  }

  const lanParams = url.searchParams.getAll("lan");
  const lanAddrs = Array.from(
    new Set(
      lanParams
        .flatMap((entry) => entry.split(","))
        .map((s) => s.trim())
        .filter((s) => s.length > 0 && isValidSocketAddrShape(s)),
    ),
  );

  const rawHost = (url.searchParams.get("host") ?? "").trim().slice(0, MAX_QR_HOST_LEN);
  return {
    desktopEndpointId,
    code: rawCode,
    lanAddrs,
    hostName: rawHost || null,
  };
}

export type QrSvgData = {
  size: number;
  path: string;
};

/**
 * Encode `value` into a QR matrix and return a single merged SVG path string
 * (`size x size` viewBox) for crisp, minimal-DOM rendering in React.
 */
export function buildQrSvgData(value: string): QrSvgData {
  const qr = encode(value, { ecc: "M", border: 2 });
  const commands: string[] = [];
  for (let y = 0; y < qr.size; y++) {
    const row = qr.data[y];
    let x = 0;
    while (x < qr.size) {
      if (!row[x]) {
        x++;
        continue;
      }
      const start = x;
      while (x < qr.size && row[x]) {
        x++;
      }
      const width = x - start;
      commands.push(`M${start} ${y}h${width}v1h-${width}z`);
    }
  }
  return {
    size: qr.size,
    path: commands.join(""),
  };
}
