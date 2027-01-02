# Releasing Skill Sync

For local DMG, Windows, or Linux installers without a release, follow [the packaging guide](building.md).

1. To prepare a new release, update the application version in `package.json`, `package-lock.json`, `src-tauri/Cargo.toml`, `src-tauri/Cargo.lock`, and `src-tauri/tauri.conf.json`.
2. Merge into `main`. Every push to `main` automatically triggers **Release**, including CI; no manual Tag or personal access token is required. The workflow checks the version files, runs frontend and formatting checks on Linux, and runs Clippy, native Rust tests, and pinned OpenCode v1/v2 discovery checks on all three operating systems. It uses the triggering commit even if `main` advances. If the Tag is already published or belongs to another commit, the run performs CI and a native build on each platform without changing the release.
3. For a new version, wait for CI, Tag creation, and all platform bundles to succeed. Review the draft GitHub Release, install each platform artifact, and complete the [native configuration smoke checks](unified-configuration.md#verification) before publishing it.

The draft includes:

- Linux x86_64 Debian package and AppImage, built on `ubuntu-24.04`
- macOS Apple Silicon DMG, built on `macos-latest`
- Windows NSIS installer and MSI installer, built on `windows-latest`

If a build fails, use **Re-run failed jobs** in the original workflow run. A draft may contain only some installers until all jobs succeed. To retry a release for the current main commit, **Actions → Release → Run workflow** remains available. A run on the same commit can reuse its existing unpublished Tag and draft. An existing Tag on another commit is never moved, and a published release is never overwritten; bump the version for a new release. Standalone **CI** remains available by manual dispatch for other branches; running it separately is not required for a release.

On Windows, drag the title bar and switch apps; background Git refreshes must not open console windows or show a refresh banner. Intel Macs, WSL, Linux ARM, and RPM-based distributions are intentionally unsupported. All installers are currently unsigned, so macOS Gatekeeper and Windows SmartScreen may show warnings.
