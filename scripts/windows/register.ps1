<#
.SYNOPSIS
  Registers the Iqleb context menu from the staged install directory.

.DESCRIPTION
  Thin wrapper around `iqleb-app.exe register-context-menu` — all the
  actual registration logic (Windows 11 sparse-package registration vs.
  Windows 10 registry verbs) lives in the app itself, so this script does
  no Windows API work of its own.

  Explorer caches shell-extension metadata aggressively, so a fresh
  registration often doesn't show up until Explorer restarts. Pass
  -RestartExplorer to do that automatically (it ends explorer.exe and
  Windows restarts the shell by itself; every open File Explorer window is
  closed and not restored, and no other apps or unsaved work are affected).

.EXAMPLE
  .\scripts\windows\register.ps1 -RestartExplorer
#>

[CmdletBinding()]
param(
    [string]$StageDir,
    [switch]$RestartExplorer
)

if (-not $StageDir) { $StageDir = Join-Path $PSScriptRoot "..\..\dist\iqleb-win11-dev" }
$ErrorActionPreference = "Stop"
$exe = Join-Path $StageDir "iqleb-app.exe"
if (-not (Test-Path -LiteralPath $exe)) {
    throw "Not found: $exe -- run .\scripts\windows\build-and-package.ps1 first."
}

$proc = Start-Process -FilePath $exe -ArgumentList "register-context-menu" -Wait -PassThru -NoNewWindow
if ($proc.ExitCode -ne 0) {
    throw "register-context-menu exited with code $($proc.ExitCode) (see the output above for details). " +
          "A package with other content under the same identity (0x80073CFB) is replaced automatically, " +
          "so this is another failure or the replacement failed."
}

if ($RestartExplorer) {
    Write-Host "Restarting Explorer so it picks up the new registration..."
    Stop-Process -Name explorer -Force
} else {
    Write-Host "If 'Convert with Iqleb' doesn't show up yet, restart Explorer:" -ForegroundColor Yellow
    Write-Host "  .\scripts\windows\register.ps1 -RestartExplorer"
}
