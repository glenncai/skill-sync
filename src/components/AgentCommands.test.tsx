import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import AgentCommands from "@/components/AgentCommands";
import type { CommandAgent, CommandsView } from "@/types";

const agents = [
  { agent: "opencode", label: "OpenCode" },
  { agent: "qoder", label: "Qoder" },
] satisfies { agent: CommandAgent; label: string }[];

function commands(agent: CommandAgent): CommandsView {
  return {
    agent,
    sourcePath: `/library/commands/${agent}`,
    link: {
      target: agent,
      kind: "not_linked",
      destination: `/config/${agent}/commands`,
    },
    items: [{ name: "review", description: "Review changes", sourcePath: "/library/review.md" }],
    error: null,
  };
}

describe.each(agents)("$label commands", ({ agent, label }) => {
  afterEach(cleanup);

  it("disables linking while another operation is in progress", () => {
    const onChange = vi.fn();
    render(
      <AgentCommands commands={commands(agent)} busy repositoryAvailable onChange={onChange} />,
    );
    const toggle = screen.getByRole<HTMLButtonElement>("switch", { name: `${label} commands` });
    expect(toggle.disabled).toBe(true);
    fireEvent.click(toggle);
    expect(onChange).not.toHaveBeenCalled();
  });

  it("keeps broken-link removal available when the source cannot be read", () => {
    const initial = commands(agent);
    const onChange = vi.fn();
    render(
      <AgentCommands
        commands={{
          ...initial,
          items: [],
          link: { ...initial.link, kind: "broken" },
          error: { code: "invalid_commands", message: "Commands could not be loaded." },
        }}
        busy={false}
        repositoryAvailable={false}
        onChange={onChange}
      />,
    );
    expect(screen.getByRole("alert").textContent).toContain("Commands could not be loaded.");
    const remove = screen.getByRole<HTMLButtonElement>("button", {
      name: `Remove ${label} commands link`,
    });
    expect(remove.disabled).toBe(false);
    fireEvent.click(remove);
    expect(onChange).toHaveBeenCalledExactlyOnceWith(false);
  });
});
