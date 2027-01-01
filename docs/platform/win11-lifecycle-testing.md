# Windows 11 install / uninstall / upgrade lifecycle testing

This page describes the script that checks the lifecycle of the real Windows installer: install, register, use, upgrade in place, uninstall and install again. [Manual checks](#manual-checks) lists the checks that a script cannot decide. For environment setup and the functional menu checks, see the [Windows 11 testing guide](win11-testing-guide.md).

The installer registers and removes the menu only through `iqleb-app.exe register-context-menu` and `unregister-context-menu` ([registration lifecycle in the installer](windows-context-menu/5-windows-11-architecture-iexplorercommand--sparse-msix/7-registration-lifecycle-in-the-future-installer.md#registration-lifecycle-in-the-installer)). The script proves that these verbs, and the installed layout they depend on, work from a standard (non-elevated) user account against the directory the installer wrote, not only from the repository's staging folder.

## Before you start

- Complete Parts 1 to 3 of the [testing guide](win11-testing-guide.md): toolchain, Developer Mode, and a local dev certificate trusted by the machine.
- Use a [profile without Iqleb](#a-profile-that-already-holds-iqleb).
- Do not elevate. An elevated run can mask per-user registration bugs (see [Findings](#findings)), and the script refuses to run elevated.

## Building the installers

```powershell
node scripts/watch-command.mjs --name installer -- powershell -NoProfile -File scripts\windows\build-and-package.ps1 -Installer
```

This writes `dist\release\Iqleb_<version>_x64-setup.exe`
([Building the Windows installer locally](../engineering/releases/local-builds.md#building-the-windows-installer-locally)).
For the upgrade step, build a second installer with a higher version into
another folder. AppX refuses a second package with the same identity and
different content, so the candidate must carry a higher version:

```powershell
powershell -NoProfile -File scripts\windows\build-and-package.ps1 -Installer -Version 0.1.1 -ReleaseDir dist\upgrade
powershell -NoProfile -File scripts\windows\build-and-package.ps1 -Installer
```

Build the higher version first and the workspace version last, so
`target\release` and `dist\release` hold the workspace version afterward.
`-Version` changes the installer's and the sparse package's version only; the
app inside still reports the workspace version.

## Running the check

```powershell
powershell -NoProfile -File scripts\windows\installer-lifecycle.ps1 -Installer dist\release\Iqleb_0.1.0_x64-setup.exe -Upgrade dist\upgrade\Iqleb_0.1.1_x64-setup.exe
```

| Option | Meaning |
|---|---|
| `-Installer <setup.exe>` | The installer to check. Required. Its version is read from the file name. |
| `-Upgrade <setup.exe>` | A higher-version installer for step 6. Without it, step 6 prints `SKIP`. |
| `-InstallDir <dir>` | Where to install. Default: `%TEMP%\iqleb-lifecycle\Iqleb`. It must not exist yet. |
| `-Force` | Run even though an `AhedJneed.Iqleb` package is registered. The run removes that registration at the end. It passes this one check only, never the [other traces](#a-profile-that-already-holds-iqleb). |
| `-FailHarness` | Makes step 4 fail on purpose, to check that the cleanup still uninstalls. |

The script changes this user's machine: it registers and removes the real "Convert with Iqleb" menu and the `AhedJneed.Iqleb` package.

- Every step prints `PASS`, `FAIL` or `SKIP` with the exit code it read through `Start-Process -Wait -PassThru`.
- The script exits 1 when a step failed or the machine is left with the package or the directory.
- Once the pre-check has passed, its `finally` block always uninstalls, removes any package left registered, and deletes the install directory, the work directory `%TEMP%\iqleb-lifecycle-work` and the settings folder it made.

### Steps

1. Pre-check: there is no `AhedJneed.Iqleb` package, no install directory and no [trace of Iqleb](#a-profile-that-already-holds-iqleb). The script then writes `{}` to `%APPDATA%\com.iqleb.desktop\settings.json`.
2. Install: `setup.exe /S /D=<dir>` exits 0, and the [installed copy](#what-an-install-must-leave) is complete.
3. Convert: `iqleb-app.exe convert-silent <csv> --to json` exits 0 and the JSON file exists.
4. Real app: `node scripts/e2e/run.mjs --exe <dir>\iqleb-app.exe --install-kind windows-installer` exits 0, so `app_info` reports `windows-installer` and `cliInstalled` true ([Real-app tests](../engineering/real-app-tests.md)).
5. Settings: the SHA-256 of `%APPDATA%\com.iqleb.desktop\settings.json` is noted. The harness writes its own settings to temporary folders, so this is still the file the script wrote in step 1.
6. Upgrade (with `-Upgrade`): the higher version installs over the first one and passes the checks of step 2 at the new version. The settings file is unchanged, and the harness passes again.
7. Uninstall: `uninstall.exe /S` exits 0, and [nothing but user files](#what-an-uninstall-must-leave) stays.
8. Second cycle: the script installs once more, checks a [stopped uninstall](#the-stopped-uninstall), and uninstalls with the same checks as in step 7.

### What an install must leave

- `cargo xtask check-release-layout --layout windows-installer --dir <dir>` passes.
- `Get-AppxPackage AhedJneed.Iqleb` shows exactly one package, at the installer's version. Its external location (the folder a sparse package points to) is `<dir>`, and there is no HKCU verb.
- When the installed `iqleb-sparse.msix` has no valid signature, the script checks the fallback instead: there is no package, and the `.csv` verb starts `<dir>\iqleb-app.exe`.
- The [Open with](windows-context-menu.md#open-with) key and the Start-menu shortcut `Iqleb.lnk` exist, and no desktop shortcut was made.
- The user `PATH` holds `<dir>` once. A process with the machine and user `PATH` read back from the registry, as a new terminal gets them, runs `iqleb --version` from `<dir>`.

### What an uninstall must leave

- The package, the HKCU verb, the Open with key, the file type keys and the Start-menu shortcut are gone.
- The install directory is gone or holds only files scheduled for deletion at the next restart, which the script lists.
- The user `PATH` is the same text and registry type as before step 2.
- The settings file and the converted JSON are still there.

### The stopped uninstall

After the second install, the script takes away the right to delete the `.csv` verb and runs `uninstall.exe /S _?=<dir>`. The uninstaller must exit 2, with the `.json` verb gone and every installed file and the `PATH` entry still there. The script then gives the right back.

A signed package has no such verb, so this part prints `SKIP`.

### A profile that already holds Iqleb

An unsigned installation registers no package, and `/D=` moves the files only:
the registry entries, shortcuts and uninstall cleanup stay those of the
profile. Before it changes a file or a registry value, the script refuses
with a `FAIL` line naming each of these that it finds:

- the Installed Apps entry `...\CurrentVersion\Uninstall\Iqleb`;
- the Open with key, a `ConvertWithIqleb` verb or a file type key marked
  `IqlebMenu`;
- a user `PATH` entry whose folder is named `Iqleb` or holds `iqleb.exe` or
  `iqleb-app.exe`;
- the Start-menu shortcut or folder `Iqleb`, or the desktop shortcut;
- `%APPDATA%\com.iqleb.desktop`, `%LOCALAPPDATA%\com.iqleb.desktop` or
  `%LOCALAPPDATA%\Iqleb`;
- the work directory `%TEMP%\iqleb-lifecycle-work`.

Use a profile that never had Iqleb. A run that was killed, or an app that left data behind, also makes the next run refuse. Check that the named items hold nothing of yours before you remove them.

The key `HKCU\Software\Iqleb`, where the installer remembers its folder, is not a trace, since an uninstall leaves it.

### Recorded runs

These runs were on Windows 11:

| Date | Build | Result |
|---|---|---|
| 2026-12-06 | Signed with the development certificate | Every step passed |
| 2026-12-24 | Unsigned | The second uninstall of step 8 left files in the install directory with the first installer. With a corrected installer, every step passed |
| 2026-12-26 | Unsigned | These manual checks passed: Explorer menu under "Show more options", toast, SmartScreen and Smart App Control, language selector, removal at a restart |

## Manual checks

The script cannot decide these. A record lists each one as done or not done;
none follows from the script's output.

| Check | How |
|---|---|
| The compact Explorer menu and its flyout | With an installed copy, right-click a `.csv` in Explorer: "Convert with Iqleb" is in the Windows 11 menu, its flyout lists the targets, and a click converts. See Part 6 of [`win11-testing-guide.md`](win11-testing-guide.md). |
| Toast branding | The toast after a menu conversion shows the Iqleb name and icon. |
| SmartScreen and Smart App Control on an unsigned build | Run the unsigned installer from a downloaded location; note the prompts ([windows-smart-app-control.md](windows-smart-app-control.md)). |
| The installer's language selector | Run the installer without `/S`: the selector lists English, Arabic, Spanish and French, and the Arabic pages are right to left. |
| WebView2 present | Install offline and confirm the app opens its window. |
| WebView2 missing | Install offline. Launch `iqleb-app.exe` with `Start-Process -Wait -PassThru`. The native message names the Microsoft Edge WebView2 Runtime and has no link. Dismiss it and check that `ExitCode` is 1. No browser opens. |

### The two WebView2 checks

Do both checks once per release, with the same NSIS installer:

1. Confirm that the package omits the runtime and its bootstrapper.
2. Disconnect the network before the installation and keep it disconnected through launch.
3. Monitor the installer and the app separately for network activity, including child processes. An unplugged cable alone cannot show whether either tried to connect.
4. Fail the check if the installation or the launch attempts a connection, even if it sends no traffic.

The record includes:

- the source commit, the installer SHA-256, the Windows build, the account type and the [manual test details](../../src-tauri/AGENTS.md)
- for each row, the runtime version or its absence, the install outcome, the launch behavior, the network observations for each step and how they were made, and PASS, FAIL or NOT RUN

Add the result to the [release guide](../engineering/releases.md#webview2-on-windows).

### Which machine to use

The two WebView2 checks need a clean machine. A development machine is not clean: it has the WebView2 runtime and trusts the dev certificate. Another local user profile on it is not clean either, because the WebView2 runtime is installed for the whole machine, and so is the certificate trust when `new-dev-certificate.ps1` ran elevated.

| Host | Use |
|---|---|
| A second Windows computer without WebView2 | The missing-runtime check |
| Windows Sandbox (optional feature `Containers-DisposableClientVM`) on Windows 11 Pro, Enterprise or Education | The network check only, because a Sandbox copies the host's Windows and so has the runtime too |
| Windows 11 Home | Neither Windows Sandbox nor Hyper-V can be enabled; both need Pro, Enterprise or Education |

The packaging smoke test of a pull request runs `installer-lifecycle.ps1` on the development machine instead, from a profile [without Iqleb](#a-profile-that-already-holds-iqleb).

## Unsigned-package refusal

On a machine with Developer Mode on, an unsigned msix must still be refused (`0x800B0100`), because `register-context-menu` never passes `AllowUnsigned`. To check it:

1. Build with `-Installer` and no certificate. If `dev-cert\iqleb-dev.pfx` exists, the build signs with it, so pass a `-PfxPath` at which no file exists. The msix and the installer stay unsigned, and the build prints `UNSIGNED` for them.
2. Run the script above. It installs, finds no package and the registry verbs in its place, and requires both to be gone after the uninstall.

## Findings

A non-elevated run from a staged folder gave this result:

| Date | Result | Windows build |
|---|---|---|
| 2026-07-19 | Passed: install → convert → upgrade 0.1.0.0→0.1.1.0 → uninstall from a staged folder; both menu mechanisms clear after uninstall; unsigned msix refused | ≥ 22000 |

The package lookup for unregistering and for the menu repair at startup uses `FindPackagesByUserSecurityId("")`, which works per user. Two other lookups do not work from a standard account:

- `FindPackagesByNamePublisher` never matches an empty publisher string, so unregistering would silently remove nothing.
- The all-users `FindPackages()` fails with access denied (`0x80070005`) when not elevated.

## Implementation and tests

- `scripts/windows/installer-lifecycle.ps1` runs the steps, and `scripts/windows/installer-precheck.ps1` finds the traces of Iqleb.
- `cargo test -p xtask windows_lifecycle_precheck` checks the refusal against a redirected profile, with an injected registry and recorders in place of every command that changes something.
- `unregister_packaged` and `is_package_registered` in `src-tauri/src/packaged_menu.rs` use the per-user package lookup.
