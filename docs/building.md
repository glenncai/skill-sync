# Build installers locally

Build on the platform you want to run:

| Build computer                                  | Packages covered here  |
| ----------------------------------------------- | ---------------------- |
| macOS on Apple Silicon, with native ARM64 tools | DMG and `.app`         |
| Windows x64, with the MSVC Rust toolchain       | NSIS `.exe` and `.msi` |
| Ubuntu 24.04 LTS x86_64                         | `.deb` and `.AppImage` |

These are local builds: no Git tag or GitHub Actions run is needed. To build all platforms using GitHub Actions, see [releasing](releasing.md).

## 1. Install the shared tools

Install [Git](https://git-scm.com/downloads), [Node.js 24 LTS](https://nodejs.org/en/download), and [Rust stable through rustup](https://www.rust-lang.org/tools/install). Reopen your terminal after installation, then check:

```sh
git --version
node --version
npm --version
rustc -vV
cargo --version
```

Node should report `v24.x`. In `rustc -vV`, the host should match your computer: `aarch64-apple-darwin`, `x86_64-pc-windows-msvc`, or `x86_64-unknown-linux-gnu` respectively. On Apple Silicon, use native ARM64 tools rather than Rosetta.

Complete the native prerequisites in your platform section before continuing.

## 2. Get the source

```sh
git clone https://github.com/glenncai/skill-sync.git
cd skill-sync
npm ci
```

In Windows PowerShell, use `npm.cmd ci` in place of `npm ci`. All subsequent commands run from the `skill-sync` repository root. The first build needs network access to download Rust dependencies and packaging tools.

## 3. Package for your platform

### macOS: DMG

1. Install the Xcode Command Line Tools with `xcode-select --install` if they are not already installed. Let installation finish before building.
2. Complete the shared tools and source setup above.
3. Build a DMG with an ad-hoc signature for local use, then open the output folder:

```sh
APPLE_SIGNING_IDENTITY=- npm run tauri build -- --bundles dmg
open src-tauri/target/release/bundle/dmg
```

Open the generated `.dmg` and drag **Skill Sync** into **Applications**, then launch it from Applications. The `.app` is also available under `src-tauri/target/release/bundle/macos/`.

The `-` identity does not require an Apple Developer certificate and applies only to this command. It is not Developer ID signing or notarization; macOS may still require approval when the app is distributed to another computer. See [Tauri's signing guide](https://v2.tauri.app/distribute/sign/macos/) for distribution signing.

### Windows: NSIS and MSI

1. Install Microsoft C++ Build Tools with the **Desktop development with C++** workload and Windows SDK. Ensure the WebView2 Runtime is installed, following [Tauri's Windows prerequisites](https://v2.tauri.app/start/prerequisites/#windows).
2. Install Rust with the `x86_64-pc-windows-msvc` host and complete the source setup above.
3. In PowerShell, build both installer formats:

```powershell
npm.cmd run tauri build -- --bundles "nsis,msi"
Get-ChildItem ./src-tauri/target/release/bundle/nsis/
Get-ChildItem ./src-tauri/target/release/bundle/msi/
```

MSI packaging requires the Windows **VBScript** optional feature. If you only need an `.exe`, use `npm.cmd run tauri build -- --bundles nsis` instead. See the [Windows installer guide](https://v2.tauri.app/distribute/windows-installer/) for MSI prerequisites.

Open either the generated NSIS `.exe` or `.msi` and follow the installation wizard. These steps do not configure Windows code signing; SmartScreen may display a warning.

### Ubuntu 24.04: Debian package and AppImage

1. Install the native compiler, libraries, and packaging dependencies:

```sh
sudo apt-get update
sudo apt-get install -y \
  build-essential curl wget file \
  libwebkit2gtk-4.1-dev \
  libayatana-appindicator3-dev \
  librsvg2-dev libxdo-dev libssl-dev \
  patchelf xdg-utils
```

2. Complete the shared tools and source setup above, then build both formats:

```sh
npm run tauri build -- --bundles deb,appimage
ls src-tauri/target/release/bundle/deb/
ls src-tauri/target/release/bundle/appimage/
```

3. Install the `.deb`, replacing `<generated-file>` with the filename from the output folder:

```sh
sudo apt install "./src-tauri/target/release/bundle/deb/<generated-file>.deb"
```

Alternatively, mark the generated AppImage executable and run it, replacing the placeholder first:

```sh
chmod +x "./src-tauri/target/release/bundle/appimage/<generated-file>.AppImage"
"./src-tauri/target/release/bundle/appimage/<generated-file>.AppImage"
```

If an AppImage reports a missing FUSE library on Ubuntu 24.04, install `libfuse2t64` with `sudo apt install libfuse2t64`. See the [AppImage FUSE guide](https://docs.appimage.org/user-guide/troubleshooting/fuse.html). These packages target Ubuntu 24.04 x86_64; other Linux distributions are outside this project's supported builds.

## Output locations

Paths are relative to the repository root and assume the commands above, with no custom Cargo target directory or `--target`/`--debug` overrides. Filenames include the version and architecture; use the filename actually generated.

| Package           | Output directory                            |
| ----------------- | ------------------------------------------- |
| macOS DMG         | `src-tauri/target/release/bundle/dmg/`      |
| macOS application | `src-tauri/target/release/bundle/macos/`    |
| Windows NSIS      | `src-tauri/target/release/bundle/nsis/`     |
| Windows MSI       | `src-tauri/target/release/bundle/msi/`      |
| Debian            | `src-tauri/target/release/bundle/deb/`      |
| AppImage          | `src-tauri/target/release/bundle/appimage/` |

`npm run build` builds only the frontend. The Tauri packaging commands above build the frontend and Rust application and create installers; a separate frontend build is not required. For a release-mode executable without installers, use `npm run tauri build -- --no-bundle`.

After installation, open Skill Sync, select a Git library, and follow the [configuration guide](unified-configuration.md). Git must remain installed on the computer running the app.

References: [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/), [DMG](https://v2.tauri.app/distribute/dmg/), [Windows installers](https://v2.tauri.app/distribute/windows-installer/), [Debian packages](https://v2.tauri.app/distribute/debian/), and [AppImage](https://v2.tauri.app/distribute/appimage/).
