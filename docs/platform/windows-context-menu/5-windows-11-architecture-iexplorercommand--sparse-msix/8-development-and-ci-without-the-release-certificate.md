# Development and CI without the release certificate

This page describes how to build, sign and register the sparse package without the release certificate, and what the release and CI workflows do.

## Build the package

`cargo xtask gen-sparse-package` writes the staging directory. `makeappx` packs it and `signtool` signs the result:

```powershell
cargo xtask gen-sparse-package --publisher "CN=<your dev cert subject>"
# → target/sparse-package/{AppxManifest.xml, Assets/*.png}
$sdkBin = Get-ChildItem "${env:ProgramFiles(x86)}\Windows Kits\10\bin\*\x64" | Sort-Object FullName -Descending | Select-Object -First 1 -ExpandProperty FullName
if (Test-Path target/iqleb-sparse.msix) { Remove-Item target/iqleb-sparse.msix }
& "$sdkBin\makeappx.exe" pack /d target/sparse-package /p target/iqleb-sparse.msix /nv
& "$sdkBin\signtool.exe" sign /fd SHA256 /f dev.pfx /p <pw> target/iqleb-sparse.msix
```

`cargo xtask stage-install-dir` writes the final layout of the install directory: the executable, the DLL and the msix side by side, under the exact names that the manifest declares, and an `Assets\` folder with the logos:

```powershell
cargo xtask stage-install-dir --msix target/iqleb-sparse.msix --out-dir <dir>
```

It is the one implementation of that layout. `scripts/windows/build-and-package.ps1` and the release workflow both use it.

## Register an unsigned or self-signed package

`Add-AppxPackage` refuses an unsigned sparse package under normal policy, so local work needs one of these:

- A self-signed development certificate, imported into the *Trusted People* store of the development machine. The [testing guide](../../win11-testing-guide.md) has the full loop of build, sign and register.
- Developer Mode and `-AllowUnsigned`, for quick local iteration. Windows 11 22H2 and later can register unsigned external-location packages with Developer Mode on. Windows refuses such a package with `0x80073D2C` when its publisher is not in the unsigned namespace, as [measured for the Store package](../../microsoft-store.md#checks-that-need-elevation). `register-context-menu` never passes `-AllowUnsigned`, so for it an unsigned package is always refused.

Explorer caches handler metadata aggressively, so restart it after a registration. Run `scripts\windows\register.ps1 -RestartExplorer`, or `Stop-Process -Name explorer -Force`, after which Windows starts the shell again by itself. Do this only on a development machine, never in the installer.

## Release workflow

`.github/workflows/release.yml` runs on a manual start (`workflow_dispatch`, a dry run) or on a push of a `v*` tag, which also publishes the GitHub Release. An ordinary branch push never starts it, so it cannot break CI. For Windows it runs these steps in order:

1. Build.
2. `gen-sparse-package`.
3. `makeappx`.
4. Sign. This step is skipped until signing is set up.
5. `stage-install-dir`.
6. Upload the artifacts.

Turning signing on takes every step in [How signing is wired](../../../engineering/releases.md#how-signing-is-wired). After the setup in Azure, the seven secrets go on a `release` environment, and `environment: release` on the `windows` job must be uncommented, or the job never reads them.

## CI job

The `sparse-package` job in `.github/workflows/ci.yml` generates, packs and signs the package on `windows-latest` with an ephemeral self-signed certificate. A manifest that fails `makeappx`, or a publisher mismatch (`signtool`, `0x8007000B`), fails that job. [The current Actions status](../../../ci.md#current-actions-status) says whether it runs.
