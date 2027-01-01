# Troubleshooting

This page lists the failures of the build, signing, registration and menu steps
with their usual causes.

## Build and signing

| Symptom | Cause | Fix |
|---|---|---|
| `cargo build` fails and mentions `link.exe` or "linker not found" | Build Tools (Part 1, step 4) are missing, or the PowerShell window is older than their installation | Install them, open a new window and retry |
| "Could not find makeappx.exe" | The Windows SDK component was not installed | Run the Build Tools installer again. "Installation details" must list a Windows 10 or 11 SDK item |
| `signtool sign` fails | Almost always a publisher mismatch | Make the publisher match the certificate, as described below |

The `-Publisher` of `build-and-package.ps1`, forwarded as `--publisher` to
`gen-sparse-package`, must match the certificate's `Subject` byte for byte. The
scripts default both to the same string. If you passed a custom `-Publisher` or
`new-dev-certificate.ps1 -Subject`, check that both got the same value.

## Registration

`register-context-menu` prints a WinRT or HRESULT error when Windows does not
accept the package. The printed text usually names the cause. For the exact
reason, open **Event Viewer** → **Applications and Services Logs** →
**Microsoft** → **Windows** → **AppXDeploymentServer** → **Operational**.

What happens to the menu after the error depends on the package that was
registered before:

| Package registered before | Result |
|---|---|
| None | Registry menu entries are registered instead |
| One whose folder no longer holds its files | It is removed, and registry menu entries are registered instead |
| One whose folder still holds its files | It stays, the menu keeps working and the command exits 1 |

For `0x80073CFB` and `0x80073D0B` the command first unregisters the old package and
tries again. If the retry fails after the old package was removed, the first row
applies.

| Error | Cause | Fix |
|---|---|---|
| Any | Developer Mode is off | Turn it on (Part 1, step 5) |
| Any | The certificate trust is incomplete (Part 3) | Run `new-dev-certificate.ps1` again and click **Yes** in the dialog |
| `0x800B0109` ("root certificate … must be trusted") | The certificate is not in the LocalMachine stores | [Trust the certificate machine-wide](#trust-the-certificate-machine-wide) |
| `0x800B0100` ("package must be digitally signed") | The MSIX package is unsigned because the `signtool` step was skipped. Without `-AllowUnsigned`, signing is mandatory even with Developer Mode on | Build and sign the package again |
| `0x80073CFB` (same identity, different content) or `0x80073D0B` (installed from another folder) | The automatic retry failed too | [Unregister by hand](#unregister-by-hand), then register again |
| `iqleb-sparse.msix is missing next to the executable` or `iqleb_shell_ext.dll is missing next to the executable` | The folder of `iqleb-app.exe` is incomplete | [Stage the missing files](#stage-the-missing-files), then register again |

On Windows 10, or a build below 22000, `register-context-menu` writes registry menu
entries instead of the package, by design.

### Trust the certificate machine-wide

`0x800B0109` can appear although Developer Mode is on and the certificate is in
`Cert:\CurrentUser\Root`. Sparse-package staging runs in the system-wide AppX
service, which checks the LocalMachine stores.

Run `new-dev-certificate.ps1` again from an administrator window. It detects the
elevation and imports the certificate into the LocalMachine stores too. Or import
it by hand:

```powershell
Import-Certificate -FilePath .\dev-cert\iqleb-dev.cer -CertStoreLocation Cert:\LocalMachine\TrustedPeople
Import-Certificate -FilePath .\dev-cert\iqleb-dev.cer -CertStoreLocation Cert:\LocalMachine\Root
```

### Unregister by hand

```powershell
Start-Process .\dist\iqleb-win11-dev\iqleb-app.exe -ArgumentList 'unregister-context-menu' -Wait -NoNewWindow
```

### Stage the missing files

Registration checks for the sparse package and the handler DLL before it asks
Windows. A partial copy of the install folder, or a bare `iqleb-app.exe`, therefore
never registers a package whose menu cannot load.

Put the files beside `iqleb-app.exe` in one of two ways:

- Run `.\scripts\windows\build-and-package.ps1` again. It stages into
  `.\dist\iqleb-win11-dev\`.
- For a missing DLL, run `cargo xtask stage-install-dir --out-dir <dir>` and
  register with `.\scripts\windows\register.ps1 -StageDir <dir>`.

## Menu and Explorer

### The menu does not appear although registration succeeded

Explorer's cache is the cause. Run
`.\scripts\windows\register.ps1 -RestartExplorer`. If that does not help, sign out
and back in.

### Explorer crashes or freezes, or the menu misbehaves

1. Restart Explorer with `.\scripts\windows\register.ps1 -RestartExplorer`, or run
   `Stop-Process -Name explorer -Force` and let Windows start the shell again by
   itself.
2. If it happens again, remove the menu with
   `.\scripts\windows\unregister.ps1 -RestartExplorer`.
3. [Report it](11-reporting-a-failure.md#reporting-a-failure).
