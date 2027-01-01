# Building release packages locally

This page covers the build inputs of the desktop app and how to build the Linux `.deb` and the Windows installer on your own machine. It is part of [Releases: signing, checksums, SBOM, and provenance](../releases.md).

## Build inputs of the desktop app

The desktop app takes three facts at compile time, which the `app_info` command reports ([Desktop IPC notes](../../architecture/desktop-ipc/app-history-and-files.md#app_info)). The app reads no clock and runs no program for them at run time.

| Input | Fact | When unset |
|---|---|---|
| `SOURCE_DATE_EPOCH` | Release date: the UTC calendar day of that Unix time | The committer date of `HEAD`, from `git log -1 --format=%ct`; no date when Git is not available |
| `IQLEB_BUILD_COMMIT` | Commit shown in the build details | `git rev-parse --short=9 HEAD`; no commit when Git is not available |
| `IQLEB_SIGNED_PUBLISHER` | Publisher name of a signed build | The build reports no publisher, which the app shows as not signed |

- Set `IQLEB_SIGNED_PUBLISHER` only in a build whose artifacts are then signed by that publisher ([How signing is wired](../releases.md#how-signing-is-wired)). The app does not check a signature itself. The `macos` job of `release.yml` sets the variable when it signs ([macOS signing](macos-signing.md#what-the-job-does)).
- A build from a source archive without a `.git` folder needs `SOURCE_DATE_EPOCH` and `IQLEB_BUILD_COMMIT` to report a date and a commit.
- Cargo rebuilds the app when one of the three variables changes or when `HEAD` moves.

`src-tauri/build.rs` resolves the first two inputs. `src-tauri/src/commands/app_info.rs` reads the third.

## Building the .deb locally

`scripts/linux/build-deb.mjs` builds the Linux `.deb` in Docker with one command, on any machine with Docker, Windows included. It needs neither a Linux host nor GitHub Actions:

```sh
node scripts/watch-command.mjs --name build-deb -- node scripts/linux/build-deb.mjs
```

It writes `Iqleb_<version>_amd64.deb` and a `SHA256SUMS` for it to `target/linux/`. `--out <dir>` picks another folder. Never use `dist/frontend/`: `pnpm build` writes that folder, and the desktop app embeds it as its frontend.

### Build steps

1. The script builds the image of `scripts/linux/docker/Dockerfile.build`. The image holds:
   - the digest-pinned `ubuntu:24.04`, the system of the `linux` job
   - the apt packages of `.github/actions/setup-rust`
   - the pinned Rust toolchain (`1.100.1`)
   - Node 22, checked against its SHA-256
   - the pnpm version of `packageManager` in `package.json`
2. It exports the tracked files of the working tree with `git archive`, so untracked and ignored files never reach the build. The archive has no `.git` folder, so the script passes `SOURCE_DATE_EPOCH` and `IQLEB_BUILD_COMMIT` from Git ([Build inputs](#build-inputs-of-the-desktop-app)).
3. In the container, `scripts/linux/docker/build-in-container.sh` runs `pnpm install --frozen-lockfile`, `pnpm build` and `pnpm tauri build --bundles deb`, and then the [package checks](#package-checks).
4. On the host, the script checks the `.deb` against `SHA256SUMS` and runs the [install checks](#install-checks).

The cargo target, the cargo registry, the cargo Git checkouts and the pnpm store live in the Docker volumes `iqleb-deb-target`, `iqleb-deb-cargo-registry`, `iqleb-deb-cargo-git` and `iqleb-deb-pnpm-store`, so a second build is incremental.

### Package checks

These checks run before the package leaves the build container:

- `cargo xtask check-release-layout --layout deb` checks the unpacked payload.
- `desktop-file-validate` checks the desktop entry.
- `scripts/linux/deb-checks.mjs` checks the control fields: `Package` is present, `Version` is the workspace version, `Architecture` is `amd64`, and `Depends` names `libwebkit2gtk-4.1-0` and `libgtk-3-0`. It also checks that the installed desktop entry matches `src-tauri/linux/iqleb.desktop`.

The `linux` job of `release.yml` runs the same `check-release-layout` and `deb-checks.mjs` checks on the `.deb` it builds.

### Install checks

The install checks run in `ubuntu:24.04`, `ubuntu:26.04`, `debian:12` and `debian:13`, all digest-pinned. A separate container downloads the needed packages first. The check itself runs with `--network none`. In each system, `scripts/linux/docker/install-check.sh`:

1. installs the `.deb`
2. fails when `ldd` reports a missing library or an undefined symbol for `iqleb` or `iqleb-app`
3. runs `iqleb --version`
4. converts a CSV to Parquet and reads it back with `iqleb inspect`
5. checks that `man iqleb` resolves to an installed page
6. removes the package with `apt-get remove`, and fails if any file of the package stays behind

`--check <dir>` builds nothing. It runs the install checks on the `.deb` that is already in `<dir>`, then starts the CLI of `iqleb-cli-x64.tar.gz` there on the same systems and on Fedora. The folder must hold both files, and the `.deb` must have the workspace version. The `linux` job of `release.yml` runs `--check` on the files it ships. A local build writes no tarball, so `--check` refuses its folder; the build has already run the install checks on its `.deb`.

The real-app scenarios run against the `.deb` with `scripts/linux/e2e-deb.mjs` ([Real-app tests](../real-app-tests.md#running-it-on-linux-against-the-installed-deb)).

### The desktop entry

`cargo xtask gen-linux-actions` generates `src-tauri/linux/iqleb.desktop`, which `bundle.linux.deb.desktopTemplate` names. To change the entry, edit `xtask/src/linux_actions.rs` and run the generator again. Never edit the file itself.

The entry opens files with `%F`, sits in `Categories=Utility;`, carries a `Comment` in English, Arabic, Spanish and French, and lists in `MimeType` the media type of every format Iqleb reads.

## Building the Windows installer locally

`scripts/windows/build-and-package.ps1 -Installer` builds the Windows deliverables with one command on a Windows 11 machine with the [prerequisites](../../platform/win11-testing-guide.md) installed:

```powershell
node scripts/watch-command.mjs --name installer -- powershell -NoProfile -File scripts\windows\build-and-package.ps1 -Installer
```

The script:

1. builds the frontend, the release app and the shell extension
2. generates the sparse manifest, packs the msix and signs it with `dev-cert\iqleb-dev.pfx`
3. builds the CLI
4. stages the files the installer places beside `iqleb-app.exe` into `target\installer-files`
5. runs `pnpm tauri build --bundles nsis --config src-tauri\windows\installer.conf.json`
6. signs the installer with the same certificate
7. writes `dist\release\`, which is outside the `dist\frontend\` folder the app embeds
8. prints `SIGNED` or `UNSIGNED` for the installer, the CLI, the app, the DLL and the msix through `scripts/windows/verify-signatures.ps1 -Report`

| File in `dist\release\` | What it is |
|---|---|
| `Iqleb_<version>_x64-setup.exe` | The NSIS installer. |
| `iqleb-windows-x64.zip` | The staged folder of `stage-install-dir`, zipped. |
| `iqleb-cli-x64.exe` | The standalone CLI. |
| `SHA256SUMS` | Checked at once with `cargo xtask verify-checksums` and the three files expected. |

| Option | Effect |
|---|---|
| `-PfxPath <file>` | Uses another signing certificate. |
| `-Version <x.y.z>` | Sets the version of the installer and the sparse package, for an upgrade candidate. |
| `-ReleaseDir <dir>` | Writes somewhere other than `dist\release`. |

### Building without a certificate

When no certificate is at `-PfxPath`, `-Installer` packs an unsigned msix and an unsigned installer, prints `UNSIGNED` for each file and still exits 0. An unsigned msix does not register, and the installed app falls back to the registry menu entries ([coexistence](../../platform/windows-context-menu/5-windows-11-architecture-iexplorercommand--sparse-msix/6-coexistence-with-the-hkcu-verbs-win10-vs-win11.md)).

### NSIS toolchain

Tauri's NSIS bundler downloads the NSIS toolchain from GitHub into its cache the first time it runs. That is build-time tooling on the build machine. The installer downloads nothing, and Iqleb's own code contains no networking.

### Installer configuration

The installer is configured in `src-tauri/tauri.windows.conf.json`. `tauri build` reads that file only on Windows, so the Linux build is unaffected.

| Setting | Value and reason |
|---|---|
| `bundle.targets` | `["nsis"]`. |
| `mainBinaryName` | Keeps the installed exe `iqleb-app.exe`, the name the shell extension starts. |
| `installMode` | `currentUser`: installs into the user's profile with no elevation, matching the per-user sparse-package registration. |
| `installerIcon`, `uninstallerIcon` | `icons/icon.ico`, the app's own icon, in place of the NSIS default. |
| `languages` | English, Arabic, Spanish and French, with the language selector shown. The NSIS language set of the pinned `@tauri-apps/cli` 2.12.5 includes Arabic. |
| `webviewInstallMode` | Stays `skip` from `tauri.conf.json`: the installer neither downloads nor carries the WebView2 bootstrapper ([WebView2 on Windows](../releases.md#webview2-on-windows)). The generated `installer.nsi` still contains [URL text](#url-text-in-the-generated-script). |
| `installerHooks` | `src-tauri/windows/hooks.nsh`, described in the sections below. |

The extra files are declared in `src-tauri/windows/installer.conf.json`, which only a packaging run passes with `--config`. `tauri-build` copies every declared resource during each `cargo build`, so declaring files that only a packaging run produces in `tauri.windows.conf.json` would break every Windows `cargo build`.

### Installed files

An installed directory holds `iqleb-app.exe`, `iqleb.exe`, `iqleb_shell_ext.dll`, `iqleb-sparse.msix`, `Assets\` with the three package logos, `LICENSE`, `THIRD-PARTY-NOTICES.md` and `uninstall.exe`. Check it with:

```powershell
cargo xtask check-release-layout --layout windows-installer --dir <dir>
```

In an installed directory, `app_info` reports `installKind` `windows-installer` and `cliInstalled` true. An extracted zip reports `windows-zip` ([Desktop IPC notes](../../architecture/desktop-ipc/app-history-and-files.md#app_info)).

The installer makes a Start-menu shortcut named Iqleb. It makes a desktop shortcut only when a box on the finish page is ticked. Tauri's template writes no launch-at-login entry and sends nothing.

The uninstaller offers an unticked box that deletes `%APPDATA%\com.iqleb.desktop` and `%LOCALAPPDATA%\com.iqleb.desktop`. A silent uninstall keeps both.

### Silent install and uninstall

The installer works per user and asks for no administrator rights. There is no per-machine install, and Iqleb reads no policy settings. The desktop app needs the WebView2 runtime, which Windows 11 has; the installer does not bring it ([WebView2 on Windows](../releases.md#webview2-on-windows)).

| Command | Effect |
|---|---|
| `<setup>.exe /S` | Installs without a window |
| `<setup>.exe /S /D=<dir>` | The same, into `<dir>` |
| `<dir>\uninstall.exe /S` | Removes Iqleb without a window. It keeps the settings, the conversion history and the key `HKCU\Software\Iqleb`, where the installer remembers its folder |

[Windows install lifecycle](../../platform/win11-lifecycle-testing.md) lists what an install and an uninstall must leave.

### Registering and removing the Explorer menu

The hooks leave the registry and the sparse package to `iqleb-app.exe` and never touch them themselves.

After install, the hook runs `iqleb-app.exe register-context-menu`. A failure shows its exit code in the installer's details and does not stop the install. What happens next depends on the system and the build:

- A signed build on Windows 11 tries at its next start to register the menu package when none is registered.
- On Windows 10, and with an unsigned build, a start only corrects menu entries that exist. The details therefore say to run the installer again if the menu is missing. Running `iqleb-app.exe register-context-menu` in the install folder does the same.

Before uninstall, the hook runs `unregister-context-menu` up to ten times, half a second apart, until it exits with 0. If it still fails after the tenth time, the uninstaller stops before it deletes a file, with "Unable to uninstall!" and exit code 2. Without the app, nothing could remove the menu, and a second run can finish.

- The uninstaller works from a copy in the temp folder, so only a caller that passes `_?=<install folder>` gets that exit code.
- If the command can never succeed, delete `iqleb-app.exe` by hand. The uninstaller then goes on, and the menu stays.

The uninstaller goes on although the menu stays in two more cases: when it runs with `/UPDATE`, and when an installer runs it visibly in place, as in an upgrade. That installer registers the menu again. If the user cancels that installer instead, the menu stays without the app.

### Deleting files that are in use

After it has run `unregister-context-menu`, the uninstall hook tries ten times each to delete `iqleb-app.exe` and `iqleb_shell_ext.dll`. `dllhost.exe` can hold the DLL. The hook then asks Windows with `MoveFileEx` to delete the DLL at the next restart, and removes `$INSTDIR` with `RMDir /REBOOTOK`.

Scheduling that deletion needs administrator rights, which a per-user uninstall has only when it runs elevated. When the call fails, the details say that the deletion could not be scheduled and name the file to delete by hand, and the install folder stays.

Neither `MoveFileEx` nor `RMDir /REBOOTOK "$INSTDIR"` runs when the uninstaller runs with `/UPDATE` or visibly in place (`_?=<install folder>`, as during a visible upgrade), even when elevated.

### Replacing a running or open app

Tauri's template asks which programs have `iqleb-app.exe` open (`CheckIfAppIsRunning`) and takes each one for a running Iqleb. It stops when the user may not close that program, and a silent run closes any other. Microsoft Defender and the inventory service of Windows open the file right after an install, so the hooks delete `iqleb-app.exe` before the template asks, in an upgrade and in an uninstall.

The install hook works in two stages:

1. It asks for a deletion that takes effect at once (`FileDispositionInfoEx` with POSIX semantics). While Iqleb runs, Windows refuses that deletion.
2. If the file is still there, the hook runs the template's check itself, which closes Iqleb or stops the install, and deletes the file after that.

The second deletion covers a program that opens the file as Iqleb ends and lets no other program write to it. Without that deletion, such a program makes a silent upgrade skip the new file, keep the old program and still exit with 0.

FAT and exFAT drives also refuse a deletion that takes effect at once. The installer then overwrites the old file.

The uninstall hook runs the template's check before it removes anything, when an `iqleb-app.exe` process exists or a program forbids the deletion. After that, only a program that keeps the file from disappearing for more than five seconds can still leave Iqleb half removed. A second uninstall then removes the rest.

### The PATH entry

The hooks run `iqleb-app.exe add-to-path` after install and `iqleb-app.exe remove-from-path` before uninstall, so a new terminal finds `iqleb`. A terminal that was open before keeps its old `PATH`.

The app edits `HKCU\Environment\Path`, not NSIS, whose strings end at a fixed length and would cut a long `PATH`. `add-to-path`:

- appends the install folder unless an entry for it is there
- keeps every other character and the registry type
- refuses a result over 32,766 characters or a `Path` value that is not text
- tells running programs with `WM_SETTINGCHANGE`

The uninstaller removes only the install folder from `Path`, and a `Path` value that is empty afterward. It repeats `remove-from-path` as it repeats `unregister-context-menu`, but a failure never stops the uninstall: the details then name the folder to take out of the `PATH` by hand. An entry for a missing folder does no harm, and a `Path` value that is not text would otherwise block every uninstall.

A silent upgrade leaves the entry where it is. An interactive upgrade that uninstalls the old version first removes the entry and adds it again at the end.

### The installer in the release workflow

The `windows` job of `release.yml` signs `iqleb-app.exe`, `iqleb.exe`, `iqleb_shell_ext.dll` and the msix before it builds the installer, so the installer carries the signed files. It then signs the installer and expects it in `SHA256SUMS`. While signing is not set up, the job skips the signing steps ([How signing is wired](verification-and-signing.md#how-signing-is-wired)).

The job runs `pnpm tauri bundle --bundles nsis` rather than `tauri build`, because a new compile would replace the signed `iqleb-app.exe`. Bundling does not change the bytes of the exe.

The installer steps of `release.yml` have not yet run on GitHub Actions ([current Actions status](../../ci.md#current-actions-status)).

`scripts/windows/installer-lifecycle.ps1` installs, upgrades and uninstalls the installer and checks each step ([Windows 11 lifecycle testing](../../platform/win11-lifecycle-testing.md)).

### URL text in the generated script

`installer.nsi` is rendered from Tauri's NSIS template, which Iqleb does not override. Its URL text is in NSIS comments and in one `NSISdl::download` of the WebView2 bootstrapper under `!if "${INSTALLWEBVIEW2MODE}" == "downloadBootstrapper"`. With `skip` the script defines that name as empty, so `makensis` compiles the branch out.

The requirement is that the built installer has no download step and no bootstrapper, not that the script holds no URL text. An override would mean maintaining a copy of the whole template and merging it at every Tauri CLI upgrade.

Search the generated `target/release/nsis/x64/installer.nsi` for `http://` and `https://` after each of these changes:

- a Tauri CLI upgrade
- a change to `webviewInstallMode`
- setting a homepage, which the template writes to the uninstall registry keys

Every match must be a comment or sit in a branch that the script's own `!define` lines compile out.
