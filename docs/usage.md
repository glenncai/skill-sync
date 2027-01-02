# Using Skill Sync

## First launch

Choose **Clone a repository** to download a library, **Use existing repository** to open a local checkout, or **I don't have a repository yet** for instructions. Git detection is automatic; open **Settings** to select a different Git executable. After connecting, use **Agent configuration** for scope-based synchronization and import, **Skills & commands** for legacy links, and **Settings** for custom directories and Git. Operation progress and errors appear in the persistent status area at the bottom of the window.

## Library content

For global and project configuration, imports, metadata overrides, and shared commands, see [Unified agent configuration](unified-configuration.md). This guide covers Git setup and legacy directory switches.

Select a Git repository with an `origin` remote containing a regular `AGENTS.md` file, a real `skills/` or `projects/` directory, or a supported `commands/<agent>/` or `commands/shared/` directory. Git does not track empty directories; add a resource before selecting a new library.

Example `skills/review-pull-request/SKILL.md`:

```md
---
name: review-pull-request
description: Review a pull request for correctness, tests, and unsafe changes.
---

# Pull-request review

1. Read the changed files and their surrounding code.
2. Report correctness, test, and security findings by severity.
3. Explain each finding with the affected file and a concrete fix.
```

Before creating a skill link, the app checks the portable metadata: a matching folder/frontmatter name of 1–64 lowercase ASCII letters or digits separated by single hyphens, and a non-blank string description of 1–1024 characters. Use plain `---` YAML delimiters. Invalid metadata blocks new links; existing links can still be removed. Tool-specific metadata and required tools may affect how an agent uses the skill.

## Skill directories and compatibility

Skills use the [Agent Skills format](https://agentskills.io/specification). The agent must discover and follow links in the chosen directory. Format compatibility alone does not determine permissions, script availability, or optional features.

The app provides these local destinations:

| Directory      | Default path                 | Consumers                                                              |
| -------------- | ---------------------------- | ---------------------------------------------------------------------- |
| Shared agents  | `~/.agents/skills/`          | Codex, Copilot CLI, OpenCode, and other agents that read this location |
| Claude Code    | `~/.claude/skills/`          | Claude Code; also discovered by some other agents, including OpenCode  |
| OpenCode       | `~/.config/opencode/skills/` | OpenCode                                                               |
| GitHub Copilot | `~/.copilot/skills/`         | Personal skills for VS Code Copilot and compatible Copilot clients     |
| Qoder          | `~/.qoder/skills/`           | Qoder IDE and Qoder CLI                                                |

The table is a set of presets, not a limit on supported agents. In **Settings**, under **Skill directories and Git**, add a label and the absolute skill-directory path documented by another local agent. Custom directories must be distinct and outside the library. Remove their managed links before removing a directory from settings; removing settings never deletes its files.

A switch reports the link in that directory. Turning off the OpenCode link, for example, does not stop OpenCode from finding the same skill through a shared or Claude directory. Choose one applicable destination where possible to avoid duplicate discovery. Skill Sync does not modify agent permissions or activation settings.

`CLAUDE_CONFIG_DIR` and absolute `XDG_CONFIG_HOME` overrides are honored when available to the desktop app. Current Codex skills use the shared directory independently of `CODEX_HOME`. Existing links in `$CODEX_HOME/skills` or `~/.codex/skills` appear as **Codex (legacy)** for removal; create replacement links under **Shared agents**.

If you previously added Qoder as a custom directory, that entry takes precedence over the new preset for the same path. Its links and settings are preserved; unlink and remove the custom entry if you prefer the built-in preset.

Some agents reserve particular names or discover additional directories. For example, Claude Code reserves `synced` and `anthropic-skills`. Use the target's documentation to verify agent-specific discovery and activation rules.

These links are local. Cloud agents and VS Code remote environments need resources in their own filesystem; use the appropriate [project configuration](unified-configuration.md) there.

References: [VS Code Copilot skills](https://code.visualstudio.com/docs/agent-customization/agent-skills), [GitHub Copilot skills](https://docs.github.com/en/copilot/how-tos/copilot-on-github/customize-copilot/customize-cloud-agent/add-skills), [Codex local skills](https://developers.openai.com/codex/build-skills), [OpenCode skills](https://opencode.ai/docs/skills/), [Qoder IDE skills](https://docs.qoder.com/extensions/skills), [Qoder CLI skills](https://docs.qoder.com/cli/Skills).

## Git and authentication

GitHub, GitLab.com, and self-hosted GitLab work through system Git. Configure SSH keys or a Git credential helper first. HTTPS URLs with user information are rejected, and terminal credential prompts are disabled. The desktop app needs access to the same credentials or SSH agent. For internal servers, check network access and system Git's TLS trust.

**Push commits** uses the repository’s Git push settings. When the push destination differs from the repository URL, the app lists it under **Push to**. Review the list if Git settings change. Commit changes with your usual Git workflow first. **Pull** requires a clean working tree and fast-forward updates. Resolve divergent branches outside the app. The app refuses to substitute a parent Git repository if the configured clone loses its Git metadata.

Git shares content; links, deployment ownership, and project bindings remain local. Configure each computer. **Pull** reconciles enabled unified scopes after a successful Git update. If a mutation and its recovery snapshot fail, refresh successfully before making further changes. Git's executable can be reselected in **Settings** during setup or after connecting a library.

## Legacy links and recovery

Skill Sync uses symbolic links on macOS/Linux and directory junctions on Windows. Link operations do not copy or edit library content. Existing files, real directories, and unrelated links are preserved. If a destination conflicts, back it up, move any content you want to share into the library, then move the old destination aside before linking. Directories are not merged.

Before switching or resetting a library, disable unified synchronization in every scope, apply cleanup, remove project bindings, and unlink remaining legacy links. Cleanup remains available when Git or the source disappears. A configured clone can still Pull after its last resource is deleted.

Invalid settings are backed up before reset. Recover the previous repository and custom-directory paths from that backup before configuring another library. An unlink conflict preserves the moved entry and reports its recovery path; inspect it before restoring it over a new destination.

## Legacy command switches

- **OpenCode commands** links `commands/opencode/` to `~/.config/opencode/commands/` (or the absolute `XDG_CONFIG_HOME` override). Restart OpenCode after updates. See [OpenCode command format and validation](opencode-commands.md).
- **Qoder commands** links `commands/qoder/` to `~/.qoder/commands/`. Run `/commands` in Qoder CLI or reload the IDE. See [Qoder command format and validation](qoder.md).

Disable the legacy whole-directory switch before deploying unified commands into that directory. JSON commands and `OPENCODE_CONFIG_DIR` are not managed.

## Platforms

Supported builds target macOS Apple Silicon, Windows x64, and Ubuntu 24.04 LTS x86_64. Intel Macs, WSL, Linux ARM, and RPM-based distributions are outside the supported builds. See [local packaging](building.md) and [releasing](releasing.md).
