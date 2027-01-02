import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import App from "@/App";
import type { AppSnapshot, CommandsView } from "@/types";

vi.mock("@tauri-apps/api/core", () => ({
  invoke: vi.fn(),
  Channel: class {
    constructor(readonly onmessage: (id: number | null) => void) {}
  },
}));

vi.mock("@tauri-apps/plugin-dialog", () => ({
  open: vi.fn(),
}));

const invokeMock = vi.mocked(invoke);
const dialogMock = vi.mocked(open);

function commands(overrides: Partial<CommandsView> = {}): CommandsView {
  return {
    agent: "opencode",
    sourcePath: "/library/commands/opencode",
    link: { target: "opencode", kind: "not_linked", destination: "/config/opencode/commands" },
    items: [
      {
        name: "review-diff",
        sourcePath: "/library/commands/opencode/review-diff.md",
        description: "Review changes",
      },
    ],
    error: null,
    ...overrides,
  };
}

function snapshot(overrides: Partial<AppSnapshot> = {}): AppSnapshot {
  return {
    git: {
      executable: "/usr/bin/git",
      version: "git version 2.50.0",
    },
    repository: {
      path: "/skills",
      remoteDisplay: "git@github.com:team/agent-skills.git",
      pushDestinations: ["git@github.com:team/agent-skills.git"],
      branch: "main",
      dirty: false,
      changedFileCount: 0,
      ahead: 0,
      behind: 0,
    },
    targets: [
      {
        id: "agents",
        label: "Shared agents",
        root: "/home/user/.agents/skills",
        hint: "Shared skill directory",
        custom: false,
        canLink: true,
      },
      {
        id: "claude_code",
        label: "Claude Code",
        root: "/home/user/.claude/skills",
        hint: "Claude skill directory",
        custom: false,
        canLink: true,
      },
      {
        id: "opencode",
        label: "OpenCode",
        root: "/home/user/.config/opencode/skills",
        hint: "OpenCode skill directory",
        custom: false,
        canLink: true,
      },
    ],
    skills: [],
    orphanLinks: [],
    commandGroups: [],
    ...overrides,
  };
}

