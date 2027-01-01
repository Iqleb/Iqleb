# Sparse MSIX packaging ("package with external location")

The package grants identity, and its content stays in the install directory (`uap10:AllowExternalContent`). The MSIX itself contains only `AppxManifest.xml` and logo PNGs. `cargo xtask gen-sparse-package` generates the manifest; `manifest_xml` in `xtask/src/sparse_manifest.rs` has the full XML.

## Decisions in the manifest

| Part of the manifest | Value and reason |
|---|---|
| `Identity/@Publisher` | Must byte-match the subject of the signing certificate, or registration fails on users' machines |
| `Identity/@Name` and the CLSID | Come from `src-tauri/shell-ext/src/identity.rs` |
| `Identity/@Version` | The workspace version, or `--version` |
| `uap10:AllowExternalContent` | `true`. Together with the `ExternalLocationUri` given at registration, it points the content root of the package at the install directory |
| `TargetDeviceFamily MinVersion` | `10.0.19041.0`, the lowest version that supports `AllowExternalContent`. The compact-menu extension has no effect below Windows 11 |
| `rescap:Capability runFullTrust` | Required for any packaged Win32 app |
| `rescap:Capability unvirtualizedResources` | Required to register COM and Explorer extensions from an external location |
| `<Application Id="Iqleb" Executable="iqleb-app.exe">` | Gives the AUMID `<PackageFamilyName>!Iqleb`. Toasts show the name and logos of its `VisualElements` once identity exists |
| `com:SurrogateServer` class | `Path="iqleb_shell_ext.dll"`, `ThreadingModel="STA"` (which Explorer expects), and the one stable CLSID as its `Id` |
| `desktop5:ItemType` | One per entry in `iqleb_formats::INPUT_EXTENSIONS` (including `.ts`) and `COMPRESSION_EXTENSIONS`. Each points its `Verb` at that CLSID |

Omitting either capability fails validation with `0x80080204`.

The six entries for compression suffixes do not admit arbitrary compressed files. File-name admission and target filtering stay in the DLL's `GetState`.

## Build and sign

```
makeappx pack /d <staging-dir> /p iqleb-sparse.msix /nv
signtool sign /fd SHA256 /a <cert> iqleb-sparse.msix
```

The certificate is the same as for the executable and the DLL.

arm64 is not supported. `ProcessorArchitecture` is set per package, so arm64 needs a second sparse package.
