import { useCallback, useEffect, useRef, useState } from "react";
import { getCurrent, onOpenUrl } from "@tauri-apps/plugin-deep-link";
import { FontAwesomeIcon } from "@fortawesome/react-fontawesome";
import {
  faDesktop,
  faQrcode,
  faRotateRight,
  faWifi,
} from "@fortawesome/free-solid-svg-icons";
import { api } from "./api";
import { parseMobilePairingUri, type ParsedMobilePairingQr } from "./pairingQr";
import type { DiscoveredDesktop, MobileConnectionState } from "./types";
import appLogo from "./assets/app-logo.svg";

type MobilePairingViewProps = {
  onPaired: (state: MobileConnectionState) => void;
};

export function MobilePairingView({ onPaired }: MobilePairingViewProps) {
  const [desktops, setDesktops] = useState<DiscoveredDesktop[]>([]);
  const [scanning, setScanning] = useState<boolean>(false);
  const [qrScanning, setQrScanning] = useState<boolean>(false);
  const [selected, setSelected] = useState<DiscoveredDesktop | null>(null);
  const [manualMode, setManualMode] = useState<boolean>(false);
  const [manualEndpointId, setManualEndpointId] = useState<string>("");
  const [manualLanAddr, setManualLanAddr] = useState<string>("");
  const [code, setCode] = useState<string>("");
  const [submitting, setSubmitting] = useState<boolean>(false);
  const [pairingTargetName, setPairingTargetName] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const submittingRef = useRef<boolean>(false);
  const lastDeepLinkRef = useRef<string | null>(null);

  const scan = useCallback(async () => {
    setScanning(true);
    setError(null);
    try {
      const found = await api.discoverLanDesktops();
      setDesktops(found);
      if (found.length === 1 && found[0].pairing_active) {
        setSelected(found[0]);
      }
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    } finally {
      setScanning(false);
    }
  }, []);

  useEffect(() => {
    void scan();
  }, [scan]);

  const executePair = useCallback(
    async (args: {
      desktopEndpointId: string;
      lanAddrs: string[];
      code: string;
      hostName?: string | null;
      fallbackToManualOnError?: boolean;
    }) => {
      if (submittingRef.current) return;
      submittingRef.current = true;
      setSubmitting(true);
      setPairingTargetName(args.hostName ?? null);
      setError(null);
      try {
        const state = await api.pairWithDesktop({
          desktopEndpointId: args.desktopEndpointId,
          lanAddrs: args.lanAddrs,
          code: args.code,
          deviceName: "Android Companion",
          deviceModel: navigator.userAgent.includes("Android")
            ? "Android"
            : "Mobile",
        });
        onPaired(state);
      } catch (err) {
        if (args.fallbackToManualOnError) {
          setManualMode(true);
          setManualEndpointId(args.desktopEndpointId);
          setManualLanAddr(args.lanAddrs[0] ?? "");
          setCode(
            args.code.length === 6
              ? `${args.code.slice(0, 3)}-${args.code.slice(3)}`
              : args.code,
          );
        }
        setError(err instanceof Error ? err.message : String(err));
      } finally {
        submittingRef.current = false;
        setSubmitting(false);
        setPairingTargetName(null);
      }
    },
    [onPaired],
  );

  const handleParsedQr = useCallback(
    async (parsed: ParsedMobilePairingQr) => {
      await executePair({
        desktopEndpointId: parsed.desktopEndpointId,
        lanAddrs: parsed.lanAddrs,
        code: parsed.code,
        hostName: parsed.hostName,
        fallbackToManualOnError: true,
      });
    },
    [executePair],
  );

  const handleScanQr = useCallback(async () => {
    if (qrScanning || submittingRef.current) return;
    setQrScanning(true);
    setError(null);
    try {
      const raw = await api.scanPairingQr();
      if (!raw) {
        return;
      }
      const parsed = parseMobilePairingUri(raw);
      if (!parsed) {
        setError(
          "That QR code is not an Emperor Mod Manager pairing code. Open Settings → Mobile Companion → Pair Mobile Device on your PC.",
        );
        return;
      }
      await handleParsedQr(parsed);
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setQrScanning(false);
    }
  }, [qrScanning, handleParsedQr]);

  // Auto-pair if launched or resumed via Android system camera scanning `emperor://pair?...`
  useEffect(() => {
    let active = true;
    let unlisten: (() => void) | null = null;

    const handleUrls = (urls: string[] | null | undefined) => {
      if (!active || !urls || urls.length === 0) return;
      for (const rawUrl of urls) {
        if (lastDeepLinkRef.current === rawUrl) continue;
        const parsed = parseMobilePairingUri(rawUrl);
        if (parsed) {
          lastDeepLinkRef.current = rawUrl;
          void handleParsedQr(parsed);
          return;
        }
      }
    };

    getCurrent()
      .then((urls) => handleUrls(urls))
      .catch(() => {});

    onOpenUrl((urls) => handleUrls(urls))
      .then((fn) => {
        if (active) unlisten = fn;
        else fn();
      })
      .catch(() => {});

    return () => {
      active = false;
      unlisten?.();
    };
  }, [handleParsedQr]);

  async function submitPair(e: React.FormEvent) {
    e.preventDefault();
    const digits = code.replace(/\D/g, "");
    if (digits.length !== 6) {
      setError("Enter the 6-digit code shown on your desktop.");
      return;
    }

    const endpointId = manualMode
      ? manualEndpointId.trim()
      : selected?.desktop_endpoint_id ?? "";
    const lanAddrs = manualMode
      ? manualLanAddr.trim()
        ? [manualLanAddr.trim()]
        : []
      : selected?.lan_addrs ?? [];

    if (!endpointId) {
      setError("Select a desktop or enter its endpoint ID.");
      return;
    }

    await executePair({
      desktopEndpointId: endpointId,
      lanAddrs,
      code: digits,
      hostName: manualMode ? null : selected?.host_name ?? null,
    });
  }

  function handleEndpointInputChange(value: string) {
    const parsed = parseMobilePairingUri(value);
    if (parsed) {
      setManualEndpointId(parsed.desktopEndpointId);
      setManualLanAddr(parsed.lanAddrs[0] ?? "");
      setCode(`${parsed.code.slice(0, 3)}-${parsed.code.slice(3)}`);
      setError(null);
      return;
    }
    setManualEndpointId(value);
  }

  return (
    <div className="mobile-pairing-screen">
      <div className="mobile-pairing-card">
        <div className="mobile-pairing-header">
          <div
            className="brand mobile-pairing-logo"
            role="img"
            aria-label="Emperor Mod Manager"
            style={{ "--brand-mask": `url(${appLogo})` } as React.CSSProperties}
          />
          <span className="mobile-pairing-badge">
            <FontAwesomeIcon icon={faWifi} /> Companion Pairing
          </span>
          <h2>Pair with Desktop</h2>
          <p className="muted">
            On your PC, open <strong>Settings → Mobile Companion → Pair Mobile Device</strong>{" "}
            and scan the QR code or enter the 6-digit code.
          </p>
        </div>

        <button
          type="button"
          className="primary mobile-scan-qr-btn"
          onClick={() => void handleScanQr()}
          disabled={qrScanning || submitting}
        >
          <FontAwesomeIcon icon={faQrcode} />{" "}
          {qrScanning
            ? "Opening Camera…"
            : submitting && pairingTargetName
              ? `Pairing with ${pairingTargetName}…`
              : "Scan QR Code"}
        </button>

        <div className="mobile-pairing-divider" aria-hidden="true">
          <span>or pair on Wi-Fi</span>
        </div>

        {!manualMode && (
          <div className="mobile-pairing-discovery">
            <div className="mobile-pairing-discovery-bar">
              <span>Desktops on Wi-Fi</span>
              <button type="button" onClick={() => void scan()} disabled={scanning}>
                <FontAwesomeIcon icon={faRotateRight} spin={scanning} />{" "}
                {scanning ? "Scanning…" : "Rescan"}
              </button>
            </div>

            {desktops.length === 0 ? (
              <p className="muted">
                {scanning
                  ? "Looking for Emperor Mod Manager on your local network…"
                  : "No desktops detected yet. Make sure both devices are on the same Wi-Fi and the pairing modal is open."}
              </p>
            ) : (
              <div className="mobile-desktop-list">
                {desktops.map((desk) => (
                  <button
                    key={desk.desktop_endpoint_id}
                    type="button"
                    className={`mobile-desktop-item${
                      selected?.desktop_endpoint_id === desk.desktop_endpoint_id
                        ? " selected"
                        : ""
                    }`}
                    onClick={() => setSelected(desk)}
                  >
                    <FontAwesomeIcon icon={faDesktop} />
                    <div>
                      <strong>{desk.host_name}</strong>
                      <div className="muted">
                        {desk.pairing_active
                          ? "Ready to pair"
                          : "Open pairing modal on desktop"}
                      </div>
                    </div>
                  </button>
                ))}
              </div>
            )}
          </div>
        )}

        <button
          type="button"
          className="link-button"
          onClick={() => setManualMode((v) => !v)}
        >
          {manualMode ? "Back to automatic Wi-Fi discovery" : "Enter desktop address manually"}
        </button>

        <form className="mobile-pairing-form" onSubmit={(e) => void submitPair(e)}>
          {manualMode && (
            <>
              <label>
                Desktop Endpoint ID
                <input
                  type="text"
                  value={manualEndpointId}
                  onChange={(e) => handleEndpointInputChange(e.target.value)}
                  placeholder="Paste endpoint ID or emperor://pair link"
                />
              </label>
              <label>
                Desktop LAN IP:Port
                <input
                  type="text"
                  value={manualLanAddr}
                  onChange={(e) => setManualLanAddr(e.target.value)}
                  placeholder="192.168.1.42:12345"
                />
              </label>
            </>
          )}

          <label>
            6-Digit Pairing Code
            <input
              type="text"
              inputMode="numeric"
              autoComplete="one-time-code"
              maxLength={7}
              value={code}
              onChange={(e) => setCode(e.target.value)}
              placeholder="482-917"
              className="mobile-code-input"
            />
          </label>

          {error && (
            <p className="pair-mobile-warning" role="alert">
              {error}
            </p>
          )}

          <button
            type="submit"
            className="primary mobile-pair-submit"
            disabled={submitting || (!manualMode && !selected)}
          >
            {submitting
              ? pairingTargetName
                ? `Pairing with ${pairingTargetName}…`
                : "Pairing & Syncing…"
              : "Pair Device"}
          </button>
        </form>
      </div>
    </div>
  );
}