describe("App", () => {
  afterEach(cleanup);
  beforeEach(() => {
    invokeMock.mockReset();
    dialogMock.mockReset();
  });

  it("keeps setup choices clear and preserves a clone draft across settings and refresh", async () => {
    const initial = snapshot({ repository: null });
    invokeMock.mockResolvedValueOnce(initial);
    render(<App />);
    await screen.findByText("Welcome to Skill Sync");
    expect(screen.getByText("Git detected")).toBeTruthy();
    expect(screen.queryByLabelText("Repository URL")).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: /I don't have a repository yet/ }));
    expect(screen.getByText("Create your own library")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Connect a repository" }));
    fireEvent.change(screen.getByLabelText("Repository URL"), {
      target: { value: "https://example.com/library.git" },
    });
    fireEvent.change(screen.getByLabelText("Empty local folder"), {
      target: { value: "/library" },
    });
    fireEvent.click(screen.getByRole("button", { name: "Git settings" }));
    expect(screen.getByText("Git executable")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Back to setup" }));
    fireEvent.click(screen.getByRole("button", { name: "Clone a repository" }));
    const footer = screen.getByLabelText("Application status");
    let finish!: (value: AppSnapshot) => void;
    const pending = new Promise<AppSnapshot>((resolve) => {
      finish = resolve;
    });
    invokeMock.mockReturnValueOnce(pending);
    fireEvent.click(screen.getByRole("button", { name: "Refresh Skill Sync" }));
    expect(await screen.findByText("Refreshing Skill Sync…")).toBeTruthy();
    expect(screen.getByLabelText("Application status")).toBe(footer);
    expect(screen.getByLabelText<HTMLInputElement>("Repository URL").value).toBe(
      "https://example.com/library.git",
    );
    expect(screen.getByLabelText<HTMLInputElement>("Repository URL").disabled).toBe(false);
    expect(
      screen.getByRole<HTMLButtonElement>("button", { name: "Clone repository" }).disabled,
    ).toBe(true);
    await act(async () => {
      finish(initial);
      await pending;
    });
    expect(
      screen.getByRole<HTMLButtonElement>("button", { name: "Clone repository" }).disabled,
    ).toBe(false);
    expect(screen.getByLabelText("Application status")).toBe(footer);
  });

  it("separates workspace pages and preserves agent selections when navigating", async () => {
    const unified = { globalAgents: [], projects: [], profiles: [], managedCount: 0 };
    invokeMock.mockResolvedValueOnce(snapshot({ unified }));
    render(<App />);
    const sync = await screen.findByRole("button", { name: "Agent configuration" });
    expect(sync.getAttribute("aria-current")).toBe("page");
    fireEvent.click(screen.getByRole("checkbox", { name: "Codex" }));
    fireEvent.click(screen.getByRole("button", { name: "Settings" }));
    expect(screen.getByRole("heading", { name: "Skill directories and Git" })).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Preview sync" })).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Skills & commands" }));
    expect(screen.getByRole("heading", { name: "Skills" })).toBeTruthy();
    fireEvent.click(sync);
    expect(screen.getByRole<HTMLInputElement>("checkbox", { name: "Codex" }).checked).toBe(true);
    expect(sync.getAttribute("aria-current")).toBe("page");
    expect(invokeMock).toHaveBeenCalledTimes(1);
  });

  it("explains missing Git while allowing the library setup guide", async () => {
    invokeMock.mockResolvedValueOnce(
      snapshot({ repository: null, git: { executable: null, version: null } }),
    );
    render(<App />);
    expect(await screen.findByText("Git is required")).toBeTruthy();
    expect(
      screen.getByRole<HTMLButtonElement>("button", { name: "Clone a repository" }).disabled,
    ).toBe(true);
    expect(
      screen.getByRole<HTMLButtonElement>("button", { name: "Choose Git executable" }).disabled,
    ).toBe(false);
    fireEvent.click(screen.getByRole("button", { name: /I don't have a repository yet/ }));
    expect(screen.getByText("Create your own library")).toBeTruthy();
  });

  it("filters skills by name without changing their link state", async () => {
    invokeMock.mockResolvedValueOnce(
      snapshot({
        skills: ["review-diff", "technical-writing"].map((name) => ({
          name,
          sourcePath: `/skills/${name}`,
          links: [
            {
              target: "agents",
              kind: "not_linked" as const,
              destination: `/home/user/.agents/skills/${name}`,
            },
          ],
        })),
      }),
    );
    render(<App />);
    const search = await screen.findByLabelText("Find a skill");
    fireEvent.change(search, { target: { value: "WRITING" } });
    expect(
      screen.getByRole("switch", { name: "Shared agents link for technical-writing" }),
    ).toBeTruthy();
    expect(screen.queryByRole("switch", { name: "Shared agents link for review-diff" })).toBeNull();
    fireEvent.change(search, { target: { value: "nonexistent" } });
    expect(screen.getByText("No skills match your search.")).toBeTruthy();
    expect(invokeMock).toHaveBeenCalledTimes(1);
  });

  it("previews and applies a project configuration without applying it globally", async () => {
    const project = { id: "project-1", projectId: "backend", root: "/repo", agents: [] };
    const unified = {
      globalAgents: [],
      projects: [project],
      profiles: ["backend"],
      managedCount: 0,
    } satisfies NonNullable<AppSnapshot["unified"]>;
    invokeMock.mockResolvedValueOnce(snapshot({ unified }));
    invokeMock.mockResolvedValueOnce({
      token: "preview-token",
      rows: [
        {
          resource: "AGENTS.md",
          destination: "/repo/AGENTS.md",
          action: "create",
          detail: "Create file",
          checksum: "hash",
        },
      ],
    });
    invokeMock.mockResolvedValueOnce(snapshot({ unified }));
    invokeMock.mockResolvedValueOnce(
      snapshot({
        unified: {
          ...unified,
          projects: [{ ...project, agents: ["opencode"] }],
          managedCount: 1,
        },
      }),
    );
    render(<App />);
    fireEvent.change(await screen.findByLabelText("Scope"), { target: { value: "project-1" } });
    fireEvent.click(screen.getByRole("checkbox", { name: "OpenCode" }));
    fireEvent.click(screen.getByRole("button", { name: "Preview sync" }));
    await screen.findByText("/repo/AGENTS.md");
    expect(invokeMock).toHaveBeenCalledWith("preview_sync", {
      input: { bindingId: "project-1", agents: ["opencode"] },
    });
    await waitFor(() =>
      expect(screen.getByRole<HTMLButtonElement>("button", { name: "Apply sync" }).disabled).toBe(
        false,
      ),
    );
    fireEvent.click(screen.getByRole("button", { name: "Apply sync" }));
    await waitFor(() =>
      expect(invokeMock).toHaveBeenCalledWith("apply_sync", {
        input: { bindingId: "project-1", agents: ["opencode"] },
        token: "preview-token",
      }),
    );
  });

  it("keeps skill cleanup available while the repository is missing", async () => {
    invokeMock.mockResolvedValueOnce(
      snapshot({
        repository: null,
        orphanLinks: [
          {
            name: "removed",
            target: "agents",
            sourcePath: "/library/skills/removed",
            destination: "/config/skills/removed",
          },
        ],
      }),
    );
    invokeMock.mockResolvedValueOnce(snapshot({ repository: null }));
    render(<App />);
    fireEvent.click(await screen.findByRole("button", { name: "Remove link" }));
    await waitFor(() =>
      expect(invokeMock).toHaveBeenCalledWith("set_skill_link", {
        input: { skillName: "removed", target: "agents", enabled: false },
      }),
    );
    await waitFor(() => expect(screen.queryByRole("button", { name: "Remove link" })).toBeNull());
  });

  it("refreshes actual link state after a mutation reports a snapshot failure", async () => {
    const initial = commands();
    invokeMock.mockResolvedValueOnce(snapshot({ commandGroups: [initial] }));
    invokeMock.mockRejectedValueOnce({
      code: "link_inspection_failed",
      message: "Snapshot inspection failed",
    });
    invokeMock.mockResolvedValueOnce(
      snapshot({ commandGroups: [{ ...initial, link: { ...initial.link, kind: "linked" } }] }),
    );
    render(<App />);
    fireEvent.click(await screen.findByRole("switch", { name: "OpenCode commands" }));
    await screen.findByText("Snapshot inspection failed");
    expect(invokeMock).toHaveBeenCalledTimes(3);
    expect(
      screen.getByRole("switch", { name: "OpenCode commands" }).getAttribute("aria-checked"),
    ).toBe("true");
  });

  it("shows an actionable startup error instead of an endless loading screen", async () => {
    invokeMock.mockRejectedValueOnce({
      code: "config_invalid",
      message: "Skill Sync configuration is invalid.",
      detail: "config.json is malformed",
    });

    render(<App />);

    const alert = await screen.findByRole("alert");
    expect(alert.textContent).toContain("Skill Sync configuration is invalid.");
    expect(screen.getByRole("button", { name: "Retry" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "Reset local settings" })).toBeTruthy();
  });

  it("enables the command directory and displays the returned linked state", async () => {
    const initial = commands();
    invokeMock.mockResolvedValueOnce(snapshot({ commandGroups: [initial] }));
    invokeMock.mockResolvedValueOnce(
      snapshot({
        commandGroups: [
          {
            ...initial,
            link: { ...initial.link, kind: "linked" },
          },
        ],
      }),
    );
    render(<App />);
    const toggle = await screen.findByRole("switch", { name: "OpenCode commands" });
    expect(screen.getByText("/review-diff")).toBeTruthy();
    fireEvent.click(toggle);
    await waitFor(() =>
      expect(invokeMock).toHaveBeenCalledWith("set_commands_link", {
        input: { agent: "opencode", enabled: true },
      }),
    );
    await waitFor(() => expect(toggle.getAttribute("aria-checked")).toBe("true"));
    invokeMock.mockResolvedValueOnce(snapshot({ commandGroups: [initial] }));
    fireEvent.click(toggle);
    await waitFor(() =>
      expect(invokeMock).toHaveBeenCalledWith("set_commands_link", {
        input: { agent: "opencode", enabled: false },
      }),
    );
  });

  it("toggles Qoder commands independently of OpenCode and shows namespace names", async () => {
    const opencode = commands();
    const qoder = commands({
      agent: "qoder",
      sourcePath: "/library/commands/qoder",
      link: {
        target: "qoder",
        kind: "not_linked",
        destination: "/home/user/.qoder/commands",
      },
      items: [
        {
          name: "git:review",
          sourcePath: "/library/commands/qoder/git/review.md",
          description: "Review changes",
        },
      ],
    });
    invokeMock.mockResolvedValueOnce(snapshot({ commandGroups: [opencode, qoder] }));
    invokeMock.mockResolvedValueOnce(
      snapshot({
        commandGroups: [opencode, { ...qoder, link: { ...qoder.link, kind: "linked" } }],
      }),
    );
    render(<App />);
    const toggle = await screen.findByRole("switch", { name: "Qoder commands" });
    expect(screen.getByText("/git:review")).toBeTruthy();
    fireEvent.click(toggle);
    await waitFor(() =>
      expect(invokeMock).toHaveBeenCalledWith("set_commands_link", {
        input: { agent: "qoder", enabled: true },
      }),
    );
    await waitFor(() => expect(toggle.getAttribute("aria-checked")).toBe("true"));
    expect(
      screen.getByRole("switch", { name: "OpenCode commands" }).getAttribute("aria-checked"),
    ).toBe("false");
  });

  it("keeps Qoder cleanup independent when OpenCode commands are invalid", async () => {
    const opencode = commands({
      items: [],
      error: { code: "opencode_commands_invalid", message: "Fix OpenCode metadata" },
    });
    const qoder = commands({
      agent: "qoder",
      sourcePath: "/library/commands/qoder",
      items: [],
      link: {
        target: "qoder",
        kind: "broken",
        destination: "/home/user/.qoder/commands",
      },
    });
    invokeMock.mockResolvedValueOnce(
      snapshot({ repository: null, commandGroups: [opencode, qoder] }),
    );
    invokeMock.mockResolvedValueOnce(
      snapshot({
        repository: null,
        commandGroups: [opencode, { ...qoder, link: { ...qoder.link, kind: "not_linked" } }],
      }),
    );
    render(<App />);
    fireEvent.click(await screen.findByRole("button", { name: "Remove Qoder commands link" }));
    await waitFor(() =>
      expect(invokeMock).toHaveBeenCalledWith("set_commands_link", {
        input: { agent: "qoder", enabled: false },
      }),
    );
    await waitFor(() =>
      expect(screen.queryByRole("button", { name: "Remove Qoder commands link" })).toBeNull(),
    );
    expect(screen.getByText("Fix OpenCode metadata")).toBeTruthy();
  });

  it("reports a failed enable without showing the directory as linked", async () => {
    invokeMock.mockResolvedValueOnce(snapshot({ commandGroups: [commands()] }));
    invokeMock.mockRejectedValueOnce({
      code: "link_conflict",
      message: "Destination changed. Refresh and retry.",
    });
    invokeMock.mockResolvedValueOnce(snapshot({ commandGroups: [commands()] }));
    render(<App />);
    const toggle = await screen.findByRole("switch", { name: "OpenCode commands" });
    fireEvent.click(toggle);
    expect((await screen.findByRole("alert")).textContent).toContain("Destination changed");
    expect(toggle.getAttribute("aria-checked")).toBe("false");
  });

  it("blocks conflicts and explains how to preserve existing commands", async () => {
    invokeMock.mockResolvedValueOnce(
      snapshot({
        commandGroups: [
          commands({
            link: {
              target: "opencode",
              kind: "conflict",
              destination: "/config/opencode/commands",
              detail: "A real directory already exists.",
            },
          }),
        ],
      }),
    );
    render(<App />);
    const toggle = await screen.findByRole("switch", { name: "OpenCode commands" });
    expect((toggle as HTMLButtonElement).disabled).toBe(true);
    expect(screen.getByText(/move the existing destination aside yourself/)).toBeTruthy();
  });

  it("blocks invalid commands while still allowing an existing link to be disabled", async () => {
    const invalid = commands({
      error: { code: "opencode_commands_invalid", message: "Fix review-diff.md" },
      items: [],
    });
    invokeMock.mockResolvedValueOnce(snapshot({ commandGroups: [invalid] }));
    const { unmount } = render(<App />);
    expect(
      (await screen.findByRole<HTMLButtonElement>("switch", { name: "OpenCode commands" }))
        .disabled,
    ).toBe(true);
    unmount();
    invokeMock.mockResolvedValueOnce(
      snapshot({ commandGroups: [{ ...invalid, link: { ...invalid.link, kind: "linked" } }] }),
    );
    invokeMock.mockResolvedValueOnce(snapshot({ commandGroups: [invalid] }));
    render(<App />);
    fireEvent.click(await screen.findByRole("switch", { name: "OpenCode commands" }));
    await waitFor(() =>
      expect(invokeMock).toHaveBeenCalledWith("set_commands_link", {
        input: { agent: "opencode", enabled: false },
      }),
    );
  });

  it("allows broken commands cleanup when the configured repository is missing", async () => {
    const broken = commands({
      items: [],
      link: { target: "opencode", kind: "broken", destination: "/config/opencode/commands" },
    });
    invokeMock.mockResolvedValueOnce(snapshot({ repository: null, commandGroups: [broken] }));
    invokeMock.mockResolvedValueOnce(
      snapshot({
        repository: null,
        commandGroups: [{ ...broken, link: { ...broken.link, kind: "not_linked" } }],
      }),
    );
    render(<App />);
    fireEvent.click(await screen.findByRole("button", { name: "Remove OpenCode commands link" }));
    await waitFor(() =>
      expect(invokeMock).toHaveBeenCalledWith("set_commands_link", {
        input: { agent: "opencode", enabled: false },
      }),
    );
    await waitFor(() =>
      expect(screen.queryByRole("button", { name: "Remove OpenCode commands link" })).toBeNull(),
    );
  });

  it("does not enable an empty command directory", async () => {
    invokeMock.mockResolvedValueOnce(snapshot({ commandGroups: [commands({ items: [] })] }));
    render(<App />);
    expect(
      (await screen.findByRole<HTMLButtonElement>("switch", { name: "OpenCode commands" }))
        .disabled,
    ).toBe(true);
  });

  it("offers removal for a link whose source skill disappeared", async () => {
    invokeMock.mockResolvedValueOnce(
      snapshot({
        orphanLinks: [
          {
            name: "removed-skill",
            target: "agents",
            sourcePath: "/skills/removed-skill",
            destination: "/home/user/.agents/skills/removed-skill",
          },
        ],
      }),
    );

    render(<App />);

    expect(await screen.findByText("Links requiring cleanup")).toBeTruthy();
    expect(screen.getByRole("button", { name: "Remove link" })).toBeTruthy();
  });

  it("shows the destination and reason for a conflicting link", async () => {
    invokeMock.mockResolvedValueOnce(
      snapshot({
        skills: [
          {
            name: "review-pull-request",
            sourcePath: "/skills/review-pull-request",
            links: [
              {
                target: "agents",
                kind: "conflict",
                destination: "/home/user/.agents/skills/review-pull-request",
                detail: "A real directory already exists at the destination.",
              },
              {
                target: "claude_code",
                kind: "not_linked",
                destination: "/home/user/.claude/skills/review-pull-request",
              },
              {
                target: "opencode",
                kind: "not_linked",
                destination: "/home/user/.config/opencode/skills/review-pull-request",
              },
            ],
          },
        ],
      }),
    );

    render(<App />);

    await screen.findByText("review-pull-request");
    fireEvent.click(
      screen.getByRole("button", { name: "Conflict: Shared agents link for review-pull-request" }),
    );

    expect(await screen.findByText("/home/user/.agents/skills/review-pull-request")).toBeTruthy();
    expect(screen.getByText("A real directory already exists at the destination.")).toBeTruthy();
    fireEvent.click(
      screen.getByRole("button", { name: "Close link details for review-pull-request" }),
    );
    expect(screen.queryByText("/home/user/.agents/skills/review-pull-request")).toBeNull();
    expect(document.activeElement).toBe(
      screen.getByRole("button", { name: "Conflict: Shared agents link for review-pull-request" }),
    );
  });

  it("allows removing a broken skill link even when the skill metadata is invalid", async () => {
    invokeMock.mockResolvedValueOnce(
      snapshot({
        skills: [
          {
            name: "demo",
            sourcePath: "/skills/demo",
            validationError: { code: "skill_invalid", message: "Fix metadata" },
            links: [{ target: "agents", kind: "broken", destination: "/agents/demo" }],
          },
        ],
      }),
    );
    invokeMock.mockResolvedValueOnce(snapshot());
    render(<App />);
    fireEvent.click(
      await screen.findByRole("button", {
        name: "Broken link: Shared agents link for demo",
      }),
    );
    fireEvent.click(screen.getByRole("button", { name: "Remove broken link" }));
    await waitFor(() =>
      expect(invokeMock).toHaveBeenCalledWith("set_skill_link", {
        input: { skillName: "demo", target: "agents", enabled: false },
      }),
    );
  });

  it("ignores repeated focus and resize events without losing focus", async () => {
    invokeMock.mockResolvedValueOnce(snapshot());
    render(<App />);
    await screen.findByRole("button", { name: "Pull" });
    await act(() => {
      fireEvent.focus(window);
      fireEvent.resize(window);
      fireEvent.focus(window);
      return Promise.resolve();
    });
    expect(invokeMock).toHaveBeenCalledTimes(1);
    expect(screen.queryByText("Refreshing Skill Sync…")).toBeNull();
  });

  it("refreshes silently after leaving an idle window and returning", async () => {
    let release!: (value: AppSnapshot) => void;
    const pending = new Promise<AppSnapshot>((resolve) => {
      release = resolve;
    });
    invokeMock.mockResolvedValueOnce(snapshot());
    invokeMock.mockReturnValueOnce(pending);
    render(<App />);
    const pull = await screen.findByRole<HTMLButtonElement>("button", { name: "Pull" });
    await waitFor(() => expect(pull.disabled).toBe(false));
    fireEvent.blur(window);
    fireEvent.focus(window);
    await waitFor(() => expect(invokeMock).toHaveBeenCalledTimes(2));
    expect(pull.disabled).toBe(true);
    expect(screen.queryByText("Refreshing Skill Sync…")).toBeNull();
    fireEvent.blur(window);
    fireEvent.focus(window);
    await act(async () => {
      const initial = snapshot();
      release(snapshot({ repository: { ...initial.repository!, behind: 1 } }));
      await pending;
    });
    await screen.findByText("1 behind");
    expect(pull.disabled).toBe(false);
    await act(() => {
      fireEvent.focus(window);
      return Promise.resolve();
    });
    expect(invokeMock).toHaveBeenCalledTimes(2);
  });

  it("serializes refreshes with mutations and coalesces focus events", async () => {
    let release!: (value: AppSnapshot) => void;
    const pending = new Promise<AppSnapshot>((resolve) => {
      release = resolve;
    });
    invokeMock.mockResolvedValueOnce(snapshot());
    invokeMock.mockReturnValueOnce(pending);
    render(<App />);
    fireEvent.click(await screen.findByRole("button", { name: "Refresh Skill Sync" }));
    await screen.findByText("Refreshing Skill Sync…");
    const pull = screen.getByRole<HTMLButtonElement>("button", { name: "Pull" });
    expect(pull.disabled).toBe(true);
    fireEvent.click(pull);
    fireEvent.blur(window);
    fireEvent.focus(window);
    fireEvent.focus(window);
    expect(invokeMock).toHaveBeenCalledTimes(2);
    await act(async () => {
      release(snapshot());
      await pending;
    });
    expect(pull.disabled).toBe(false);
  });

  it("requires a successful refresh after a repository switch and recovery snapshot both fail", async () => {
    const initial = snapshot({
      skills: [
        {
          name: "demo",
          sourcePath: "/skills/demo",
          links: [
            { target: "agents", kind: "not_linked", destination: "/home/user/.agents/skills/demo" },
          ],
        },
      ],
    });
    invokeMock.mockResolvedValueOnce(initial);
    invokeMock.mockRejectedValueOnce({
      code: "snapshot_failed",
      message: "Saved the new repository, but its snapshot failed",
    });
    invokeMock.mockRejectedValueOnce({ code: "snapshot_failed", message: "Still unavailable" });
    dialogMock.mockResolvedValueOnce("/new-library");
    render(<App />);
    fireEvent.click(await screen.findByRole("button", { name: "Change" }));
    await screen.findByText(/The current state could not be verified/);
    const toggle = screen.getByRole<HTMLButtonElement>("switch", {
      name: "Shared agents link for demo",
    });
    expect(toggle.disabled).toBe(true);
    expect(screen.getByRole<HTMLButtonElement>("button", { name: "Push commits" }).disabled).toBe(
      true,
    );
    fireEvent.click(toggle);
    expect(invokeMock).toHaveBeenCalledTimes(3);
    invokeMock.mockResolvedValueOnce(
      snapshot({ repository: { ...initial.repository!, path: "/new-library" } }),
    );
    fireEvent.click(screen.getByRole("button", { name: "Refresh Skill Sync" }));
    await screen.findByText("/new-library");
    await waitFor(() =>
      expect(screen.getByRole<HTMLButtonElement>("button", { name: "Pull" }).disabled).toBe(false),
    );
  });

  it("does not start a focus refresh while a native directory dialog is open", async () => {
    let choose!: (value: string) => void;
    const pending = new Promise<string>((resolve) => {
      choose = resolve;
    });
    invokeMock.mockResolvedValueOnce(snapshot());
    invokeMock.mockResolvedValueOnce(
      snapshot({ repository: { ...snapshot().repository!, path: "/chosen" } }),
    );
    dialogMock.mockReturnValueOnce(pending);
    render(<App />);
    fireEvent.click(await screen.findByRole("button", { name: "Change" }));
    fireEvent.blur(window);
    fireEvent.focus(window);
    expect(invokeMock).toHaveBeenCalledTimes(1);
    await act(async () => {
      choose("/chosen");
      await pending;
    });
    await screen.findByText("/chosen");
    expect(invokeMock).toHaveBeenCalledTimes(2);
    expect(invokeMock).toHaveBeenLastCalledWith("set_existing_repository", {
      input: { path: "/chosen" },
    });
  });

  it("clones a library through the setup flow and keeps mutation controls disabled until completion", async () => {
    let finish!: (value: AppSnapshot) => void;
    const pending = new Promise<AppSnapshot>((resolve) => {
      finish = resolve;
    });
    invokeMock.mockResolvedValueOnce(snapshot({ repository: null }));
    invokeMock.mockReturnValueOnce(pending);
    render(<App />);
    fireEvent.click(await screen.findByRole("button", { name: "Clone a repository" }));
    fireEvent.change(await screen.findByLabelText("Repository URL"), {
      target: { value: "https://git.example.com/team/library.git" },
    });
    fireEvent.change(screen.getByLabelText("Empty local folder"), {
      target: { value: "/library" },
    });
    fireEvent.click(screen.getByRole("button", { name: "Clone repository" }));
    await waitFor(() =>
      expect(invokeMock).toHaveBeenCalledWith(
        "clone_repository",
        expect.objectContaining({
          input: { remote: "https://git.example.com/team/library.git", destination: "/library" },
        }),
      ),
    );
    expect(
      screen.getByRole<HTMLButtonElement>("button", { name: "Clone repository" }).disabled,
    ).toBe(true);
    await act(async () => {
      finish(snapshot());
      await pending;
    });
    await screen.findByRole("button", { name: "Push commits" });
  });

  it("hides inactive commands during repository recovery", async () => {
    invokeMock.mockResolvedValueOnce(snapshot({ repository: null, commandGroups: [commands()] }));
    render(<App />);
    await screen.findByRole("button", { name: "Use existing repository" });
    expect(screen.queryByRole("switch", { name: "OpenCode commands" })).toBeNull();
  });

  it("disables pull for a dirty worktree but allows pushing existing commits", async () => {
    const initial = snapshot();
    if (!initial.repository) throw new Error("Missing repository fixture.");
    invokeMock.mockResolvedValueOnce(
      snapshot({ repository: { ...initial.repository, dirty: true, changedFileCount: 1 } }),
    );
    render(<App />);
    const pull = await screen.findByRole<HTMLButtonElement>("button", { name: "Pull" });
    expect(pull.disabled).toBe(true);
    expect(screen.getByRole<HTMLButtonElement>("button", { name: "Push commits" }).disabled).toBe(
      false,
    );
    expect(screen.getByText("Commit or discard local changes before pulling.")).toBeTruthy();
  });

  it("disables Git transfers on a detached HEAD", async () => {
    const initial = snapshot();
    if (!initial.repository) throw new Error("Missing repository fixture.");
    invokeMock.mockResolvedValueOnce(
      snapshot({ repository: { ...initial.repository, branch: null } }),
    );
    render(<App />);
    const pull = await screen.findByRole<HTMLButtonElement>("button", { name: "Pull" });
    expect(pull.disabled).toBe(true);
    expect(screen.getByRole<HTMLButtonElement>("button", { name: "Push commits" }).disabled).toBe(
      true,
    );
    expect(screen.getByText(/Check out a branch with Git/)).toBeTruthy();
  });

  it("pulls and pushes existing commits through the shared request boundary", async () => {
    invokeMock.mockResolvedValueOnce(snapshot());
    invokeMock.mockResolvedValueOnce(snapshot());
    invokeMock.mockResolvedValueOnce(snapshot());
    render(<App />);
    fireEvent.click(await screen.findByRole("button", { name: "Pull" }));
    await waitFor(() => expect(invokeMock).toHaveBeenCalledWith("git_pull", expect.any(Object)));
    const push = screen.getByRole<HTMLButtonElement>("button", { name: "Push commits" });
    await waitFor(() => expect(push.disabled).toBe(false));
    fireEvent.click(push);
    await waitFor(() =>
      expect(invokeMock).toHaveBeenCalledWith(
        "git_push",
        expect.objectContaining({ destinations: ["git@github.com:team/agent-skills.git"] }),
      ),
    );
    await waitFor(() => expect(push.disabled).toBe(false));
  });

  it("cancels an in-flight Git operation and refreshes its actual result", async () => {
    let fail!: (reason: unknown) => void;
    let first = true;
    invokeMock.mockImplementation(async (command, args) => {
      if (command === "get_app_snapshot") {
        first = false;
        return snapshot();
      }
      if (command === "git_pull") {
        const { progress } = args as { progress: { onmessage: (id: number) => void } };
        progress.onmessage(42);
        return await new Promise<AppSnapshot>((_, reject) => {
          fail = reject;
        });
      }
      if (command === "cancel_operation") {
        fail({ code: "operation_cancelled", message: "The operation was cancelled." });
        return;
      }
      throw new Error(`Unexpected command: ${command}`);
    });
    render(<App />);
    fireEvent.click(await screen.findByRole("button", { name: "Pull" }));
    fireEvent.click(await screen.findByRole("button", { name: "Cancel" }));
    await screen.findByText("The operation was cancelled.");
    expect(first).toBe(false);
    expect(invokeMock).toHaveBeenCalledWith("cancel_operation", { transferId: 42 });
    expect(
      invokeMock.mock.calls.filter(([command]) => command === "get_app_snapshot"),
    ).toHaveLength(2);
    await waitFor(() =>
      expect(screen.getByRole<HTMLButtonElement>("button", { name: "Pull" }).disabled).toBe(false),
    );
  });

  it("shows all alternate push destinations and uses them for the request", async () => {
    const current = snapshot();
    if (!current.repository) throw new Error("Missing repository fixture.");
    current.repository.pushDestinations = [
      "https://git.example.com/owner/fork.git",
      "https://git.example.com/owner/backup.git",
    ];
    invokeMock.mockResolvedValue(current);
    render(<App />);
    await screen.findByText("Push to");
    expect(screen.getByText("https://git.example.com/owner/fork.git")).toBeTruthy();
    expect(screen.getByText("https://git.example.com/owner/backup.git")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Push commits" }));
    await waitFor(() =>
      expect(invokeMock).toHaveBeenCalledWith(
        "git_push",
        expect.objectContaining({
          destinations: [
            "https://git.example.com/owner/fork.git",
            "https://git.example.com/owner/backup.git",
          ],
        }),
      ),
    );
  });

  it("keeps Git executable selection available after Git has been found", async () => {
    invokeMock.mockResolvedValueOnce(snapshot({ repository: null }));
    invokeMock.mockResolvedValueOnce(snapshot({ repository: null }));
    dialogMock.mockResolvedValueOnce("/custom/git");
    render(<App />);
    fireEvent.click(await screen.findByRole("button", { name: "Git settings" }));
    fireEvent.click(await screen.findByRole("button", { name: "Change Git executable" }));
    await waitFor(() =>
      expect(invokeMock).toHaveBeenCalledWith("set_git_executable", {
        input: { path: "/custom/git" },
      }),
    );
  });

  it("renders a custom directory from the backend catalog without a fixed tool union", async () => {
    const custom = {
      id: "custom-41",
      label: "Another agent",
      root: "/editor/skills",
      hint: "User-selected directory",
      custom: true,
      canLink: true,
    };
    const initial = snapshot({
      targets: [...snapshot().targets, custom],
      skills: [
        {
          name: "demo",
          sourcePath: "/skills/demo",
          links: [{ target: custom.id, kind: "not_linked", destination: "/editor/skills/demo" }],
        },
      ],
    });
    invokeMock.mockResolvedValueOnce(initial);
    invokeMock.mockResolvedValueOnce(initial);
    render(<App />);
    fireEvent.click(await screen.findByRole("switch", { name: "Another agent link for demo" }));
    await waitFor(() =>
      expect(invokeMock).toHaveBeenCalledWith("set_skill_link", {
        input: { skillName: "demo", target: "custom-41", enabled: true },
      }),
    );
  });

  it("adds a named skill directory and displays the saved destination", async () => {
    const custom = {
      id: "custom-1",
      label: "My editor",
      root: "/editor/skills",
      hint: "User-selected directory",
      custom: true,
      canLink: true,
    };
    invokeMock.mockResolvedValueOnce(snapshot());
    invokeMock.mockResolvedValueOnce(snapshot({ targets: [...snapshot().targets, custom] }));
    render(<App />);
    fireEvent.click(await screen.findByRole("button", { name: "Settings" }));
    fireEvent.change(screen.getByLabelText("Label"), { target: { value: "My editor" } });
    fireEvent.change(screen.getByLabelText("Skill directory"), {
      target: { value: "/editor/skills" },
    });
    fireEvent.click(screen.getByRole("button", { name: "Add directory" }));
    await waitFor(() =>
      expect(invokeMock).toHaveBeenCalledWith("add_skill_target", {
        input: { label: "My editor", path: "/editor/skills" },
      }),
    );
    await screen.findByText("/editor/skills");
    expect(screen.getByLabelText<HTMLInputElement>("Label").value).toBe("");
  });

  it("does not allow forgetting a custom directory with broken managed links", async () => {
    const custom = {
      id: "custom-1",
      label: "My editor",
      root: "/editor/skills",
      hint: "User-selected directory",
      custom: true,
      canLink: true,
    };
    invokeMock.mockResolvedValueOnce(
      snapshot({
        targets: [...snapshot().targets, custom],
        orphanLinks: [
          {
            name: "gone",
            target: custom.id,
            sourcePath: "/skills/gone",
            destination: "/editor/skills/gone",
          },
        ],
      }),
    );
    render(<App />);
    fireEvent.click(await screen.findByRole("button", { name: "Settings" }));
    const remove = screen.getByRole<HTMLButtonElement>("button", {
      name: "Remove My editor directory from settings",
    });
    expect(remove.disabled).toBe(true);
  });

  it("removes an unused custom directory from settings", async () => {
    const custom = {
      id: "custom-1",
      label: "My editor",
      root: "/editor/skills",
      hint: "User-selected directory",
      custom: true,
      canLink: true,
    };
    invokeMock.mockResolvedValueOnce(snapshot({ targets: [...snapshot().targets, custom] }));
    invokeMock.mockResolvedValueOnce(snapshot());
    render(<App />);
    fireEvent.click(await screen.findByRole("button", { name: "Settings" }));
    fireEvent.click(
      screen.getByRole("button", { name: "Remove My editor directory from settings" }),
    );
    await waitFor(() =>
      expect(invokeMock).toHaveBeenCalledWith("remove_skill_target", { input: { id: "custom-1" } }),
    );
    await waitFor(() => expect(screen.queryByText("/editor/skills")).toBeNull());
  });

  it("blocks invalid skill enablement while leaving existing links removable", async () => {
    invokeMock.mockResolvedValueOnce(
      snapshot({
        skills: [
          {
            name: "demo",
            sourcePath: "/skills/demo",
            validationError: {
              code: "skill_invalid",
              message: "Fix metadata",
              detail: "SKILL.md needs a description",
            },
            links: [
              { target: "agents", kind: "linked", destination: "/agents/demo" },
              { target: "claude_code", kind: "not_linked", destination: "/claude/demo" },
            ],
          },
        ],
      }),
    );
    invokeMock.mockResolvedValueOnce(snapshot());
    render(<App />);
    const existing = await screen.findByRole<HTMLButtonElement>("switch", {
      name: "Shared agents link for demo",
    });
    expect(existing.disabled).toBe(false);
    expect(
      screen.getByRole<HTMLButtonElement>("switch", { name: "Claude Code link for demo" }).disabled,
    ).toBe(true);
    fireEvent.click(existing);
    await waitFor(() =>
      expect(invokeMock).toHaveBeenCalledWith("set_skill_link", {
        input: { skillName: "demo", target: "agents", enabled: false },
      }),
    );
  });

  it("shows progress without cancellation while recovering startup settings", async () => {
    let finish!: (value: AppSnapshot) => void;
    const pending = new Promise<AppSnapshot>((resolve) => {
      finish = resolve;
    });
    invokeMock.mockRejectedValueOnce({ code: "config_invalid", message: "Configuration invalid" });
    invokeMock.mockReturnValueOnce(pending);
    render(<App />);
    fireEvent.click(await screen.findByRole("button", { name: "Reset local settings" }));
    await screen.findByText("Updating Skill Sync…");
    expect(screen.queryByRole("button", { name: "Cancel" })).toBeNull();
    expect(screen.getByRole<HTMLButtonElement>("button", { name: "Retry" }).disabled).toBe(true);
    expect(
      screen.getByRole<HTMLButtonElement>("button", { name: "Reset local settings" }).disabled,
    ).toBe(true);
    await act(async () => {
      finish(snapshot({ repository: null }));
      await pending;
    });
    await screen.findByText("Welcome to Skill Sync");
  });

  it("allows old Codex links to be removed without creating new legacy links", async () => {
    const legacy = {
      id: "codex",
      label: "Codex (legacy)",
      root: "/home/user/.codex/skills",
      hint: "Use Shared agents for new links.",
      custom: false,
      canLink: false,
    };
    invokeMock.mockResolvedValueOnce(
      snapshot({
        targets: [...snapshot().targets, legacy],
        skills: ["old", "new"].map((name) => ({
          name,
          sourcePath: `/skills/${name}`,
          links: [
            {
              target: "codex",
              kind: name === "old" ? "linked" : "not_linked",
              destination: `${legacy.root}/${name}`,
            },
          ],
        })),
      }),
    );
    invokeMock.mockResolvedValueOnce(snapshot());
    render(<App />);
    const existing = await screen.findByRole("switch", { name: "Codex (legacy) link for old" });
    expect((existing as HTMLButtonElement).disabled).toBe(false);
    expect(
      screen.getByRole<HTMLButtonElement>("switch", { name: "Codex (legacy) link for new" })
        .disabled,
    ).toBe(true);
    fireEvent.click(existing);
    await waitFor(() =>
      expect(invokeMock).toHaveBeenCalledWith("set_skill_link", {
        input: { skillName: "old", target: "codex", enabled: false },
      }),
    );
  });
});
