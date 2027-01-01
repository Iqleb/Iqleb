[CmdletBinding()]
param(
    [string]$Publisher = "CN=Iqleb Dev, O=Iqleb Local Testing",
    [string]$PackageName = "AhedJneed.Iqleb",
    [string]$DisplayName = "Iqleb",
    [string]$PublisherDisplayName = "Iqleb",
    [string]$Version,
    [string]$Arch = "x64",
    [string]$StageDir,
    [string]$OutDir,
    [string]$PfxPath,
    [string]$PfxPassword = "iqleb-dev",
    [string]$SignedPublisher,
    [switch]$SkipBuild
)

$ErrorActionPreference = "Stop"

if ($PSBoundParameters.ContainsKey("SignedPublisher") -and [string]::IsNullOrWhiteSpace($SignedPublisher)) {
    throw "SignedPublisher must not be blank when supplied."
}
if ($SignedPublisher -and $SkipBuild) {
    throw "-SignedPublisher cannot be combined with -SkipBuild because IQLEB_SIGNED_PUBLISHER is compiled into iqleb-app.exe."
}

if (-not $StageDir) { $StageDir = Join-Path $PSScriptRoot "..\..\target\store-package" }
if (-not $OutDir) { $OutDir = Join-Path $PSScriptRoot "..\..\dist\store-submission" }

$repoRoot = (Resolve-Path -LiteralPath (Join-Path $PSScriptRoot "..\..")).Path
Set-Location -LiteralPath $repoRoot

function Find-SdkTool {
    param([Parameter(Mandatory)][string]$Name)
    $bin = "${env:ProgramFiles(x86)}\Windows Kits\10\bin"
    if (-not (Test-Path -LiteralPath $bin)) {
        throw "Windows SDK bin directory not found at '$bin'."
    }
    $found = Get-ChildItem -LiteralPath $bin -Directory |
        Sort-Object Name -Descending |
        ForEach-Object { Join-Path $_.FullName "x64\$Name" } |
        Where-Object { Test-Path -LiteralPath $_ } |
        Select-Object -First 1
    if (-not $found) {
        throw "Could not find $Name under '$bin'. Install the Windows SDK."
    }
    return $found
}

function Assert-ExitCode {
    param([Parameter(Mandatory)][string]$Step)
    if ($LASTEXITCODE -ne 0) {
        throw "$Step failed with exit code $LASTEXITCODE"
    }
}

$makeappx = Find-SdkTool "makeappx.exe"
$makepri = Find-SdkTool "makepri.exe"
$signtool = Find-SdkTool "signtool.exe"

if (-not $Version) {
    $cargoToml = Get-Content -LiteralPath (Join-Path $repoRoot "Cargo.toml") -Raw
    $inWorkspacePkg = $false
    foreach ($line in ($cargoToml -split "`r?`n")) {
        if ($line -match '^\[workspace\.package\]\s*$') { $inWorkspacePkg = $true; continue }
        if ($inWorkspacePkg -and $line -match '^\[') { break }
        if ($inWorkspacePkg -and $line -match '^version\s*=\s*"([^"]+)"') {
            $Version = $Matches[1]
            break
        }
    }
    if (-not $Version) {
        throw "Could not read workspace version from Cargo.toml."
    }
}

$versionParts = @($Version -split '\.')
if ($versionParts.Count -lt 1 -or $versionParts.Count -gt 4) {
    throw "Version '$Version' must have 1 to 4 dotted numeric parts."
}
foreach ($part in $versionParts) {
    $num = 0
    if (-not [int]::TryParse($part, [ref]$num) -or $num -lt 0 -or $num -gt 65535) {
        throw "Version part '$part' in '$Version' must be an integer 0-65535."
    }
}
while ($versionParts.Count -lt 4) { $versionParts += "0" }
$paddedVersion = $versionParts -join "."

if (-not $SkipBuild) {
    if ($Arch -ne "x64") {
        throw "Automated build currently supports -Arch x64 only; pass -SkipBuild with prebuilt binaries for '$Arch'."
    }
    $null | pnpm install --frozen-lockfile
    Assert-ExitCode "pnpm install"
    $null | pnpm build
    Assert-ExitCode "pnpm build"
    $hadSignedPublisher = Test-Path Env:IQLEB_SIGNED_PUBLISHER
    $prevSignedPublisher = $env:IQLEB_SIGNED_PUBLISHER
    try {
        if ($SignedPublisher) {
            $env:IQLEB_SIGNED_PUBLISHER = $SignedPublisher.Trim()
        } else {
            Remove-Item Env:IQLEB_SIGNED_PUBLISHER -ErrorAction SilentlyContinue
        }
        $env:CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_LINKER = "link.exe"
        $null | cargo build --release --locked -p iqleb -p iqleb-cli -p iqleb-shell-ext --features iqleb/custom-protocol
        Assert-ExitCode "cargo build"
    } finally {
        if ($hadSignedPublisher) {
            $env:IQLEB_SIGNED_PUBLISHER = $prevSignedPublisher
        } else {
            Remove-Item Env:IQLEB_SIGNED_PUBLISHER -ErrorAction SilentlyContinue
        }
    }
}

