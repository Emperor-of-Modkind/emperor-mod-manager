import { act, useState } from "react";
import { createRoot, type Root } from "react-dom/client";
import { describe, expect, it } from "vitest";

import { SteamCmdSetupModal } from "./SteamCmdSetupModal";
import type { SteamCmdLoginResult, SteamCmdStatus } from "./types";

function setInputValue(input: HTMLInputElement, value: string) {
  const setter = Object.getOwnPropertyDescriptor(
    window.HTMLInputElement.prototype,
    "value",
  )?.set;
  setter?.call(input, value);
  input.dispatchEvent(new Event("input", { bubbles: true }));
}

describe("SteamCmdSetupModal", () => {
  it("prompts to install SteamCMD before connecting an account", async () => {
    const host = document.createElement("div");
    document.body.appendChild(host);
    const root: Root = createRoot(host);
    let installedCalled = false;

    await act(async () => {
      root.render(
        <SteamCmdSetupModal
          status={{ installed: false, path: null, source: null, username: null }}
          onClose={() => {}}
          onInstall={async () => {
            installedCalled = true;
          }}
          onSavePath={async () => {}}
          onLogin={async () => ({ kind: "failed", message: "not installed" })}
          onCancelLogin={async () => {}}
          onTestSession={async () => ({ kind: "failed", message: "not installed" })}
          onLogout={async () => {}}
        />,
      );
    });

    expect(document.body.textContent).toContain("Not installed");
    expect(document.body.textContent).toContain(
      "Install SteamCMD in Step 1 to connect an account.",
    );
    const installBtn = [...document.querySelectorAll("button")].find(
      (b) => b.textContent === "Install SteamCMD",
    ) as HTMLButtonElement;
    expect(installBtn).toBeDefined();
    await act(async () => {
      installBtn.click();
    });
    expect(installedCalled).toBe(true);

    await act(async () => {
      root.unmount();
    });
    host.remove();
  });

  it("handles needs_guard_code and completes sign-in with Steam Guard code", async () => {
    const host = document.createElement("div");
    document.body.appendChild(host);
    const root: Root = createRoot(host);
    const calls: Array<{ username: string; password: string; guardCode?: string | null }> = [];

    function Harness() {
      const [status, setStatus] = useState<SteamCmdStatus>({
        installed: true,
        path: "/data/tools/steamcmd/steamcmd.sh",
        source: "managed",
        username: null,
      });
      return (
        <SteamCmdSetupModal
          status={status}
          onClose={() => {}}
          onInstall={async () => status}
          onSavePath={async () => status}
          onLogin={async (args): Promise<SteamCmdLoginResult> => {
            calls.push(args);
            if (!args.guardCode) {
              return {
                kind: "needs_guard_code",
                message: "Steam requires a 5-character Steam Guard code.",
              };
            }
            const next: SteamCmdStatus = { ...status, username: args.username };
            setStatus(next);
            return { kind: "success", status: next };
          }}
          onCancelLogin={async () => {}}
          onTestSession={async () => ({ kind: "success", status })}
          onLogout={async () => status}
        />
      );
    }

    await act(async () => {
      root.render(<Harness />);
    });

    const userInput = document.querySelector(
      'input[placeholder="Steam account name"]',
    ) as HTMLInputElement;
    const passInput = document.querySelector(
      'input[placeholder="Password (used once, never stored)"]',
    ) as HTMLInputElement;
    await act(async () => {
      setInputValue(userInput, "alice");
      setInputValue(passInput, "hunter2");
    });

    const submitBtn = [...document.querySelectorAll("button")].find(
      (b) => b.textContent === "Sign in to SteamCMD",
    ) as HTMLButtonElement;
    await act(async () => {
      submitBtn.click();
    });

    expect(calls).toHaveLength(1);
    expect(document.body.textContent).toContain("Steam requires a 5-character Steam Guard code.");

    const guardInput = document.querySelector(
      'input[placeholder="5-character code (e.g. AB12C)"]',
    ) as HTMLInputElement;
    await act(async () => {
      setInputValue(guardInput, "ab12c");
    });

    const verifyBtn = [...document.querySelectorAll("button")].find(
      (b) => b.textContent === "Verify & Sign in",
    ) as HTMLButtonElement;
    expect(verifyBtn).toBeDefined();
    await act(async () => {
      verifyBtn.click();
    });

    expect(calls).toHaveLength(2);
    expect(calls[1].guardCode).toBe("AB12C");
    expect(document.body.textContent).toContain("Signed in as alice");

    await act(async () => {
      root.unmount();
    });
    host.remove();
  });

  it("supports testing cached session and signing out when connected", async () => {
    const host = document.createElement("div");
    document.body.appendChild(host);
    const root: Root = createRoot(host);
    let tested = false;
    let loggedOut = false;

    function Harness() {
      const [status, setStatus] = useState<SteamCmdStatus>({
        installed: true,
        path: "/data/tools/steamcmd/steamcmd.sh",
        source: "managed",
        username: "alice",
      });
      return (
        <SteamCmdSetupModal
          status={status}
          onClose={() => {}}
          onInstall={async () => status}
          onSavePath={async () => status}
          onLogin={async () => ({ kind: "success", status })}
          onCancelLogin={async () => {}}
          onTestSession={async () => {
            tested = true;
            return { kind: "success", status };
          }}
          onLogout={async () => {
            loggedOut = true;
            const next = { ...status, username: null };
            setStatus(next);
            return next;
          }}
        />
      );
    }

    await act(async () => {
      root.render(<Harness />);
    });

    const testBtn = [...document.querySelectorAll("button")].find(
      (b) => b.textContent === "Test connection",
    ) as HTMLButtonElement;
    await act(async () => {
      testBtn.click();
    });
    expect(tested).toBe(true);
    expect(document.body.textContent).toContain("Cached SteamCMD session for alice is active.");

    const signOutBtn = [...document.querySelectorAll("button")].find(
      (b) => b.textContent === "Sign out",
    ) as HTMLButtonElement;
    await act(async () => {
      signOutBtn.click();
    });
    expect(loggedOut).toBe(true);
    expect(document.body.textContent).toContain("Sign in to SteamCMD");

    await act(async () => {
      root.unmount();
    });
    host.remove();
  });
});
