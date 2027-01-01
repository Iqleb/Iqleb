# References

These pages of other publishers describe the Windows interfaces that the menu uses.

- Microsoft: [Grant package identity by packaging with external location](https://learn.microsoft.com/windows/apps/desktop/modernize/grant-identity-to-nonpackaged-apps)
- Microsoft: [Integrate a packaged desktop app with File Explorer](https://learn.microsoft.com/windows/apps/desktop/modernize/integrate-packaged-app-with-file-explorer)
  (the `windows.fileExplorerContextMenus` / `desktop5:ItemType` example)
- Microsoft: [`IExplorerCommand`](https://learn.microsoft.com/windows/win32/api/shobjidl_core/nn-shobjidl_core-iexplorercommand)
- 7-Zip 24.09 changelog (added the `IExplorerCommand`/sparse-package menu)
- [microsoft/PowerToys](https://github.com/microsoft/PowerToys) — sparse-package + `IExplorerCommand` implementations (C++)
- [`windows` crate](https://crates.io/crates/windows) +
  `windows-implement` — Rust COM implementation support
