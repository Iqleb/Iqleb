# Part 2 — Rebuild and re-register

Rebuild and register again even when a package is already registered. A sparse
package whose manifest predates a format change stays registered:
`Get-AppxPackage` reports it as usual, and the only symptom is a menu that does
not appear on the newer extensions.

```powershell
.\scripts\windows\build-and-package.ps1
.\scripts\windows\register.ps1 -RestartExplorer
```

AppX refuses a package with the same identity, the same version and different
content with `0x80073CFB` rather than treating it as an update. On that error
`register-context-menu`, which `register.ps1` runs, unregisters the old package
and registers the new one, so you do not need to unregister first.

If you run `iqleb-app.exe` yourself, use `Start-Process -Wait -PassThru`, never a
bare `&`. It is a windowed-subsystem binary, so with `&` a real failure shows as
a blank exit code.

Confirm the registration is the one you just built:

```powershell
$m = Join-Path (Get-AppxPackage AhedJneed.Iqleb).InstallLocation AppxManifest.xml
$types = [regex]::Matches((Get-Content $m -Raw), 'ItemType Type="\.([a-z0-9]+)"') |
    ForEach-Object { $_.Groups[1].Value }
"$($types.Count) item types: $($types -join ', ')"
```

Expect 160 item types, ending `fodp, gz, zst, zstd, bz2, xz, lzma`: one for each
input extension and one for each of the six compression suffixes. Anything less
means that the old package is still registered.
