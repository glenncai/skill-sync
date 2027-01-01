# Releasing Skill Sync

For local DMG, Windows, or Linux installers without creating a tag, follow [the packaging guide](building.md).

Run **Actions → CI → Run workflow** on the branch before tagging. CI validates Linux, macOS Apple Silicon, and Windows; see the [check scope](development.md#ci).

Create and push a semantic-version tag that exactly matches `package.json`, `package-lock.json`, `src-tauri/Cargo.toml`, and `src-tauri/tauri.conf.json`:

```bash
git tag v0.1.0
git push origin v0.1.0
```

The release workflow verifies package and crate versions, runs frontend and formatting checks on Linux, and runs Clippy, native Rust tests, and pinned OpenCode v1/v2 discovery checks on all three operating systems. After verification, it builds a draft GitHub Release with:

- Linux x86_64 Debian package and AppImage, built on `ubuntu-24.04`
- macOS Apple Silicon DMG, built on `macos-latest`
- Windows NSIS installer and MSI installer, built on `windows-latest`

Review the draft release, install each platform artifact, and complete the [native configuration smoke checks](unified-configuration.md#verification) before publishing it. On Windows, drag the title bar and switch apps; background Git refreshes must not open console windows or show a refresh banner. Intel Macs, WSL, Linux ARM, and RPM-based distributions are intentionally unsupported. All installers are currently unsigned, so macOS Gatekeeper and Windows SmartScreen may show warnings.
