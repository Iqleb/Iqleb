# Package identity, AUMID, and toast branding

Registering the sparse package gives the app package identity. A process has the identity of the package when its executable is the one declared in the manifest and it runs from the registered external location. Its AppUserModelID (AUMID) is then `<PackageFamilyName>!Iqleb`.

- Toasts sent under this AUMID carry Iqleb's display name and icon from the manifest.
- Runs without identity, such as on Windows 10 or from a development build, use the unpackaged fallback of `notify-rust`, which attributes the toast to the AUMID of Windows PowerShell.

Identity is also the prerequisite for proper entries under **Settings > Apps > Notifications**, share-target registration and similar features. Iqleb does not use these.

## Implementation

The toast sender in `src-tauri/src/shell/notify.rs` uses the Iqleb AUMID when package identity is present. The test at run time is whether `GetCurrentApplicationUserModelId` succeeds, in `packaged_menu::current_aumid`.
