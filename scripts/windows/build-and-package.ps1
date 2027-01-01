<#
.SYNOPSIS
  Builds Iqleb, generates and signs the Windows 11 sparse MSIX package, and
  stages everything needed for registration into one folder. With -Installer
  it also builds the per-user NSIS installer and writes the release files.

.DESCRIPTION
  Run .\scripts\windows\new-dev-certificate.ps1 once before this.

  Requires (see docs/platform/win11-testing-guide.md, "Part 1: Prerequisites"):
    - Rust (rustup, MSVC toolchain)
    - Node.js + pnpm
    - Windows SDK — makeappx.exe and signtool.exe, installed together with
      Visual Studio Build Tools' "Desktop development with C++" workload.

  Produces .\dist\iqleb-win11-dev\ containing:
    iqleb-app.exe, iqleb_shell_ext.dll, iqleb-sparse.msix (signed)
  — the exe, DLL, and msix all have to sit together, because the sparse
  package's external-location and the DLL path inside the manifest are both
  relative to that one folder.

  With -Installer it also writes .\dist\release\:
    Iqleb_<version>_x64-setup.exe, iqleb-windows-x64.zip,
    iqleb-cli-x64.exe, SHA256SUMS
  and prints SIGNED or UNSIGNED for every shipped file. Without a
  certificate it packs an unsigned msix and still succeeds.
  See docs/engineering/releases.md.

.EXAMPLE
  .\scripts\windows\build-and-package.ps1

.EXAMPLE
  .\scripts\windows\build-and-package.ps1 -Installer
#>

[CmdletBinding()]
param(
    [string]$Publisher = "CN=Iqleb Dev, O=Iqleb Local Testing",
    [string]$PfxPath,
    [string]$PfxPassword = "iqleb-dev",
    [string]$StageDir,
    [switch]$Installer,
    [string]$Version,
    [string]$ReleaseDir
)

if (-not $PfxPath) { $PfxPath = Join-Path $PSScriptRoot "..\..\dev-cert\iqleb-dev.pfx" }
if (-not $StageDir) { $StageDir = Join-Path $PSScriptRoot "..\..\dist\iqleb-win11-dev" }
if (-not $ReleaseDir) { $ReleaseDir = Join-Path $PSScriptRoot "..\..\dist\release" }
$ErrorActionPreference = "Stop"
$RepoRoot = Resolve-Path -LiteralPath "$PSScriptRoot\..\.."
Set-Location -LiteralPath $RepoRoot

$Signed = Test-Path -LiteralPath $PfxPath
if (-not $Signed -and -not $Installer) {
    throw "Certificate not found at '$PfxPath'. Run .\scripts\windows\new-dev-certificate.ps1 first."
}
$Steps = if ($Installer) { 8 } else { 5 }

function Find-SdkTool {
    param([string]$Name)
    $bin = "${env:ProgramFiles(x86)}\Windows Kits\10\bin"
    $found = Get-ChildItem "$bin\*\x64\$Name" -ErrorAction SilentlyContinue |
        Sort-Object FullName -Descending | Select-Object -First 1
    if (-not $found) {
        throw "Could not find $Name under '$bin'. Install the Windows SDK (Visual Studio Build Tools > Desktop development with C++)."
    }
    return $found.FullName
}

function Invoke-Sign([string]$File) {
    if (-not $Signed) { return }
    & $signtool sign /fd SHA256 /f $PfxPath /p $PfxPassword $File
    if ($LASTEXITCODE -ne 0) { throw "signtool sign $File failed (exit $LASTEXITCODE) -- check that -Publisher above byte-matches the certificate subject" }
}

Write-Host "== 1/${Steps}: Building the frontend ==" -ForegroundColor Cyan
pnpm install --frozen-lockfile
if ($LASTEXITCODE -ne 0) { throw "pnpm install failed" }
pnpm build
if ($LASTEXITCODE -ne 0) { throw "pnpm build failed" }

Write-Host "== 2/${Steps}: Building iqleb-app.exe and iqleb_shell_ext.dll (release) ==" -ForegroundColor Cyan
$env:CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_LINKER = "link.exe"
cargo build --release -p iqleb -p iqleb-shell-ext --features iqleb/custom-protocol
if ($LASTEXITCODE -ne 0) { throw "cargo build failed" }

Write-Host "== 3/${Steps}: Generating the sparse-package manifest ==" -ForegroundColor Cyan
$versionArgs = if ($Version) { @("--version", $Version) } else { @() }
cargo xtask gen-sparse-package --publisher $Publisher --out-dir target\sparse-package @versionArgs
if ($LASTEXITCODE -ne 0) { throw "cargo xtask gen-sparse-package failed" }

Write-Host "== 4/${Steps}: Packing and signing the .msix ==" -ForegroundColor Cyan
$makeappx = Find-SdkTool "makeappx.exe"
$signtool = Find-SdkTool "signtool.exe"

