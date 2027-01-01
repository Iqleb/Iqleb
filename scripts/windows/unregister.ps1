<#
.SYNOPSIS
  Removes the Iqleb context menu (both the Windows 11 package and any
  Windows 10 registry verbs — unregister always tries both, unconditionally).

.EXAMPLE
  .\scripts\windows\unregister.ps1 -RestartExplorer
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
    throw "Not found: $exe"
}

$proc = Start-Process -FilePath $exe -ArgumentList "unregister-context-menu" -Wait -PassThru -NoNewWindow
if ($proc.ExitCode -ne 0) {
    throw "unregister-context-menu exited with code $($proc.ExitCode) (see the output above for details)"
}

if ($RestartExplorer) {
    Write-Host "Restarting Explorer..."
    Stop-Process -Name explorer -Force
} else {
    Write-Host "If the menu entry lingers, restart Explorer:" -ForegroundColor Yellow
    Write-Host "  .\scripts\windows\unregister.ps1 -RestartExplorer"
}
