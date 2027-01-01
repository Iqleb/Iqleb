<#
.SYNOPSIS
  Installs, upgrades and uninstalls the real Iqleb NSIS installer as the
  current user and checks each step.

.DESCRIPTION
  Changes this user's machine: it registers and removes the real
  "Convert with Iqleb" menu and the AhedJneed.Iqleb package. It refuses to
  start on a profile that already holds Iqleb, and while an AhedJneed.Iqleb
  package is registered unless -Force is given (-Force passes that check
  only). It always uninstalls in a finally block. Run it as a standard user,
  never elevated. Prints PASS, FAIL or SKIP for each step and exits 1 when a
  step fails. See docs/platform/win11-lifecycle-testing.md.

.EXAMPLE
  .\scripts\windows\installer-lifecycle.ps1 -Installer dist\release\Iqleb_0.1.0_x64-setup.exe -Upgrade dist\upgrade\Iqleb_0.1.1_x64-setup.exe
#>

[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$Installer,
    [string]$Upgrade,
    [string]$InstallDir = (Join-Path $env:TEMP "iqleb-lifecycle\Iqleb"),
    [switch]$Force,
    [switch]$FailHarness
)

$ErrorActionPreference = "Stop"
[Windows.Management.Deployment.PackageManager, Windows.Management.Deployment, ContentType = WindowsRuntime] | Out-Null
$RepoRoot = Resolve-Path -LiteralPath "$PSScriptRoot\..\.."
$PackageName = "AhedJneed.Iqleb"
$Exe = Join-Path $InstallDir "iqleb-app.exe"
$Shortcut = Join-Path ([Environment]::GetFolderPath("Programs")) "Iqleb.lnk"
$DesktopShortcut = Join-Path ([Environment]::GetFolderPath("Desktop")) "Iqleb.lnk"
$Verb = "HKCU:\Software\Classes\SystemFileAssociations\.csv\shell\ConvertWithIqleb"
$OpenWith = "HKCU:\Software\Classes\Applications\iqleb-app.exe"
$Settings = Join-Path $env:APPDATA "com.iqleb.desktop\settings.json"
$Work = Join-Path $env:TEMP "iqleb-lifecycle-work"
$script:Results = @()
. "$PSScriptRoot\installer-precheck.ps1"

function Write-Step([string]$Status, [string]$Step, [string]$Detail) {
    $script:Results += [pscustomobject]@{ Status = $Status; Step = $Step }
    $color = @{ PASS = "Green"; FAIL = "Red"; SKIP = "Yellow" }[$Status]
    Write-Host "$Status $Step`: $Detail" -ForegroundColor $color
}

function Invoke-Exit([string]$File, [string[]]$Arguments) {
    (Start-Process -FilePath $File -ArgumentList $Arguments -Wait -PassThru -NoNewWindow).ExitCode
}

function Get-InstallerVersion([string]$Path) {
    if ((Split-Path -Leaf $Path) -notmatch '_(\d+\.\d+\.\d+)_') { throw "cannot read a version from '$Path'; expected Iqleb_<version>_x64-setup.exe" }
    [version]$Matches[1]
}

function Get-Packages { @(Get-AppxPackage -Name $PackageName) }

function Get-ExternalLocation {
    $manager = New-Object Windows.Management.Deployment.PackageManager
    @($manager.FindPackagesForUser("") | Where-Object { $_.Id.Name -eq $PackageName })[0].EffectiveExternalPath
}

