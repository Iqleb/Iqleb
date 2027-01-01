[CmdletBinding()]
param(
    [ValidateSet("Register", "Sideload", "Wack", "Cleanup")]
    [Parameter(Mandatory)]
    [string]$Mode,
    [string]$PackageName = "AhedJneed.Iqleb",
    [string]$StageDir,
    [string]$MsixPath,
    [switch]$AllowUnsigned,
    [string]$ReportPath,
    [string]$MenuProbePath
)

$ErrorActionPreference = "Stop"

if (-not $StageDir) { $StageDir = Join-Path $PSScriptRoot "..\..\target\store-package" }
if (-not $ReportPath) { $ReportPath = Join-Path $PSScriptRoot "..\..\dist\store-submission\wack-report.xml" }
if (-not $MenuProbePath) { $MenuProbePath = Join-Path $PSScriptRoot "..\..\target\release\iqleb-menu-probe.exe" }

function Remove-MatchingPackages {
    param([Parameter(Mandatory)][string]$Name)
    $existing = @(Get-AppxPackage -Name $Name)
    foreach ($pkg in $existing) {
        Remove-AppxPackage -Package $pkg.PackageFullName
    }
}

function Assert-ExitCode {
    param([Parameter(Mandatory)][string]$Step)
    if ($LASTEXITCODE -ne 0) {
        throw "$Step failed with exit code $LASTEXITCODE"
    }
}

$aliasPath = Join-Path $env:LOCALAPPDATA "Microsoft\WindowsApps\iqleb.exe"

