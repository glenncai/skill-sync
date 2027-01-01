# Unified agent configuration

Maintain one Git library for global and project-specific instructions, skills, and commands:

```text
agent-library/
├── AGENTS.md
├── skills/review/SKILL.md
├── commands/
│   ├── shared/review-diff.md
│   └── opencode/debug.md
└── projects/backend/
    ├── AGENTS.md
    ├── skills/service-review/SKILL.md
    └── commands/shared/review-service.md
```

Each project profile is independent of the global scope. Use a lowercase kebab-case profile ID (1–64 characters; reserved Windows names are rejected). Multiple distinct Git checkouts can share a profile. Bindings, enabled agents, and ownership records stay in local app settings.

## Setup and migration

1. Select the library. In **Agent configuration**, select **Global** or click **Add project** to bind a distinct Git checkout root outside the library.
2. To migrate existing configuration, choose an agent under **Import existing configuration** and click **Preview import**. Review and apply the plan. Import copies missing files into the library and preserves differing files; merge conflicts manually. Import scans the agent's designated directories, not every location that the agent may discover. Existing linked skill directories are skipped.
3. Select the agents, click **Preview sync**, and apply. Repeat for other scopes as needed.
4. Edit and commit central files using Git. On other computers, clone the same library, configure the scopes, and use **Pull**.

Disable legacy whole-directory command links before deploying unified commands into those directories. Existing per-skill links to the library can be adopted. Use only unified synchronization to manage adopted resources.

## Synchronization

- Global skills use directory links when possible; skills with overrides or existing real destination directories use managed files. Instructions, commands, and project resources are deployed as files. Review project Git changes: Skill Sync does not modify ignore rules or commit generated files.
- **Pull** automatically reconciles configured scopes after Git succeeds, without adopting additional existing files. For local library edits, preview and apply synchronization again. There is no background watcher.
- Agents read deployed resources without Skill Sync running. Restart OpenCode after command changes; in Qoder CLI, use `/commands` and `/skills reload`. Reload other clients as needed.

## Native destinations

Default generated instructions and skill destinations:

| Agent          | Global instructions                  | Global skills                | Project instructions            | Project skills      |
| -------------- | ------------------------------------ | ---------------------------- | ------------------------------- | ------------------- |
| OpenCode       | `~/.config/opencode/AGENTS.md`       | `~/.config/opencode/skills/` | `AGENTS.md`                     | `.opencode/skills/` |
| Qoder          | `~/.qoder/AGENTS.md`                 | `~/.qoder/skills/`           | `AGENTS.md`                     | `.qoder/skills/`    |
| Claude Code    | `~/.claude/CLAUDE.md`                | `~/.claude/skills/`          | `CLAUDE.md` imports `AGENTS.md` | `.claude/skills/`   |
| Codex          | `~/.codex/AGENTS.md`                 | `~/.agents/skills/`          | `AGENTS.md`                     | `.agents/skills/`   |
| GitHub Copilot | `~/.copilot/copilot-instructions.md` | `~/.copilot/skills/`         | `AGENTS.md`                     | `.github/skills/`   |

Absolute `XDG_CONFIG_HOME`, `QODER_CONFIG_DIR`, `CLAUDE_CONFIG_DIR`, and `CODEX_HOME` overrides are used for the corresponding global configuration roots. Codex skills remain under `~/.agents/skills/`.

When Codex is selected alongside OpenCode or Copilot, portable skills without overrides for those agents can share `.agents/skills/`. Clients may discover additional directories independently of Skill Sync. Avoid duplicate skill names across scopes, especially in Qoder, where a global skill can shadow a project skill.

## Metadata overrides

Use matching `name` and non-blank `description` in `SKILL.md`. Common optional fields are `license`, `compatibility`, and `metadata`. Import separates nonportable frontmatter into an agent-specific override. For either scope, place overrides relative to that scope's root:

```yaml
# .skill-sync/overrides/claude-code/skills/review.yaml
set:
  model: sonnet
remove:
  - compatibility
```

Overrides change frontmatter only. Keep the matching skill name and a valid description; unsupported target-specific fields cause conflicts. Agent folder IDs are `opencode`, `qoder`, `claude-code`, `codex`, and `copilot`.

Skill trees retain regular files, including scripts, references, and assets. Links and special files within a skill tree are rejected. Keep secrets out of resource directories.

## Commands

Use a flat lowercase kebab-case filename for shared commands. For example, `commands/shared/review-diff.md` is a static Markdown prompt with only a non-empty description (up to 1024 characters) in frontmatter:

```md
---
description: Review the current changes
---

Review the current changes and report correctness issues and missing tests.
```

| Agent          | Generated command                                           | Global / project destination                                          |
| -------------- | ----------------------------------------------------------- | --------------------------------------------------------------------- |
| OpenCode       | Native command, e.g. `/review-diff`                         | `~/.config/opencode/commands/` / `.opencode/commands/`                |
| Qoder          | Native command                                              | `~/.qoder/commands/` / `.qoder/commands/`                             |
| Claude Code    | Native command with manual-invocation metadata              | `~/.claude/commands/` / `.claude/commands/`                           |
| Codex          | Skill with implicit invocation disabled                     | Codex skills directory                                                |
| GitHub Copilot | Skill with implicit invocation disabled; project IDE prompt | Copilot skills directory / `.github/prompts/` (additional IDE prompt) |

Shared commands do not guarantee identical slash syntax across clients. Use `commands/<agent>/` for native variants; a matching native name takes precedence over the shared command. OpenCode, Qoder, and Claude Code keep their native Markdown commands. Project Copilot-specific files become IDE prompts; Codex and global Copilot-specific files must use the static shared-prompt format.

Keep argument substitution, file expansion, shell interpolation, and nonportable metadata in supported native variants rather than shared prompts. Shared command frontmatter may be overridden in `.skill-sync/overrides/<agent>/commands/<name>.yaml`; only supported fields are accepted. OpenCode and Qoder use the native command validators.

## Conflicts and removal

- Preview reports create, update, adopt, keep, remove, preserve, and conflict actions. Differing unowned files and managed copies edited locally are not overwritten. Conflicting resources are skipped; other compatible resources may be applied. Obsolete-resource cleanup is deferred when the plan already contains conflicts.
- Resolve differences in the central library, back up or move the conflicting local file, and preview again. A link points directly to the library, so edits through it change the source.
- Disabling agents removes unchanged files created by Skill Sync and owned links. Adopted original files, edited obsolete files, and replaced destinations are preserved. Stop managing all agents before removing a binding; disable all scopes and remove bindings before switching libraries. Inspect any recovery path reported after a failed update.

## Verification

The app deploys files; agent discovery, permissions, and invocation depend on installed clients and settings. Copilot CLI and IDE features differ. Cloud and remote environments need resources in their own filesystem.

Before release, use a disposable library and project checkout on each supported operating system. Import existing resources, deploy both scopes, verify instructions and skill discovery, invoke a shared command in each supported client, then edit, pull, and remove resources. Confirm overrides, conflict preservation, and project Git changes. The legacy OpenCode v1/v2 discovery matrix and Rust tests do not establish end-to-end unified client compatibility.
