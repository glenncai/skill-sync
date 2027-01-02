/// <reference types="node" />
import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { AppHeader, StatusDock } from "@/components/AppChrome";
import { readFileSync } from "node:fs";
import { openUrl } from "@tauri-apps/plugin-opener";

vi.mock("@tauri-apps/plugin-opener", () => ({ openUrl: vi.fn() }));
const openUrlMock = vi.mocked(openUrl);

const styles = readFileSync("src/App.css", "utf8");

const initial = {
  operation: null,
  completed: null,
  error: null,
  verified: true,
  cancel: undefined,
};

describe("application chrome styles", () => {
  let stylesheet: HTMLStyleElement;

  beforeEach(() => {
    openUrlMock.mockReset();
    openUrlMock.mockResolvedValue(undefined);
    stylesheet = document.createElement("style");
    stylesheet.textContent = styles;
    document.head.append(stylesheet);
  });

  afterEach(() => {
    cleanup();
    stylesheet.remove();
  });

  it("renders SVG branding and opens only the project repository in the system browser", async () => {
    let finish!: () => void;
    const pending = new Promise<void>((resolve) => {
      finish = resolve;
    });
    openUrlMock.mockReturnValueOnce(pending);
    const { container } = render(<AppHeader />);
    const button = screen.getByRole<HTMLButtonElement>("button", {
      name: "Open Skill Sync on GitHub",
    });
    expect(container.querySelector(".brand img")?.getAttribute("src")).toBe("/skill-sync-icon.svg");
    expect(button.querySelector("img")?.getAttribute("src")).toBe("/github-mark.svg");
    fireEvent.click(button);
    expect(openUrlMock).toHaveBeenCalledExactlyOnceWith("https://github.com/glenncai/skill-sync");
    expect(button.disabled).toBe(true);
    await act(async () => {
      finish();
      await pending;
    });
    expect(button.disabled).toBe(false);
    expect(screen.queryByRole("alert")).toBeNull();
    expect(JSON.parse(readFileSync("src-tauri/capabilities/default.json", "utf8"))).toMatchObject({
      permissions: [
        "core:default",
        "dialog:default",
        {
          identifier: "opener:allow-open-url",
          allow: [{ url: "https://github.com/glenncai/skill-sync" }],
        },
      ],
    });
  });

  it("shows a recoverable error if the system browser cannot be opened", async () => {
    openUrlMock.mockRejectedValueOnce(new Error("Browser unavailable"));
    render(<AppHeader />);
    const button = screen.getByRole<HTMLButtonElement>("button", {
      name: "Open Skill Sync on GitHub",
    });
    fireEvent.click(button);
    expect((await screen.findByRole("alert")).textContent).toContain("Could not open GitHub");
    expect(button.disabled).toBe(false);
    fireEvent.click(button);
    await waitFor(() => expect(screen.queryByRole("alert")).toBeNull());
    expect(openUrlMock).toHaveBeenCalledTimes(2);
  });

  it("aligns status icons and text and distinguishes success, progress, checking and errors", () => {
    const { rerender } = render(<StatusDock {...initial} completed="refresh" />);
    const footer = screen.getByLabelText("Application status");

    function expectStatus(role: "status" | "alert", label: string, color: string) {
      const status = screen.getByRole(role);
      expect(status.textContent).toContain(label);
      const computed = getComputedStyle(status);
      expect(computed.display).toBe("flex");
      expect(computed.alignItems).toBe("center");
      expect(computed.gap).toBe("8px");
      expect(computed.color).toBe(color);
      const icon = status.querySelector("svg");
      expect(icon?.getAttribute("width")).toBe("16");
      expect(icon?.getAttribute("height")).toBe("16");
      expect(screen.getByLabelText("Application status")).toBe(footer);
    }

    expectStatus("status", "Up to date", "var(--positive)");
    rerender(<StatusDock {...initial} operation="refresh" verified={false} />);
    expectStatus("status", "Refreshing Skill Sync…", "var(--accent)");
    rerender(<StatusDock {...initial} verified={false} />);
    expectStatus("status", "Checking state…", "var(--muted)");
    rerender(<StatusDock {...initial} error={{ code: "test", message: "Refresh failed" }} />);
    expectStatus("alert", "Refresh failed", "var(--danger)");
  });

  it("centers setup in the remaining scroll region without centering the workspace", () => {
    const { container } = render(
      <div className="app-scroll">
        <div className="setup">Welcome</div>
        <div className="workspace">Workspace</div>
      </div>,
    );
    const scroll = container.querySelector(".app-scroll")!;
    const setup = container.querySelector(".setup")!;
    const workspace = container.querySelector(".workspace")!;
    expect(getComputedStyle(scroll).scrollbarGutter).toBe("stable both-edges");
    expect(getComputedStyle(setup).minHeight).toBe("100%");
    expect(getComputedStyle(setup).alignContent).toBe("center");
    expect(getComputedStyle(setup).paddingBlock).toBe("32px");
    expect(getComputedStyle(workspace).alignContent).not.toBe("center");
  });
});