function Test-SameDir([string]$A, [string]$B) {
    [IO.Path]::GetFullPath($A).TrimEnd('\') -ieq [IO.Path]::GetFullPath($B).TrimEnd('\')
}

function Test-PackageSigned {
    $msix = Join-Path $InstallDir "iqleb-sparse.msix"
    (Test-Path -LiteralPath $msix) -and (Get-AuthenticodeSignature -LiteralPath $msix).Status -eq "Valid"
}

function Test-Fallback {
    $problems = @()
    if ((Get-Packages).Count -ne 0) { $problems += "$PackageName is registered beside the HKCU verbs" }
    $key = Get-Item -LiteralPath "$Verb\shell\01ToParquet\command" -ErrorAction SilentlyContinue
    $command = if ($key) { $key.GetValue("") }
    if (-not $command) { $problems += "no HKCU verb $Verb for the unsigned package" }
    elseif (-not $command.StartsWith("`"$Exe`" ")) { $problems += "the HKCU verb runs $command, not $Exe" }
    $problems
}

function Test-Package([version]$Version) {
    $packages = Get-Packages
    $problems = @()
    if (Test-Path -LiteralPath $Verb) { $problems += "the HKCU verb $Verb is registered beside the package" }
    if (-not (Test-Path -LiteralPath "Registry::HKEY_CLASSES_ROOT\.parquet")) { $problems += "no key for .parquet, so Explorer leaves the entry out there" }
    if ($packages.Count -ne 1) { $problems += "$($packages.Count) $PackageName packages" }
    elseif ([version]$packages[0].Version -ne [version]"$Version.0") { $problems += "package version $($packages[0].Version), not $Version.0" }
    elseif (-not (Test-SameDir (Get-ExternalLocation) $InstallDir)) { $problems += "package external location $(Get-ExternalLocation), not $InstallDir" }
    $problems
}

function Get-UserPath {
    $key = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey("Environment")
    try {
        $value = $key.GetValue("Path", $null, [Microsoft.Win32.RegistryValueOptions]::DoNotExpandEnvironmentNames)
        if (-not $value) { return "absent" }
        "$($key.GetValueKind("Path")):$value"
    } finally { $key.Close() }
}

function Test-UserPath {
    $entries = @((Get-UserPath) -replace '^\w+:', '' -split ";" | Where-Object { $_ -ieq $InstallDir })
    if ($entries.Count -ne 1) { return "$($entries.Count) PATH entries for $InstallDir, not 1" }
    $saved = $env:PATH
    $env:PATH = [Environment]::GetEnvironmentVariable("Path", "Machine") + ";" + [Environment]::GetEnvironmentVariable("Path", "User")
    try {
        $found = $null | cmd /d /c "where iqleb & iqleb --version"
        if ($LASTEXITCODE -ne 0) { return "iqleb --version from a new environment exit $LASTEXITCODE" }
        if ($found[0] -ine (Join-Path $InstallDir "iqleb.exe")) { return "a new environment finds $($found[0]) first" }
    } finally { $env:PATH = $saved }
}

function Install-Iqleb([string]$Step, [string]$Setup) {
    $version = Get-InstallerVersion $Setup
    $code = Invoke-Exit $Setup @("/S", "/D=$InstallDir")
    $problems = @()
    if ($code -ne 0) { $problems += "installer exit $code" }
    Push-Location -LiteralPath $RepoRoot
    try { $null | cargo xtask check-release-layout --layout windows-installer --dir $InstallDir | Out-Host } finally { Pop-Location }
    if ($LASTEXITCODE -ne 0) { $problems += "check-release-layout exit $LASTEXITCODE" }
    $signed = Test-PackageSigned
    if ($signed) { $problems += Test-Package $version } else { $problems += Test-Fallback }
    $problems += Test-UserPath
    if (-not (Test-Path -LiteralPath $OpenWith)) { $problems += "no Open with key $OpenWith" }
    if (-not (Test-Path -LiteralPath $Shortcut)) { $problems += "no Start-menu shortcut $Shortcut" }
    if (Test-Path -LiteralPath $DesktopShortcut) { $problems += "a desktop shortcut nobody asked for: $DesktopShortcut" }
    if ($problems) { Write-Step FAIL $Step ($problems -join "; "); return $false }
    $menu = if ($signed) { "one package at $version.0 in $InstallDir" } else { "unsigned package not registered, HKCU verbs run $Exe" }
    Write-Step PASS $Step "installer exit 0, layout complete, $menu, one PATH entry, a new environment runs iqleb --version"
    $true
}

function Get-PendingDeletes {
    $key = "HKLM:\SYSTEM\CurrentControlSet\Control\Session Manager"
    @((Get-ItemProperty -LiteralPath $key -Name PendingFileRenameOperations -ErrorAction SilentlyContinue).PendingFileRenameOperations |
        Where-Object { $_ } | ForEach-Object { $_ -replace '^\\\?\?\\', '' })
}

function Test-StoppedUninstall([string]$Step) {
    if (-not (Test-Path -LiteralPath $Verb)) { Write-Step SKIP $Step "the signed package is the menu; there is no HKCU verb to hold"; return }
    $files = @(Get-ChildItem -LiteralPath $InstallDir -Recurse -File | ForEach-Object { $_.FullName })
    $acl = Get-Acl -Path $Verb
    $deny = New-Object Security.AccessControl.RegistryAccessRule($identity.User, "Delete", "Deny")
    $acl.AddAccessRule($deny)
    Set-Acl -Path $Verb -AclObject $acl
    try { $code = Invoke-Exit (Join-Path $InstallDir "uninstall.exe") @("/S", "_?=$InstallDir") }
    finally {
        $acl.RemoveAccessRule($deny) | Out-Null
        Set-Acl -Path $Verb -AclObject $acl
    }
    $problems = @()
    if ($code -ne 2) { $problems += "uninstaller exit $code, not 2, while the .csv verb could not be deleted" }
    $gone = @($files | Where-Object { -not (Test-Path -LiteralPath $_) })
    if ($gone) { $problems += "deleted: $($gone -join ', ')" }
    if (Test-Path -LiteralPath $Verb.Replace(".csv", ".json")) { $problems += "the .json verb is still there" }
    $problems += Test-UserPath
    if ($problems) { Write-Step FAIL $Step ($problems -join "; "); return }
    Write-Step PASS $Step "uninstaller exit 2 while the .csv verb could not be deleted, the .json verb gone, all $($files.Count) files and the PATH entry kept"
}

function Uninstall-Iqleb([string]$Step, [string[]]$Kept) {
    $uninstaller = Join-Path $InstallDir "uninstall.exe"
    if (-not (Test-Path -LiteralPath $uninstaller)) { Write-Step FAIL $Step "no $uninstaller"; return }
    $code = Invoke-Exit $uninstaller @("/S")
    for ($i = 0; $i -lt 60 -and (Test-Path -LiteralPath $Exe); $i++) { Start-Sleep -Milliseconds 500 }
    $problems = @()
    if ($code -ne 0) { $problems += "uninstaller exit $code" }
    if ((Get-Packages).Count -ne 0) { $problems += "$PackageName is still registered" }
    $left = @()
    if (Test-Path -LiteralPath $InstallDir) {
        $pending = Get-PendingDeletes
        $left = @(Get-ChildItem -LiteralPath $InstallDir -Recurse -File | ForEach-Object { $_.FullName })
        $stuck = @($left | Where-Object { $pending -notcontains $_ })
        if ($stuck) { $problems += "left in the install directory: $($stuck -join ', ')" }
    }
    if (Test-Path -LiteralPath $Verb) { $problems += "the HKCU verb $Verb is still there" }
    if (Test-Path -LiteralPath $OpenWith) { $problems += "the Open with key $OpenWith is still there" }
    $marked = @(Get-Item "HKCU:\Software\Classes\.*" | Where-Object { $_.GetValueNames() -contains "IqlebMenu" } | ForEach-Object { $_.PSChildName })
    if ($marked) { $problems += "file type keys left: $($marked -join ', ')" }
    if ((Get-UserPath) -cne $PathBefore) { $problems += "the user PATH is not what it was before the install" }
    if (Test-Path -LiteralPath $Shortcut) { $problems += "the Start-menu shortcut $Shortcut is still there" }
    foreach ($file in $Kept) { if (-not (Test-Path -LiteralPath $file)) { $problems += "$file is gone" } }
    if ($problems) { Write-Step FAIL $Step ($problems -join "; "); return }
    $detail = if ($left) { "only scheduled for delete on restart: $($left -join ', ')" } else { "install directory removed" }
    Write-Step PASS $Step "uninstaller exit 0, package and verbs gone, PATH as before, $detail; kept: $($Kept -join ', ')"
}

function Invoke-Harness([string]$Step) {
    $harnessArgs = @("scripts/e2e/run.mjs", "--exe", $Exe, "--install-kind", "windows-installer")
    if ($FailHarness) { $harnessArgs += @("--only", "forced-failure") }
    Push-Location -LiteralPath $RepoRoot
    try { $null | node @harnessArgs | Out-Host } finally { Pop-Location }
    $code = $LASTEXITCODE
    if ($code -eq 0) { Write-Step PASS $Step "node scripts/e2e/run.mjs --install-kind windows-installer exit 0"; return $true }
    Write-Step FAIL $Step "node scripts/e2e/run.mjs exit $code"
    $false
}

function Get-SettingsHash {
    if (Test-Path -LiteralPath $Settings) { (Get-FileHash -LiteralPath $Settings -Algorithm SHA256).Hash.ToLower() }
}

function Remove-Leftovers {
    $uninstaller = Join-Path $InstallDir "uninstall.exe"
    if (Test-Path -LiteralPath $uninstaller) {
        Invoke-Exit $uninstaller @("/S") | Out-Null
        for ($i = 0; $i -lt 60 -and (Test-Path -LiteralPath $Exe); $i++) { Start-Sleep -Milliseconds 500 }
    }
    if ((Test-Path -LiteralPath $Exe) -and ((Get-Packages).Count -ne 0 -or (Test-Path -LiteralPath $Verb))) { Invoke-Exit $Exe @("unregister-context-menu") | Out-Null }
    if (Test-Path -LiteralPath $Exe) { Invoke-Exit $Exe @("remove-from-path") | Out-Null }
    Get-Packages | Remove-AppxPackage
    if (Test-Path -LiteralPath $InstallDir) { Remove-Item -LiteralPath $InstallDir -Recurse -Force -ErrorAction SilentlyContinue }
    $state = "package registered: $((Get-Packages).Count -ne 0); install directory exists: $(Test-Path -LiteralPath $InstallDir)"
    Write-Host "cleanup: $state"
}

$Installer = (Resolve-Path -LiteralPath $Installer).Path
$baseVersion = Get-InstallerVersion $Installer
if ($Upgrade) {
    $Upgrade = (Resolve-Path -LiteralPath $Upgrade).Path
    if ((Get-InstallerVersion $Upgrade) -le $baseVersion) {
        Write-Host "FAIL 0 upgrade candidate: $Upgrade must carry a version higher than $baseVersion" -ForegroundColor Red
        exit 1
    }
}

$existing = Get-Packages
if ($existing.Count -ne 0 -and -not $Force) {
    Write-Step FAIL "1 pre-check" "$PackageName $($existing[0].Version) is registered from $($existing[0].InstallLocation); unregister it or pass -Force"
    exit 1
}
$traces = @(Find-IqlebTraces -Programs ([Environment]::GetFolderPath("Programs")) -Desktop ([Environment]::GetFolderPath("Desktop")) -AppData $env:APPDATA -LocalAppData $env:LOCALAPPDATA -Work $Work)
if ($traces) {
    Write-Step FAIL "1 pre-check" "this profile already holds Iqleb, so nothing was changed: $($traces -join '; ')"
    exit 1
}
if (Test-Path -LiteralPath $InstallDir) {
    Write-Step FAIL "1 pre-check" "$InstallDir already exists"
    exit 1
}
$identity = [Security.Principal.WindowsIdentity]::GetCurrent()
if (([Security.Principal.WindowsPrincipal]$identity).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) {
    Write-Host "FAIL 0 standard user: this PowerShell is elevated; run it as a standard user" -ForegroundColor Red
    exit 1
}
$PathBefore = Get-UserPath
Write-Step PASS "1 pre-check" "no $PackageName package (or -Force), no trace of Iqleb and no $InstallDir"

New-Item -ItemType Directory -Path $Work | Out-Null
New-Item -ItemType Directory -Path (Split-Path $Settings) | Out-Null
Set-Content -LiteralPath $Settings -Value "{}" -Encoding ascii
$csv = Join-Path $Work "lifecycle.csv"
$json = Join-Path $Work "lifecycle.json"
Set-Content -LiteralPath $csv -Value "name,count`nalpha,1`nbeta,2" -Encoding ascii

try {
    if (-not (Install-Iqleb "2 install" $Installer)) { throw "step 2 failed" }

    $code = Invoke-Exit $Exe @("convert-silent", $csv, "--to", "json")
    if ($code -eq 0 -and (Test-Path -LiteralPath $json)) { Write-Step PASS "3 convert" "convert-silent exit 0, $json written" }
    else { Write-Step FAIL "3 convert" "convert-silent exit $code, json exists: $(Test-Path -LiteralPath $json)"; throw "step 3 failed" }

    if (-not (Invoke-Harness "4 harness")) { throw "step 4 failed" }

    $settingsHash = Get-SettingsHash
    $kept = @($json, $Settings)
    Write-Step PASS "5 settings" "$Settings sha256=$settingsHash"

    if ($Upgrade) {
        $upgraded = Install-Iqleb "6 upgrade" $Upgrade
        if ($upgraded -and (Get-SettingsHash) -ne $settingsHash) { Write-Step FAIL "6 upgrade settings" "$Settings changed during the upgrade" }
        elseif ($upgraded) { Write-Step PASS "6 upgrade settings" "$Settings unchanged" }
        if ($upgraded) { Invoke-Harness "6 upgrade harness" | Out-Null }
    } else {
        Write-Step SKIP "6 upgrade" "no -Upgrade installer given"
    }

    Uninstall-Iqleb "7 uninstall" $kept
    if ((Get-SettingsHash) -ne $settingsHash) { Write-Step FAIL "7 settings" "$Settings changed" }

    if (Install-Iqleb "8 reinstall" $Installer) {
        Test-StoppedUninstall "8 stopped uninstall"
        Uninstall-Iqleb "8 uninstall again" $kept
    }
} catch {
    if (@($script:Results | Where-Object Status -eq "FAIL").Count -eq 0) { Write-Step FAIL "unexpected error" $_.Exception.Message }
    Write-Host "stopped: $($_.Exception.Message)"
} finally {
    Remove-Leftovers
    Remove-Item -LiteralPath $Work, (Split-Path $Settings) -Recurse -Force -ErrorAction SilentlyContinue
}

$failed = @($script:Results | Where-Object Status -eq "FAIL")
$summary = ($script:Results | Group-Object Status | ForEach-Object { "$($_.Count) $($_.Name)" }) -join ", "
Write-Host "installer-lifecycle: $summary"
if ($failed -or (Get-Packages).Count -ne 0 -or (Test-Path -LiteralPath $InstallDir)) { exit 1 }
exit 0
