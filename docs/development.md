# Development

Use Node.js 24 LTS and Git. Desktop builds and full commit checks also require Rust stable with rustfmt and Clippy, plus the [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/) for your platform.

For desktop development on Ubuntu 24.04, install the native dependencies used by CI:

```bash
sudo apt-get update
sudo apt-get install -y \
  libwebkit2gtk-4.1-dev \
  libayatana-appindicator3-dev \
  librsvg2-dev \
  libxdo-dev \
  libssl-dev \
  patchelf \
  xdg-utils
```

Start the desktop app:

```bash
git clone https://github.com/glenncai/skill-sync.git
cd skill-sync
npm ci
npm run tauri dev
```

See [local packaging](building.md) for platform prerequisites, DMG/Windows/Linux commands, and output locations. To compile without bundling, use `npm run tauri build -- --no-bundle`.

Use the native app (`npm run tauri dev`) to check layout, keyboard navigation, Git, filesystem changes, native dialogs, and operating-system rendering. Unit and component tests use jsdom and mock desktop operations.

## Git hooks

`npm ci` or `npm install` enables Husky through `prepare`. If lifecycle scripts were disabled during installation, enable the hooks with `npm run prepare`.

Each local `git commit` runs these steps:

1. lint-staged applies Stylelint fixes to staged CSS, then formats supported files with Prettier and stages the result. Unstaged edits in partially staged files are temporarily hidden and restored.
2. `npm run check` runs formatting, TypeScript, ESLint, Stylelint, Knip, unit tests, Rust fmt, Clippy, and Rust tests. Lint warnings fail the check.
3. commitlint validates the message with `@commitlint/config-conventional`.

Any failed step aborts the commit. Validation uses the working tree after unstaged edits are restored. Full checks require the native prerequisites above; the first Rust run can take longer while dependencies compile.

Use [Conventional Commits](https://www.conventionalcommits.org/en/v1.0.0/) with an optional scope:

```text
feat: add skill directory settings
fix(sync): preserve existing skill directories
docs: clarify local builds
```

Check the latest message with `npm run commitlint -- --last --verbose`. CI and release workflows set `HUSKY=0` to skip local hooks.

## Checks

Run from the repository root:

```bash
npm run lint:staged
npm run check
npm run build
```

`lint:staged` fixes and formats staged files. `check` runs both groups below without rewriting files:

| Command                  | Checks                                            |
| ------------------------ | ------------------------------------------------- |
| `npm run check:frontend` | Prettier, TypeScript, all lint checks, unit tests |
| `npm run check:rust`     | rustfmt, Clippy, Rust tests                       |
| `npm run lint:code`      | Type-aware TypeScript/React rules and SonarJS     |
| `npm run lint:css`       | Stylelint standard CSS rules                      |
| `npm run lint:unused`    | Knip unused files, exports, and dependencies      |
| `npm test`               | Unit and component tests in jsdom                 |

`npm run lint` runs all three lint commands. Fix CSS with `npm run lint:css -- --fix`; format files with `npm run format`. Type checking covers source and root configuration files, with unchecked indexed access and exact optional property checks enabled.

As of October 21, 2026, `npm audit` reports seven high-severity entries along Stylelint's dependency chain for the same [braces advisory](https://github.com/advisories/GHSA-vfj7-8cjw-p6xm). Upstream has no patched release. These are development dependencies; the CSS check uses a fixed, repository-controlled glob. Check runtime dependencies separately with `npm audit --omit=dev`, and revisit the advisory when updating Stylelint.

VS Code recommends ESLint, Stylelint, Prettier, SonarQube for IDE, Tauri, and rust-analyzer. Workspace settings use the project's TypeScript version, format on save, and run Clippy through rust-analyzer. CLI checks provide the shared validation baseline; additional IDE inspections can differ.

From the repository root, run `npm run verify:opencode:matrix` for real OpenCode v1/v2 discovery checks. See [the validation guide](opencode-commands.md#checks) for test scope. The Rust suite also tests native command validation, preset link lifecycles, and unified import/deployment planning. Run the [unified configuration smoke checks](unified-configuration.md#verification) and [Qoder client checks](qoder.md#validation) separately.

## Application icons

The canonical vector artwork is `public/skill-sync-icon.svg`, used by the app header, favicon, and README. Regenerate desktop icons after updating it:

```sh
npm run tauri icon -- public/skill-sync-icon.svg
```

Keep the desktop PNG, ICO, and ICNS assets under `src-tauri/icons`. The GitHub mark is from [GitHub Octicons](https://github.com/primer/octicons) (MIT).

## CI

The **Release** workflow runs CI automatically for every push to `main`. To check another branch manually without preparing a release, open GitHub **Actions → CI → Run workflow** and select the branch to check. Both workflows check three platforms: Ubuntu 24.04 x86_64, macOS Apple Silicon, and Windows.

| Checks                                                                 | Runners             |
| ---------------------------------------------------------------------- | ------------------- |
| Frontend checks and rustfmt                                            | Ubuntu only         |
| Clippy, Rust tests, OpenCode v1/v2 discovery, native application build | All three platforms |

Each native build runs `npm run build` through Tauri's `beforeBuildCommand`, including TypeScript checks and the frontend build. See [releasing](releasing.md) for automatic release builds and version handling.
