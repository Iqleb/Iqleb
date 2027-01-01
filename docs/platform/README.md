# Platform guides

These pages cover packaging, file-manager integration and platform tests for Windows, Linux and macOS.

## Packages and file-manager integration

| Page | Covers |
|---|---|
| [Windows right-click menu](windows-context-menu.md) | The "Convert with Iqleb" menu in Explorer: behavior, registration on Windows 10 and Windows 11, notifications, and the `IExplorerCommand` COM DLL, sparse MSIX package and signing for Windows 11 |
| [Linux](linux.md) | The `.deb` package, the CLI tarball, and the "Convert with Iqleb" action in Nautilus, Nemo, Caja, Dolphin and Thunar; also the web view and the screen reader Orca |
| [macOS](macos.md) | The Finder Quick Action: how the app installs it, the generator and scripts, packaging, and a manual test checklist |
| [Microsoft Store package](microsoft-store.md) | The full, non-sparse MSIX package for Windows 11: design, runtime behavior, build and test steps, and recorded checks |
| [Microsoft Store listing](microsoft-store-listing.md) | The Partner Center submission text: descriptions, keywords, privacy statement, `runFullTrust` notes and checklists |
| [Smart App Control](windows-smart-app-control.md) | What to do when Smart App Control blocks `cargo` or `rustup` with OS error 4551 |

## Acceptance record

The [desktop acceptance record](desktop-v8-acceptance.md) says what was tried in the packaged app on Windows 11 and Ubuntu 24.04, with a result for every scenario and for the screens compared with the design, and what was not tried.

## Manual tests on Windows 11

These procedures need a computer with Windows 11.

| Page | Covers |
|---|---|
| [Setup and core functions](win11-testing-guide.md) | Environment, a local test certificate, package registration and core checks |
| [Installer lifecycle](win11-lifecycle-testing.md) | `scripts/windows/installer-lifecycle.ps1`, which installs, upgrades and uninstalls the NSIS installer as a standard user and checks each step, and the remaining manual checks |
| [Image formats](win11-image-testing.md) | The right-click menu for the image extensions, quality sliders, and drag and drop in the window |

## Manual tests on Linux and macOS

- Linux: the [validation checklist](linux/09-validation-checklist.md) and its [results template](linux/10-results-template.md)
- macOS: the [manual verification checklist](macos.md#manual-macos-verification-checklist), which needs a Mac
