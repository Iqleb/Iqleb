[CmdletBinding()]
param(
    [Parameter(Mandatory)][string[]]$Path,
    [string]$Publisher,
    [switch]$Report
)

$ErrorActionPreference = "Stop"

function Format-Subject([string]$Subject) { $Subject -replace ',\s+', ',' }

$failures = foreach ($file in $Path) {
    $signature = Get-AuthenticodeSignature -LiteralPath $file
    $name = Split-Path -Leaf $file
    $hash = (Get-FileHash -LiteralPath $file -Algorithm SHA256).Hash.ToLower()
    if ($signature.Status -eq "NotSigned") {
        Write-Host "UNSIGNED $name sha256=$hash"
        if (-not $Report) { "${name}: not signed" }
    } elseif ($Report) {
        Write-Host "SIGNED $name status=$($signature.Status) signer=$($signature.SignerCertificate.Subject) timestamped=$([bool]$signature.TimeStamperCertificate) sha256=$hash"
    } elseif ($signature.Status -ne "Valid") {
        "${name}: Authenticode status is $($signature.Status)"
    } elseif (-not $signature.TimeStamperCertificate) {
        "${name}: signature carries no RFC 3161 timestamp"
    } elseif ($Publisher -and (Format-Subject $signature.SignerCertificate.Subject) -cne (Format-Subject $Publisher)) {
        "${name}: signer '$($signature.SignerCertificate.Subject)' does not match Publisher '$Publisher'"
    } else {
        Write-Host "OK $name signer=$($signature.SignerCertificate.Subject) sha256=$hash"
    }
}

if ($failures) {
    $failures | ForEach-Object { Write-Host "FAIL $_" }
    exit 1
}
