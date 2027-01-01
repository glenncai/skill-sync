# OpenCode commands validation

## Scope

This guide describes the legacy whole-directory link and the native OpenCode command contract. For project commands and shared command generation, see [Unified agent configuration](unified-configuration.md).

`commands/opencode/` is optional and independent of Agent Skills directories. One directory link enables all its commands on the current computer: symlink on macOS/Linux, junction on Windows. Files are not copied or rewritten.

The destination is `$XDG_CONFIG_HOME/opencode/commands/` for an absolute override, otherwise `~/.config/opencode/commands/`. Project commands are managed through Agent configuration. JSON commands and `OPENCODE_CONFIG_DIR` are not managed. That override can prevent OpenCode from finding the default global link.

Validation runs before linking. Git updates become visible through existing links immediately, including malformed content; refreshing reports errors without automatically unlinking. Restart OpenCode after updates. Existing or broken owned links remain removable even when Git, the repository, or command validation is unavailable.

## File and metadata rules

Example `commands/opencode/review-diff.md`:

```md
---
description: Review changes with an optional focus
agent: plan
---

Review the current Git diff. Use this focus if supplied: $ARGUMENTS.
Report findings with file locations and concrete fixes.
```

Invoke as `/review-diff authentication`. Keep parameterized prompts in the OpenCode-specific directory, not `commands/shared/`.

The integration matrix pins `opencode-ai@1.19.3` and `@opencode/cli@2.0.32`. Both discover `{command,commands}/**/*.md`, including links. Skill Sync accepts direct lowercase `.md` files with non-blank names and prompts; nested entries, links, uppercase Markdown extensions, and case-dependent duplicate names are rejected. Non-Markdown regular files are ignored.

Frontmatter is optional. Use plain `---` delimiters and valid YAML without duplicate keys. Language-tagged openers are rejected. YAML 1.1 dates and base-60 spellings must be quoted when used as strings. Prompt placeholders and unknown metadata are preserved.

| Field                 | Validation                                      |
| --------------------- | ----------------------------------------------- |
| `description`         | String                                          |
| `agent`, `variant`    | Non-blank string                                |
| `model`               | `provider/model` or `provider/model#variant`    |
| `subtask`, `subagent` | Boolean; must agree when both appear            |
| `name`                | Rejected; the filename defines the command name |

`subtask` works in both tested versions; v2 also supports `subagent`. v1 supports top-level `variant`; v2 uses `provider/model#variant`. Variant-specific files need the matching runtime. Agent/model availability is checked by OpenCode when invoked. The app does not translate metadata between versions or execute prompts.

## Checks

See [development](development.md#checks) for frontend and Rust checks.

Run both pinned OpenCode versions without changing global installations:

```bash
npm run verify:opencode:matrix
```

Or test an installed native executable:

```bash
npm run verify:opencode -- /absolute/path/to/opencode
```

On Windows, pass the actual `.exe`. The matrix installs each version in a temporary directory and cleans it afterward. Tests isolate the home, XDG directories, and Git configuration, and disable remote model-catalog downloads. No model is invoked.

The legacy smoke test checks commands and skills linked through shared, Claude, and OpenCode directories, plus metadata updates, Git Pull/Push, rename, last-command deletion/restoration, source preservation, and unlinking. v1 exposes templates through `debug config`; v2's command API exposes names/descriptions, so its test uses those plus unchanged-source checks. The v2 loopback server restarts between snapshots, uses an ephemeral credential kept out of logs, and waits for discovery to complete.

Manual CI and the tag-triggered Release workflow run these contracts on Ubuntu 24.04 x86_64, macOS Apple Silicon, and Windows x64. Automated discovery does not establish successful interactive TUI use, other agents' discovery behavior, or support for network shares and uncommon filesystems. Complete the [unified configuration smoke checks](unified-configuration.md#verification), including TUI invocation on target operating systems, before publishing.

## References

- [OpenCode commands](https://opencode.ai/docs/commands/)
- [v1.19.3 command loader](https://github.com/anomalyco/opencode/blob/v1.19.3/packages/opencode/src/config/command.ts)
- [v2 command loader](https://github.com/anomalyco/opencode/blob/cec70f3ed6b64bf0e23a7c62325850ca25d3409b/packages/core/src/config/plugin/command.ts)
- [v2 command schema](https://github.com/anomalyco/opencode/blob/cec70f3ed6b64bf0e23a7c62325850ca25d3409b/packages/schema/src/config/command.ts)
