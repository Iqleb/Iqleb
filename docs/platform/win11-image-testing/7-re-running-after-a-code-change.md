# Re-running after a code change

Run the machine checks again after any change to `iqleb-image`,
`core/src/image.rs`, the conversion matrix or `shell-ext`:

```powershell
cargo xtask gen-sample-images
cargo build --release -p iqleb-cli -p iqleb-shell-ext
$files = Get-ChildItem .\data\test_datasets\images -File |
    Where-Object { $_.Name -ne 'MANIFEST.md' } | ForEach-Object FullName
.\target\release\iqleb-menu-probe.exe --in-proc --dll .\target\release\iqleb_shell_ext.dll @files
```

Then run checks B and C of [Part 3](4-part-3--machine-checks.md) with the
`iqleb.exe` built above.

Keep two details of these commands:

- Filter `MANIFEST.md` with `Where-Object`. With `-File` and no wildcard in the
  path, `-Exclude MANIFEST.md` matches nothing, and the probe reports "no files to
  probe".
- Pass `--dll`. The default search prefers `dist\iqleb-win11-dev\` over
  `target\release\`, so an old packaged DLL would answer instead of the one you
  built. The activation line that the probe prints names the DLL it loaded; check
  it.

`--in-proc` avoids the rebuild and registration of
[Part 2](3-part-2--rebuild-and-re-register.md), but proves nothing about
registration. Register again whenever `INPUT_EXTENSIONS` changes, because the
manifest is generated from it.

For problems with the build, the certificate or the registration, see
[Troubleshooting](../win11-testing-guide/10-troubleshooting.md#troubleshooting).