$msixPath = "target\iqleb-sparse.msix"
if (Test-Path -LiteralPath $msixPath) { Remove-Item -LiteralPath $msixPath }

& $makeappx pack /d target\sparse-package /p $msixPath /nv
if ($LASTEXITCODE -ne 0) { throw "makeappx pack failed (exit $LASTEXITCODE) -- the manifest likely failed schema validation" }

if (-not $Signed) { Write-Host "No certificate at '$PfxPath': the msix and the installer stay unsigned." -ForegroundColor Yellow }
Invoke-Sign $msixPath

if ($Installer) {
    Write-Host "== 5/${Steps}: Building iqleb.exe (the CLI) ==" -ForegroundColor Cyan
    cargo build --release --locked -p iqleb-cli
    if ($LASTEXITCODE -ne 0) { throw "cargo build -p iqleb-cli failed" }

    Write-Host "== 6/${Steps}: Building the NSIS installer ==" -ForegroundColor Cyan
    $installerFiles = "target\installer-files"
    if (Test-Path -LiteralPath $installerFiles) { Remove-Item -LiteralPath $installerFiles -Recurse -Force }
    cargo xtask stage-install-dir --msix $msixPath --out-dir $installerFiles
    if ($LASTEXITCODE -ne 0) { throw "cargo xtask stage-install-dir failed" }
    Copy-Item -LiteralPath "target\release\iqleb.exe" -Destination $installerFiles
    $configs = @("--config", "src-tauri\windows\installer.conf.json")
    if ($Version) {
        $versionConfig = "target\installer-version.conf.json"
        Set-Content -LiteralPath $versionConfig -Value (@{ version = $Version } | ConvertTo-Json) -Encoding ascii
        $configs += @("--config", $versionConfig)
    }
    pnpm tauri build --bundles nsis @configs
    if ($LASTEXITCODE -ne 0) { throw "pnpm tauri build --bundles nsis failed" }
    cargo xtask check-pe-imports target\release\iqleb.exe target\release\iqleb_shell_ext.dll target\release\iqleb-app.exe
    if ($LASTEXITCODE -ne 0) { throw "cargo xtask check-pe-imports failed" }
    $setup = Get-ChildItem "target\release\bundle\nsis\*-setup.exe" | Sort-Object LastWriteTime -Descending | Select-Object -First 1
    if (-not $setup) { throw "pnpm tauri build wrote no installer under target\release\bundle\nsis" }
    Invoke-Sign $setup.FullName
}

Write-Host "== $(if ($Installer) { 7 } else { 5 })/${Steps}: Staging the install directory ==" -ForegroundColor Cyan
cargo xtask stage-install-dir --msix $msixPath --out-dir $StageDir
if ($LASTEXITCODE -ne 0) { throw "cargo xtask stage-install-dir failed" }

if ($Installer) {
    Write-Host "== 8/${Steps}: Writing the release files ==" -ForegroundColor Cyan
    if (Test-Path -LiteralPath $ReleaseDir) { Remove-Item -LiteralPath $ReleaseDir -Recurse -Force }
    New-Item -ItemType Directory -Force -Path $ReleaseDir | Out-Null
    Copy-Item -LiteralPath $setup.FullName -Destination $ReleaseDir
    Compress-Archive -Path "$StageDir\*" -DestinationPath (Join-Path $ReleaseDir "iqleb-windows-x64.zip") -Force
    Copy-Item -LiteralPath "target\release\iqleb.exe" -Destination (Join-Path $ReleaseDir "iqleb-cli-x64.exe")
    cargo xtask sha256sums --dir $ReleaseDir --out (Join-Path $ReleaseDir "SHA256SUMS")
    if ($LASTEXITCODE -ne 0) { throw "cargo xtask sha256sums failed" }
    cargo xtask verify-checksums --dir $ReleaseDir --expect $setup.Name --expect iqleb-windows-x64.zip --expect iqleb-cli-x64.exe
    if ($LASTEXITCODE -ne 0) { throw "cargo xtask verify-checksums failed" }
    $shipped = @((Join-Path $ReleaseDir $setup.Name), (Join-Path $ReleaseDir "iqleb-cli-x64.exe")) +
        @("iqleb-app.exe", "iqleb_shell_ext.dll", "iqleb-sparse.msix" | ForEach-Object { Join-Path $StageDir $_ })
    & (Join-Path $PSScriptRoot "verify-signatures.ps1") -Report -Path $shipped
    Write-Host ""
    Write-Host "Done. Release files:" -ForegroundColor Green
    Get-ChildItem -LiteralPath $ReleaseDir | Format-Table Name, Length -AutoSize
    exit 0
}

Write-Host ""
Write-Host "Done. Staged install directory:" -ForegroundColor Green
Write-Host "  $StageDir"
Get-ChildItem -LiteralPath $StageDir | Format-Table Name, Length -AutoSize
Write-Host ""
Write-Host "Next: .\scripts\windows\register.ps1 -RestartExplorer"
