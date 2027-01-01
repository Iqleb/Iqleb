# Register the menu from a checkout

This page describes how to build, register and remove the Explorer menu on a development machine. Each release has an installer, `Iqleb_<version>_x64-setup.exe`.

## With the installer

`scripts\windows\build-and-package.ps1 -Installer` builds `dist\release\Iqleb_<version>_x64-setup.exe`, a per-user installer. Its post-install step runs `register-context-menu`, and its uninstaller runs `unregister-context-menu` first. See [Building the Windows installer locally](../../engineering/releases/local-builds.md#building-the-windows-installer-locally).

## On Windows 11

The sparse package must be built, signed and staged next to the executable, so use the packaging scripts. The [Windows 11 testing guide](../win11-testing-guide.md) is the full walkthrough.

```powershell
.\scripts\windows\new-dev-certificate.ps1   # once; run elevated so register.ps1 can trust the package
.\scripts\windows\build-and-package.ps1
.\scripts\windows\register.ps1 -RestartExplorer
```

A bare `cargo build` followed by `register-context-menu` registers only the registry verbs on Windows 11, because there is no `iqleb-sparse.msix` next to a freshly built executable. An unsigned package ends the same way.

## On Windows 10

The registry menu needs no packaging:

```powershell
pnpm build
cargo build --release -p iqleb --features iqleb/custom-protocol
Start-Process .\target\release\iqleb-app.exe -ArgumentList 'register-context-menu' -Wait -NoNewWindow
```

Without `--features iqleb/custom-protocol` the executable is a development build, whose window loads `http://localhost:1420` instead of its embedded frontend.

## Remove the menu

On either version of Windows, this command removes both mechanisms:

```powershell
Start-Process .\target\release\iqleb-app.exe -ArgumentList 'unregister-context-menu' -Wait -NoNewWindow   # or scripts\windows\unregister.ps1 -StageDir target\release
```