switch ($Mode) {
    "Register" {
        $manifestPath = Join-Path $StageDir "AppxManifest.xml"
        if (-not (Test-Path -LiteralPath $manifestPath)) {
            throw "Manifest not found: $manifestPath"
        }
        Remove-MatchingPackages -Name $PackageName
        Add-AppxPackage -Register $manifestPath -ForceApplicationShutdown
        $installed = Get-AppxPackage -Name $PackageName
        if (-not $installed) {
            throw "Package '$PackageName' was not registered."
        }
        if (-not (Test-Path -LiteralPath $aliasPath)) {
            throw "Execution alias not found: $aliasPath"
        }
        $versionOut = $null | & $aliasPath --version
        Assert-ExitCode "iqleb.exe --version"
        Write-Host "Alias version: $versionOut"

        $tmpDir = Join-Path ([System.IO.Path]::GetTempPath()) ("iqleb-store-test-" + [guid]::NewGuid().ToString("N"))
        New-Item -ItemType Directory -Force -Path $tmpDir | Out-Null
        try {
            $csvPath = Join-Path $tmpDir "sample.csv"
            $parquetPath = Join-Path $tmpDir "sample.parquet"
            $cliJsonPath = Join-Path $tmpDir "sample-cli.json"
            $probeJsonPath = Join-Path $tmpDir "sample.json"
            $csvText = "id,name`n1,alpha`n2,beta`n"
            [System.IO.File]::WriteAllText($csvPath, $csvText, (New-Object System.Text.UTF8Encoding($false)))

            $null | & $aliasPath convert $csvPath --to parquet -o $parquetPath
            Assert-ExitCode "iqleb.exe convert to parquet"
            if (-not (Test-Path -LiteralPath $parquetPath)) {
                throw "Expected parquet output not created: $parquetPath"
            }

            $piped = $csvText | & $aliasPath convert - --from csv --to json
            Assert-ExitCode "iqleb.exe stdin convert to json"
            if ([string]::IsNullOrWhiteSpace(($piped -join ""))) {
                throw "Stdin conversion returned empty output."
            }

            $null | & $aliasPath convert $csvPath --to json -o $cliJsonPath
            Assert-ExitCode "iqleb.exe convert to json"

            if (Test-Path -LiteralPath $MenuProbePath) {
                $null | & $MenuProbePath $csvPath
                Assert-ExitCode "iqleb-menu-probe query"
                $null | & $MenuProbePath --invoke json $csvPath
                Assert-ExitCode "iqleb-menu-probe invoke"

                $deadline = (Get-Date).AddSeconds(20)
                while ((Get-Date) -lt $deadline) {
                    if ((Test-Path -LiteralPath $probeJsonPath) -and ((Get-Item -LiteralPath $probeJsonPath).Length -gt 0)) {
                        break
                    }
                    Start-Sleep -Milliseconds 250
                }
                if (-not (Test-Path -LiteralPath $probeJsonPath)) {
                    throw "Menu invoke did not produce: $probeJsonPath"
                }
                $cliBytes = [System.IO.File]::ReadAllBytes($cliJsonPath)
                $probeBytes = [System.IO.File]::ReadAllBytes($probeJsonPath)
                if ([System.Convert]::ToBase64String($cliBytes) -ne [System.Convert]::ToBase64String($probeBytes)) {
                    throw "Menu invoke JSON output differs byte-for-byte from CLI output."
                }
                Write-Host "Menu probe invoke verified byte-identical to CLI."
            } else {
                Write-Host "SKIP menu probe: not found at $MenuProbePath"
            }

            $win10Key = "Registry::HKEY_CURRENT_USER\Software\Classes\SystemFileAssociations\.csv\shell\ConvertWithIqleb"
            if (Test-Path -LiteralPath $win10Key) {
                $cmdKey = "$win10Key\shell\01ToParquet\command"
                $cmdVal = if (Test-Path -LiteralPath $cmdKey) { (Get-ItemProperty -LiteralPath $cmdKey)."(default)" } else { "" }
                $stageNorm = (Resolve-Path -LiteralPath $StageDir).Path
                if ($cmdVal.IndexOf($stageNorm, [StringComparison]::OrdinalIgnoreCase) -ge 0) {
                    throw "Unexpected Win10 registry verb pointing at staged Store package: $cmdVal"
                }
                Write-Host "Pre-existing unrelated Win10 .csv verb untouched: $cmdVal"
            } else {
                Write-Host "Verified no HKCU Win10 .csv verb exists."
            }
        } finally {
            if (Test-Path -LiteralPath $tmpDir) {
                Remove-Item -LiteralPath $tmpDir -Recurse -Force -ErrorAction SilentlyContinue
            }
        }
    }

    "Sideload" {
        if (-not $MsixPath -or -not (Test-Path -LiteralPath $MsixPath)) {
            throw "MsixPath is required and must exist."
        }
        $addArgs = @{ Path = $MsixPath }
        if ($AllowUnsigned) {
            $addArgs["AllowUnsigned"] = $true
        }
        Add-AppxPackage @addArgs
        Write-Host "Sideloaded: $MsixPath"
    }

    "Wack" {
        if (-not $MsixPath -or -not (Test-Path -LiteralPath $MsixPath)) {
            throw "MsixPath is required and must exist."
        }
        $principal = [Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()
        if (-not $principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) {
            Write-Host "WACK requires Administrator privileges. Run in an elevated PowerShell:"
            Write-Host "  powershell -NoProfile -ExecutionPolicy Bypass -File `"$PSCommandPath`" -Mode Wack -MsixPath `"$MsixPath`" -ReportPath `"$ReportPath`""
            exit 2
        }
        $appcert = "${env:ProgramFiles(x86)}\Windows Kits\10\App Certification Kit\appcert.exe"
        if (-not (Test-Path -LiteralPath $appcert)) {
            throw "appcert.exe not found at '$appcert'. Install the Windows App Certification Kit."
        }
        $reportDir = Split-Path -Parent $ReportPath
        if ($reportDir) {
            New-Item -ItemType Directory -Force -Path $reportDir | Out-Null
        }
        if (Test-Path -LiteralPath $ReportPath) {
            Remove-Item -LiteralPath $ReportPath -Force
        }
        $null | & $appcert reset
        Assert-ExitCode "appcert reset"
        $null | & $appcert test -appxpackagepath $MsixPath -reportoutputpath $ReportPath
        $wackExit = $LASTEXITCODE
        if (-not (Test-Path -LiteralPath $ReportPath)) {
            throw "appcert did not write report at '$ReportPath' (exit $wackExit)."
        }
        [xml]$xml = Get-Content -LiteralPath $ReportPath -Raw
        $overallNode = $xml.SelectSingleNode("//REPORT[@OVERALL_RESULT]")
        $overall = $null
        if ($overallNode) {
            $overall = $overallNode.GetAttribute("OVERALL_RESULT")
            Write-Host "WACK OVERALL_RESULT: $overall"
        } else {
            Write-Host "WACK report written: $ReportPath (OVERALL_RESULT attribute not found)"
        }
        if ($wackExit -ne 0) {
            throw "appcert test exited with code $wackExit"
        }
        if ($overall -and $overall -ne "PASS") {
            throw "WACK reported OVERALL_RESULT=$overall"
        }
    }

    "Cleanup" {
        Remove-MatchingPackages -Name $PackageName
        if (Test-Path -LiteralPath $aliasPath) {
            throw "Execution alias still present after removal: $aliasPath"
        }
        Write-Host "Removed '$PackageName' and confirmed alias absent."
    }
}
