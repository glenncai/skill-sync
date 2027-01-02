<p align="center">
  <img src="docs/images/skill-sync-icon.png" width="112" alt="Skill Sync icon">
</p>

<h1 align="center">Skill Sync</h1>

<p align="center"><a href="README.md">English</a> · <a href="README.zh-TW.md">繁體中文</a></p>

Keep global and project-level **instructions, skills, and commands** in one Git library. Deploy native configuration for OpenCode, Qoder, Claude Code, Codex, and GitHub Copilot.

Maintain one source of truth. Skill Sync deploys links or managed files; Git transfers the source between computers.

## Get started

Requires Git. Supports macOS Apple Silicon, Windows x64, and Ubuntu 24.04 LTS x86_64.

Use GitHub, GitLab, or a self-hosted Git server. Configure authentication with system Git first.

Keep one or more of these paths in your repository:

| Content             | Example path                          |
| ------------------- | ------------------------------------- |
| Global instructions | `AGENTS.md`                           |
| Skill               | `skills/review-pull-request/SKILL.md` |
| Shared command      | `commands/shared/review-diff.md`      |
| Project profile     | `projects/backend/AGENTS.md`          |
| OpenCode command    | `commands/opencode/review-diff.md`    |
| Qoder command       | `commands/qoder/git/review.md`        |

1. Choose **Clone a repository** or **Use existing repository**. If you need to create a library first, open **I don't have a repository yet** for the setup guide. Existing checkouts require an `origin` remote.
2. In **Agent configuration**, select **Global** or use **Add project** to bind a Git checkout. Choose agents, click **Preview sync**, then apply.
3. Edit the library, preview and apply local synchronization again, then commit with Git and use **Push commits**.
4. On another computer, clone the same repository, configure the same scopes, and use **Pull** to receive and deploy updates.

Agents load deployed configuration without Skill Sync running. Some require a restart or reload. **Pull** reconciles configured scopes automatically; there is no background watcher.

See [Unified configuration](docs/unified-configuration.md) for migration, native paths, command compatibility and conflict handling. Use **Skills & commands** for legacy directory switches and **Settings** for Git and custom skill directories; see [Usage](docs/usage.md).

## Develop

Install Node.js 24 LTS, Rust stable, Git, and the [platform prerequisites](docs/development.md).

```bash
git clone https://github.com/glenncai/skill-sync.git
cd skill-sync
npm ci
npm run tauri dev
```

Run `npm run check` for code, CSS, unused-code, unit tests, and Rust checks after the [check prerequisites](docs/development.md) are installed.

Build installers with `npm run tauri build`; see the [platform packaging steps](docs/building.md).

## Documentation

- [Unified configuration and migration](docs/unified-configuration.md)
- [Usage and compatibility](docs/usage.md)
- [Development and checks](docs/development.md)
- [Local packaging](docs/building.md)
- [OpenCode commands validation](docs/opencode-commands.md)
- [Qoder compatibility and verification](docs/qoder.md)
- [Releasing](docs/releasing.md)
