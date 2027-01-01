# Releases: signing, checksums, SBOM, and provenance

This page describes what an Iqleb release contains, which evidence comes with the files, and what the release process currently covers. [`.github/workflows/release.yml`](../../.github/workflows/release.yml) builds every release.

## Evidence that comes with a release

| Evidence | What it shows |
|---|---|
| Authenticode signatures on the Windows executables, DLL and package | The publisher, so that Windows and its Smart App Control layer trust the files without a warning. [Smart App Control](../platform/windows-smart-app-control.md) describes what happens to an unsigned binary. The Windows files of v0.1.0 are not signed; see [Current status](#current-status). |
| Developer ID signatures and Apple notarization on the macOS app, disk image and command line | The publisher, and that Apple accepted the files. See [macOS signing](releases/macos-signing.md). |
| `SHA256SUMS` | That a download is byte for byte the released file. It works on any system and does not depend on a signature. |
| CycloneDX SBOMs, one file per component and target | The dependencies of the command line, the desktop app, the shell extension and the frontend. |
| `cargo auditable` metadata inside the binaries | The Rust dependencies of a binary, so a scanner can audit it without the release page. |
| A build provenance attestation on every release file, signed through Sigstore | Which workflow run and which source commit produced the exact bytes. `SHA256SUMS` shows only that the bytes are unmodified since upload. |

A signed package is also a prerequisite for winget and for unpackaged Win32 listings in the Microsoft Store ([archived roadmap](../archive/roadmap.md), section 4.13). A full, non-sparse Windows 11 MSIX does not need a commercial certificate, because the Microsoft Store signs it again after submission; see [Microsoft Store](../platform/microsoft-store.md).

## Current status

v0.1.0 covers Windows, Linux and macOS.

- Windows: signing is not set up, and the files of v0.1.0 are not signed. The [signature gate](releases/verification-and-signing.md#the-signature-gate) lets only v0.1.0 and its prereleases through unsigned, so every later version needs signed Windows files. Signing is planned with a Certum certificate, which is not issued yet. The workflow still contains steps for Azure Trusted Signing instead. They stay off until the `windows` job names the `release` environment and can read its signing secrets; see [How signing is wired](#how-signing-is-wired).
- macOS: the `macos` job signs and notarizes its files. It passed a dry run on 2026-12-25; see [macOS signing](releases/macos-signing.md).
- Linux: no certificate gates the `.deb`, so Windows signing does not block the Linux files.

[Dry runs](releases/packaging-and-publishing.md#dry-runs) lists which parts of the workflow have run on GitHub Actions. Which workflows run automatically is in [Current Actions status](../ci.md#current-actions-status).

A build assembled outside GitHub Actions has no provenance attestation, because the Sigstore signing of `actions/attest-build-provenance` needs the OIDC identity of Actions. The build, package and checksum steps of the `linux` job also run in a local Docker container, as they did on 2026-08-15 ([Linux limitations](../platform/linux/07-known-limitations-v1.md#known-limitations-v1)). The system packages for the Tauri build must include `xdg-utils`.

## What a release contains

A tagged release (`v*`) has twenty-two assets:

- nine from the `windows` job
- four from the `linux` job
- six from the `macos` job
- three that the `publish` job writes: the change list, the release manifest and the checksum manifest

When the `macos` job fails, the release goes out without its six files; see [When the macOS build fails](releases/macos-signing.md#when-the-macos-build-fails).

| Asset | What it is |
|---|---|
| `Iqleb_<version>_x64-setup.exe` | The per-user Windows installer: the desktop app, the `iqleb` CLI, the Explorer menu files and the notices in one folder. It registers the menu after the install and removes it before the uninstall. See [Building the Windows installer locally](releases/local-builds.md#building-the-windows-installer-locally). |
| `iqleb-windows-x64.zip` | The Explorer context-menu bundle: `iqleb-app.exe`, `iqleb_shell_ext.dll` and `iqleb-sparse.msix` beside an `Assets\` folder of logos, `LICENSE` and `THIRD-PARTY-NOTICES.md`. Register it with `iqleb-app.exe register-context-menu`. |
| `iqleb-cli-x64.exe` | The standalone Windows CLI (`iqleb convert …`), for use without the desktop app. You can rename it to `iqleb.exe` on your `PATH`. |
| `LICENSE`, `THIRD-PARTY-NOTICES.md` | Iqleb's license and the third-party notices, for `iqleb-cli-x64.exe`, which is a single file and cannot carry them. |
| `iqleb-cli-windows-x64.cdx.json`, `iqleb-desktop-windows-x64.cdx.json`, `iqleb-shell-ext-windows-x64.cdx.json`, `iqleb-frontend.cdx.json` | CycloneDX (1.3, JSON) bills of materials of the Windows components and the frontend. See [Verifying the SBOMs](releases/verification-and-signing.md#verifying-the-sboms). |
| `Iqleb_<version>_amd64.deb` | The Debian and Ubuntu package: the Linux desktop app with the `iqleb` CLI, its man pages and its shell completions. |
| `iqleb-cli-x64.tar.gz` | The standalone Linux CLI plus `LICENSE` and `THIRD-PARTY-NOTICES.md`. |
| `iqleb-cli-linux-x64.cdx.json`, `iqleb-desktop-linux-x64.cdx.json` | The same bills of materials for the Linux components. |
| `Iqleb_<version>_universal.dmg` | The macOS desktop app for macOS 13 or later, one build for Apple silicon and Intel, with the `iqleb` CLI and the [Finder Quick Action](../platform/macos.md) inside. |
| `iqleb-cli-macos-universal.tar.gz` | The standalone macOS CLI for both architectures, plus `LICENSE` and `THIRD-PARTY-NOTICES.md`. |
| `iqleb-cli-macos-arm64.cdx.json`, `iqleb-cli-macos-x64.cdx.json`, `iqleb-desktop-macos-arm64.cdx.json`, `iqleb-desktop-macos-x64.cdx.json` | The same bills of materials for the macOS components, one per architecture. |
| `iqleb-changes.md` | Every change in the release: the version's `CHANGELOG.md` section. The release text itself only counts them by kind, because GitHub accepts at most 125,000 characters in it. |
| `iqleb-release-manifest.json` | The source commit, the app version, and for each package its SHA-256 and the SBOM files that cover it. See [The release manifest](releases/packaging-and-publishing.md#the-release-manifest). |
| `SHA256SUMS` | SHA-256 of the twenty-one files above, in `sha256sum` format. One manifest covers every platform. |

Every binary in the table is built with `cargo auditable`, which puts the dependency list inside the binary, except the desktop app in the Linux `.deb`; see [How the SBOMs and provenance are wired](releases/verification-and-signing.md#how-the-sboms-and-provenance-are-wired).

The installer carries the same `iqleb-app.exe` as the zip: `release.yml` packs it with `pnpm tauri bundle`, which does not compile it again.

### WebView2 on Windows

The Windows desktop app draws its window with the Microsoft WebView2 runtime. The installer neither downloads nor contains the runtime. Iqleb uses the copy that Windows 11 already has, so the installation causes no network traffic.

`bundle.windows.webviewInstallMode` in `src-tauri/tauri.conf.json` sets this to `skip`. These are the modes, with the sizes from the Tauri documentation:

| Mode | Added to the installer | On a machine without the runtime | Network during install |
|---|---|---|---|
| `skip` (used by Iqleb) | nothing | the app shows a message naming the missing runtime, then exits | no |
| `downloadBootstrapper` (the Tauri default) | nothing | downloads and installs it | yes, when the runtime is missing |
| `embedBootstrapper` | about 1.8 MB | downloads and installs it | yes, when the runtime is missing |
| `offlineInstaller` | about 127 MB | installs it | no |
| `fixedRuntime` | about 180 MB, shipped beside the app | the shipped copy is used | no |

The setting applies only to the MSI and NSIS installers that Tauri makes. `build-and-package.ps1 -Installer` and `release.yml` both build the NSIS installer. `iqleb-windows-x64.zip` has no installer and needs the same runtime.

#### When the runtime is missing or damaged

`iqleb-app.exe` checks for the runtime before it opens a window. In both cases below it shows a native Windows message box and exits with code 1:

- The runtime is missing. The message names the Microsoft Edge WebView2 Runtime and says how to install it on a computer without a connection, with the Evergreen Standalone Installer from Microsoft.
- The runtime is present but does not start. The message says that the runtime may be damaged, names the same installer as the repair, and gives the reason that Windows reported.

Neither message has a link. The app opens no browser and downloads nothing.

The `missing-webview2` scenario of the [real-app tests](real-app-tests.md#scenarios) checks both messages on Windows by pointing WebView2 at an empty folder and at a damaged one. The texts are in `src-tauri/src/shell_strings.rs`.

These cases are not tested on a clean Windows machine: an installer built with `skip` on a machine without the runtime, the missing-runtime message on such a machine, and the files of `iqleb-windows-x64.zip` from a release.

## Topic guides

| Guide | Covers |
|---|---|
| [Local builds](releases/local-builds.md) | Build inputs of the desktop app, WebView2 notes, local `.deb` builds and local Windows installer builds. |
| [Verification and signing](releases/verification-and-signing.md) | Verifying checksums, SBOMs, build provenance and Authenticode signatures, and the Azure Trusted Signing setup. |
| [macOS signing](releases/macos-signing.md) | macOS files and architectures, the Apple secrets, notarization, the checks in the job, and how a tag differs from a dry run. |
| [Packaging and publishing](releases/packaging-and-publishing.md) | Bundled notices, the artifact-to-component map and SBOM files, cutting a release, publishing the `iqleb-*` crates, and regenerating `SHA256SUMS`. |

## How signing is wired

The Windows signing steps in the workflow use Azure Trusted Signing through OIDC (`azure/login` and `azure/artifact-signing-action`) and the GitHub environment `release`. `scripts/windows/verify-signatures.ps1` is the gate after them. They are not active, and signing is planned with a Certum certificate instead. The full setup of the Azure steps and the table of secrets are in [How signing is wired](releases/verification-and-signing.md#how-signing-is-wired).

macOS signing uses a Developer ID certificate and an App Store Connect API key from the same environment; see [macOS signing](releases/macos-signing.md).

## Cutting a release

Only the project owner tags, releases and publishes Iqleb. In short, the owner assembles `CHANGELOG.md` from `docs/changes/` with `cargo xtask release-notes`, commits with `IQLEB_RELEASE_COMMIT=1` and pushes the `v*` tag. [Cutting a release](releases/packaging-and-publishing.md#cutting-a-release) has every step, including the version bump and the website data.