$targetRoot = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path $repoRoot "target" }
$releaseDir = Join-Path $targetRoot "release"
$exePath = Join-Path $releaseDir "iqleb-app.exe"
$cliPath = Join-Path $releaseDir "iqleb.exe"
$dllPath = Join-Path $releaseDir "iqleb_shell_ext.dll"

$null | cargo xtask check-pe-imports $cliPath $dllPath $exePath
Assert-ExitCode "cargo xtask check-pe-imports"

if (Test-Path -LiteralPath $StageDir) {
    Remove-Item -LiteralPath $StageDir -Recurse -Force
}
New-Item -ItemType Directory -Force -Path $OutDir | Out-Null

$assetsDir = Join-Path $OutDir "assets"
$genArgs = @(
    "xtask", "gen-store-package",
    "--publisher", $Publisher,
    "--package-name", $PackageName,
    "--display-name", $DisplayName,
    "--publisher-display-name", $PublisherDisplayName,
    "--version", $paddedVersion,
    "--arch", $Arch,
    "--exe", $exePath,
    "--cli", $cliPath,
    "--dll", $dllPath,
    "--out-dir", $StageDir,
    "--listing-assets-dir", $assetsDir
)
$null | cargo @genArgs
Assert-ExitCode "cargo xtask gen-store-package"

$null | cargo xtask check-release-layout --layout windows-store --dir $StageDir
Assert-ExitCode "cargo xtask check-release-layout"

$stageTrimmed = $StageDir.TrimEnd('\')
$priConfig = Join-Path ([System.IO.Path]::GetTempPath()) ("iqleb-priconfig-" + [guid]::NewGuid().ToString("N") + ".xml")
$priOut = Join-Path $stageTrimmed "resources.pri"
try {
    $null | & $makepri createconfig /cf $priConfig /dq en-US /pv 10.0.0 /o
    Assert-ExitCode "makepri createconfig"
    [xml]$priXml = Get-Content -LiteralPath $priConfig -Raw
    $packagingNodes = @($priXml.SelectNodes("//packaging"))
    foreach ($node in $packagingNodes) {
        $null = $node.ParentNode.RemoveChild($node)
    }
    $priXml.Save($priConfig)
    $null | & $makepri new /pr $stageTrimmed /cf $priConfig /of $priOut /in $PackageName /o
    Assert-ExitCode "makepri new"
} finally {
    if (Test-Path -LiteralPath $priConfig) {
        Remove-Item -LiteralPath $priConfig -Force -ErrorAction SilentlyContinue
    }
}

$msixPath = Join-Path $OutDir "Iqleb_${paddedVersion}_${Arch}.msix"
if (Test-Path -LiteralPath $msixPath) {
    Remove-Item -LiteralPath $msixPath -Force
}
$null | & $makeappx pack /d $stageTrimmed /p $msixPath /o
Assert-ExitCode "makeappx pack"

$signedPath = Join-Path $OutDir "Iqleb_${paddedVersion}_${Arch}.dev-signed.msix"
if ($PfxPath) {
    if (-not (Test-Path -LiteralPath $PfxPath)) {
        throw "Signing certificate not found at '$PfxPath'."
    }
    Copy-Item -LiteralPath $msixPath -Destination $signedPath -Force
    $null | & $signtool sign /fd SHA256 /f $PfxPath /p $PfxPassword $signedPath
    Assert-ExitCode "signtool sign"
} elseif (Test-Path -LiteralPath $signedPath) {
    Remove-Item -LiteralPath $signedPath -Force
}

$listingSource = Join-Path $repoRoot "docs\platform\microsoft-store-listing.md"
if (Test-Path -LiteralPath $listingSource) {
    Copy-Item -LiteralPath $listingSource -Destination (Join-Path $OutDir "listing-draft.md") -Force
}

$sumsPath = Join-Path $OutDir "SHA256SUMS"
$null | cargo xtask sha256sums --dir $OutDir --out $sumsPath
Assert-ExitCode "cargo xtask sha256sums"

Write-Host "Store MSIX ready: $msixPath"
Get-ChildItem -LiteralPath $OutDir | Format-Table Name, Length -AutoSize
