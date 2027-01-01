# Target architecture

This page shows the files in the install directory and how each version of Windows uses them.

```
install dir (e.g. C:\Program Files\Iqleb\)
├── iqleb-app.exe            Tauri binary (desktop app + convert-silent)
├── iqleb_shell_ext.dll      IExplorerCommand handler, declared for Explorer
├── iqleb-sparse.msix        sparse package (manifest + logo assets only)
└── Assets\*.png             the logos the manifest names, beside the exe

registration (per user)
├── Win 11 (build ≥ 22000):  Add-AppxPackage …-ExternalLocation <install dir>
│                            └─ compact menu AND classic menu both served by
│                               the IExplorerCommand handler; HKCU verbs
│                               removed
└── Win 10:                  HKCU verbs
```

When Windows 11 refuses the package, registration falls back to the `HKCU` verbs; see [Coexistence with the HKCU verbs](6-coexistence-with-the-hkcu-verbs-win10-vs-win11.md).

The design has three pieces:

- `iqleb_shell_ext.dll` is a `cdylib` crate that implements `IExplorerCommand` with a flyout of one subcommand per format. It never converts anything in-process. Each subcommand starts `iqleb-app.exe convert-silent "<path>" --to <fmt>`, the same command that the registry verbs run, so both share the engine, the output naming and the toasts.
- `iqleb-sparse.msix` is a sparse package that contains only `AppxManifest.xml` and logo assets. `AllowExternalContent` points its content root at the install directory. Windows resolves the manifest's `Assets\*.png` paths against that directory, not against the package, so the install directory must carry its own `Assets\` copy of the logos. Without it the icon in the toast header is blank.
- `register-context-menu` checks the Windows build (22000 or later) and picks the sparse package or the `HKCU` verbs. `unregister-context-menu` removes both.
