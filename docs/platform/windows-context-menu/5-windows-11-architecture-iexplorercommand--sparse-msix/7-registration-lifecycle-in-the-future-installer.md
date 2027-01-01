# Registration lifecycle in the installer

This page describes how the Windows installer registers, repairs and removes the menu. `src-tauri/tauri.windows.conf.json` configures a per-user NSIS installer, and its hooks are `src-tauri/windows/hooks.nsh`. The installer never changes the registry or the package directly. It runs `iqleb-app.exe`, so there is exactly one implementation of the registration logic.

`scripts/windows/installer-lifecycle.ps1` checks this lifecycle against the real installer ([lifecycle testing](../../win11-lifecycle-testing.md)).

## After install

The installer runs `iqleb-app.exe register-context-menu`. On Windows 11 the command does this:

1. It checks that `iqleb_shell_ext.dll` and `iqleb-sparse.msix` are next to the executable. Otherwise it reports, for example, `iqleb_shell_ext.dll is missing next to the executable`, so a bare `iqleb-app.exe` never registers a package menu that cannot load.
2. It registers the package with `PackageManager.AddPackageByUriAsync` and `ExternalLocationUri = <install dir>`, the equivalent of `Add-AppxPackage -Path iqleb-sparse.msix -ExternalLocation <dir>`.
3. It removes the `HKCU` verbs.

When the package is refused for this or any other reason, the command writes the `HKCU` verbs instead ([coexistence](6-coexistence-with-the-hkcu-verbs-win10-vs-win11.md)).

A registered menu of either form also gets the [Open with](../../windows-context-menu.md#open-with) key, and the package gets the keys for [types Windows does not know](../../windows-context-menu.md#file-types-windows-does-not-know). When only these cannot be written, the command warns and still exits 0.

MSIX registration is per user, like the `HKCU` verbs. On a multi-user machine, other users get the package menu the first time they start the desktop app (see [Repair at startup](#repair-at-startup)).

### When registration fails

When neither the package nor the verbs can be registered, the installer shows the exit code in its details and does not stop the install. The next start of Iqleb tries to register the package when none is registered.

Where the package cannot be registered (Windows 10, or an unsigned build) and no verb was written, a start adds nothing. The details say to run the installer again ([installer hooks](../../../engineering/releases/local-builds.md#building-the-windows-installer-locally)).

## Upgrade

`Identity/@Version` comes from the workspace version. Running `AddPackageByUri…` with a higher version updates the registration in place. The CLSID never changes across versions.

## Before uninstall

The uninstaller runs `iqleb-app.exe unregister-context-menu`, which calls `PackageManager.RemovePackageAsync` and removes the `HKCU` entries, both unconditionally.

The command exits with 1 while the package is still registered, or when a verb, the Open with key or a file type key of Iqleb cannot be deleted. Only a key that does not exist counts as nothing to remove. The uninstaller repeats the command. When it keeps failing, the uninstaller stops before it deletes a file, except during an upgrade ([installer hooks](../../../engineering/releases/local-builds.md#building-the-windows-installer-locally)).

Another program that has `iqleb-app.exe` open stops the uninstall only when it forbids deleting the file, or when Iqleb runs at the same time and the user may not close that program ([installer hooks](../../../engineering/releases/local-builds.md#building-the-windows-installer-locally)).

### A DLL that is still loaded

A `dllhost.exe` surrogate keeps `iqleb_shell_ext.dll` loaded after use, so deleting the file can fail until the surrogate exits. The uninstaller tries ten times, half a second apart. What follows depends on how it runs:

| Run | When the retries fail |
|---|---|
| Normal visible uninstall (NSIS copies the uninstaller into a temp folder, so `$EXEDIR != $INSTDIR`) | Schedules the DLL for deletion on reboot with `MoveFileEx(…, MOVEFILE_DELAY_UNTIL_REBOOT)` |
| Silent uninstall (`/S`) | The same |
| Upgrade with `/UPDATE` (`$UpdateMode = 1`) | Schedules nothing |
| Visible upgrade in place (`_?=<install dir>`, where `${Silent}` is false and `$EXEDIR == $INSTDIR`) | Schedules nothing |

- The uninstaller never kills the surrogate.
- The first two kinds of run also remove the install folder with `RMDir /REBOOTOK "$INSTDIR"`. The two kinds of upgrade do not, even as administrator, because the new files take the same names.
- A manual visible `uninstall.exe _?=<install dir>` cannot be told apart from a visible upgrade and behaves the same.
- Scheduling writes `PendingFileRenameOperations` under `HKLM` and needs elevation, which a per-user uninstall has only when it runs elevated. The uninstaller checks the result of the call. When it fails, the details say so and name the file to delete by hand, and the install folder stays.

## Repair at startup

A normal start of the desktop app repairs a menu that is out of date. It runs the same file check as `register-context-menu`.

| State | What a start does |
|---|---|
| Windows 11, package registered, no verbs | Leaves the registration as it is |
| Windows 11, no package registered, as after an OS reset or an upgrade from Windows 10, or verbs beside a registered package | Registers the package and removes any verbs |
| Windows 11, no package registered, and it cannot be registered | Keeps existing verbs and corrects a stale executable path in them |
| Windows 10 | Keeps existing verbs and corrects a stale executable path in them |

A start adds no verbs when there are none, so starting the app from an extracted zip writes no verbs. With a registered menu it also repairs the Open with key and, for the package, the file type keys.

## A second copy of Iqleb

A start changes nothing of the menu (package, verbs, Open with, file type keys) while the menu belongs to another copy whose executable still exists.

- The owner is the executable in the `Icon` value of a verb, or `iqleb-app.exe` in the external location of the registered package. Paths are compared as files, so another letter case is the same copy.
- When that executable is missing, because the copy was moved or deleted, or the value cannot be read as a quoted path, the start repairs the menu as described above.
- Verbs split between two copies, as a registration that stopped partway leaves them, belong to both, so a start of either may repair them.

`register-context-menu`, which the installer also runs, does not check the owner and takes the menu over, with two exceptions:

- The Open with key of another copy stays as it is ([Open with](../../windows-context-menu.md#open-with)).
- When the package of the other copy is registered and complete and Windows refuses this copy's package, the command exits with 1 until `unregister-context-menu` has removed the other package.

A newer portable copy unpacked beside an older one therefore gets the menu only after `register-context-menu`, or after the older folder is gone and verbs exist.
