<#
.SYNOPSIS
  Creates (or reuses) a self-signed code-signing certificate for local
  Iqleb sparse-package testing, and trusts it on this machine.

.DESCRIPTION
  Run this once. It:

    1. Creates a self-signed certificate (or reuses one with the same
       subject if you've already run this) in the CurrentUser certificate
       store.
    2. Exports it as a password-protected .pfx file under .\dev-cert\
       (git-ignored — this directory contains a private key and must
       never be committed).
    3. Exports the public certificate and imports it into this user's
       Trusted People and Trusted Root Certification Authorities stores,
       so Windows trusts packages signed with it. Windows will show a
       security-warning dialog for the Root import — this is normal for
       any root-trust addition, admin or not.
    4. If run elevated, also imports into the LocalMachine Trusted People
       and Trusted Root stores. This is required for register.ps1 to
       work: sparse-package registration is staged by the system-wide
       AppX deployment service, which checks LocalMachine's trust stores,
       not CurrentUser's, even with Developer Mode on.
    5. Prints the certificate Subject to pass to
       build-and-package.ps1 / `cargo xtask gen-sparse-package --publisher`.

  If you don't run this elevated, it still succeeds, but register.ps1 will
  fail with error 0x800B0109 ("the root certificate of the signature in
  the app package or bundle must be trusted") until you either re-run
  this script elevated, or manually import .\dev-cert\iqleb-dev.cer into
  Cert:\LocalMachine\TrustedPeople and Cert:\LocalMachine\Root from an
  administrator PowerShell window.

  This certificate is for LOCAL TESTING ONLY. Never distribute it or use
  it to sign anything you give to someone else.

.EXAMPLE
  .\scripts\windows\new-dev-certificate.ps1
#>

[CmdletBinding()]
param(
    [string]$Subject = "CN=Iqleb Dev, O=Iqleb Local Testing",
    [string]$OutDir,
    [string]$PfxPassword = "iqleb-dev"
)

if (-not $OutDir) { $OutDir = Join-Path $PSScriptRoot "..\..\dev-cert" }
$ErrorActionPreference = "Stop"

Write-Host "== Iqleb dev code-signing certificate ==" -ForegroundColor Cyan

$existing = Get-ChildItem Cert:\CurrentUser\My | Where-Object { $_.Subject -eq $Subject } | Select-Object -First 1
if ($existing) {
    Write-Host "Reusing existing certificate: $($existing.Thumbprint)"
    $cert = $existing
} else {
    Write-Host "Creating a new self-signed certificate..."
    $cert = New-SelfSignedCertificate `
        -Type Custom `
        -Subject $Subject `
        -KeyUsage DigitalSignature `
        -FriendlyName "Iqleb Dev Signing Certificate" `
        -CertStoreLocation "Cert:\CurrentUser\My" `
        -TextExtension @("2.5.29.37={text}1.3.6.1.5.5.7.3.3", "2.5.29.19={text}")
    Write-Host "Created: $($cert.Thumbprint)"
}

New-Item -ItemType Directory -Force -Path $OutDir | Out-Null
$pfxPath = Join-Path $OutDir "iqleb-dev.pfx"
$cerPath = Join-Path $OutDir "iqleb-dev.cer"

$securePwd = ConvertTo-SecureString -String $PfxPassword -Force -AsPlainText
Export-PfxCertificate -Cert "Cert:\CurrentUser\My\$($cert.Thumbprint)" -FilePath $pfxPath -Password $securePwd | Out-Null
Export-Certificate -Cert "Cert:\CurrentUser\My\$($cert.Thumbprint)" -FilePath $cerPath | Out-Null

Write-Host "Trusting the certificate for the current user (TrustedPeople + Root)..."
Write-Host "(Windows may show a security warning dialog for the Root import — click Yes; this is the certificate you just created.)" -ForegroundColor Yellow
Import-Certificate -FilePath $cerPath -CertStoreLocation Cert:\CurrentUser\TrustedPeople | Out-Null
Import-Certificate -FilePath $cerPath -CertStoreLocation Cert:\CurrentUser\Root | Out-Null

$isElevated = ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole([Security.Principal.WindowsBuiltinRole]::Administrator)
if ($isElevated) {
    Write-Host "Running elevated: also trusting the certificate machine-wide (required for sparse-package registration)..."
    Import-Certificate -FilePath $cerPath -CertStoreLocation Cert:\LocalMachine\TrustedPeople | Out-Null
    Import-Certificate -FilePath $cerPath -CertStoreLocation Cert:\LocalMachine\Root | Out-Null
} else {
    Write-Host ""
    Write-Host "Not running elevated -- skipped the LocalMachine trust stores." -ForegroundColor Yellow
    Write-Host "register.ps1 will fail with error 0x800B0109 until you also run, from an" -ForegroundColor Yellow
    Write-Host "administrator PowerShell window:" -ForegroundColor Yellow
    Write-Host "  Import-Certificate -FilePath '$cerPath' -CertStoreLocation Cert:\LocalMachine\TrustedPeople" -ForegroundColor Yellow
    Write-Host "  Import-Certificate -FilePath '$cerPath' -CertStoreLocation Cert:\LocalMachine\Root" -ForegroundColor Yellow
}

Write-Host ""
Write-Host "Done." -ForegroundColor Green
Write-Host "Certificate subject (use this as -Publisher below):"
Write-Host "  $Subject"
Write-Host ""
Write-Host "PFX file:     $pfxPath"
Write-Host "PFX password: $PfxPassword"
Write-Host ""
Write-Host "Next: .\scripts\windows\build-and-package.ps1"
