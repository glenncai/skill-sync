/// <reference types="node" />
import { cleanup, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { StatusDock } from "@/components/AppChrome";
import { readFileSync } from "node:fs";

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
    stylesheet = document.createElement("style");
    stylesheet.textContent = styles;
    document.head.append(stylesheet);
  });

  afterEach(() => {
    cleanup();
    stylesheet.remove();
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
