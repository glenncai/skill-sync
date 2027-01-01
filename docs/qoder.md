# Qoder compatibility and verification

The legacy directory switches support the local user directories documented for Qoder IDE and
Qoder CLI:

| Library                  | Local destination                 | Scope |
| ------------------------ | --------------------------------- | ----- |
| `skills/<name>/SKILL.md` | `~/.qoder/skills/<name>/SKILL.md` | User  |
| `commands/qoder/`        | `~/.qoder/commands/`              | User  |

On Windows, the corresponding home directory is `%USERPROFILE%`. No Qoder
authentication is required by Skill Sync itself. These switches manage filesystem links. Use [Unified agent configuration](unified-configuration.md) for project deployment and managed files. Qoder controls permissions, activation, built-in commands, plugin commands and account settings; cloud runtimes are not managed.

## Command contract

Use a non-empty Markdown prompt with YAML frontmatter:

```md
---
description: Inspect the current Git diff
---

Identify potential regressions in the current changes.
```

- Use lowercase ASCII letters, digits, hyphens and underscores for filename stems
  and directory names. Skill Sync limits the invocation name to 100 characters
  and rejects Windows-reserved names for cross-platform portability.
- A file at `commands/qoder/git/review.md` is displayed as `/git:review`.
  Optional frontmatter `name` is a display label and does not change routing.
- `description` is required and must be a non-blank string. Other agent-specific
  metadata is preserved. Native OpenCode commands are not converted into Qoder
  commands; static shared prompts use a separate portable format.
- Skill Sync does not enable linked source files, linked directories or folders
  containing `SKILL.md` under the Commands tree. The latter are Qoder's special
  directory-command form; use the shared Skills directory instead.

## Validation

The Rust test suite covers Qoder's metadata rules, namespace discovery,
symlink/junction lifecycle, conflicts, broken-link cleanup, repository switching,
and commands-only Git clone/pull/push. It also exercises the same filesystem
lifecycle for every current skill preset. The native CI matrix runs these tests
on Linux, macOS and Windows, and separately exercises actual OpenCode v1/v2
discovery. For unified deployment, see the [native configuration smoke checks](unified-configuration.md#verification).

Client discovery is a separate check. Qoder's CLI requires authentication;
a filesystem test cannot establish that Qoder loads or invokes the content.
Before a release claiming compatibility with a specific Qoder version, record
the version and platform and run these checks with a signed-in test account
and a disposable library (do not replace existing personal commands):

1. Include a portable skill under `skills/skill-sync-smoke/SKILL.md` with name
   `skill-sync-smoke`, a description and a simple read-only prompt. Include
   `commands/qoder/smoke/review.md` using the example above.
2. Enable the Qoder skill link and Qoder commands in Skill Sync. In Qoder CLI,
   run `/skills reload`, then inspect `/skills` and `/commands` for
   `skill-sync-smoke` and `/smoke:review`. Restart the CLI if needed.
3. In Qoder IDE, restart or refresh discovery and check both names in the slash
   menu. Invoke each with a read-only task. Confirm that a same-named project
   resource or a disabled skill is not masking the user-level one.
4. Update both source files, commit and pull on another machine. Confirm that
   the updated content is visible after reloading and that linked files still
   point to the local library.
5. Disable each link, reload Qoder, and verify those entries no longer appear
   unless independently installed elsewhere. Confirm the library files and
   unrelated local content are intact. Repeat on macOS, Windows and Linux,
   including native junctions on Windows.

References: [Qoder IDE Skills](https://docs.qoder.com/extensions/skills),
[Qoder CLI Skills](https://docs.qoder.com/cli/Skills),
[Qoder IDE Commands](https://docs.qoder.com/user-guide/commands),
[Qoder CLI Commands](https://docs.qoder.com/cli/commands),
[Qoder CLI authentication](https://docs.qoder.com/cli/authentication).
