# Part 3 — Create a local test certificate (one-time)

Run this from an **administrator** PowerShell window. Only an elevated run also
trusts the certificate machine-wide, which Part 5 needs; otherwise registration
fails with `0x800B0109` (see [Troubleshooting](10-troubleshooting.md#troubleshooting)).

```powershell
.\scripts\windows\new-dev-certificate.ps1
```

The script creates a self-signed certificate, exports it to `.\dev-cert\`, and
trusts it locally. Click **Yes** on the security dialog, where Windows asks you to
confirm trust in the new certificate.

`.\dev-cert\` is git-ignored; never commit it. This is not the release
certificate. It only serves to test the packaging.
