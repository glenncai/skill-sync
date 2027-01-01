# Releasing Skill Sync

For local DMG, Windows, or Linux installers without a release, follow [the packaging guide](building.md).

1. Update the application version in `package.json`, `package-lock.json`, `src-tauri/Cargo.toml`, `src-tauri/Cargo.lock`, and `src-tauri/tauri.conf.json`, then merge the change into `main`.
2. Open **Actions → Release → Run workflow**, select `main`, and run it. No manual Tag or personal access token is required.
3. Wait for every job in the release workflow to succeed. The workflow reads the version from `package.json`, checks it against the other version files, and runs frontend and formatting checks on Linux plus Clippy, native Rust tests, and pinned OpenCode v1/v2 discovery checks across all three operating systems before creating the Tag. It uses the commit selected when the workflow was dispatched, even if `main` advances.
4. Review the draft GitHub Release, install each platform artifact, and complete the [native configuration smoke checks](unified-configuration.md#verification) before publishing it.

The draft includes:

- Linux x86_64 Debian package and AppImage, built on `ubuntu-24.04`
- macOS Apple Silicon DMG, built on `macos-latest`
- Windows NSIS installer and MSI installer, built on `windows-latest`

If a build fails, use **Re-run failed jobs** in the original workflow run. A draft may contain only some installers until all jobs succeed. A new run on the same commit can reuse its existing Tag and draft. The workflow refuses to move an existing Tag to a different commit or overwrite a published release; bump the version for a new release. The standalone **CI** workflow remains available by manual dispatch for development checks, but running it separately is not required for a release.

On Windows, drag the title bar and switch apps; background Git refreshes must not open console windows or show a refresh banner. Intel Macs, WSL, Linux ARM, and RPM-based distributions are intentionally unsupported. All installers are currently unsigned, so macOS Gatekeeper and Windows SmartScreen may show warnings.
