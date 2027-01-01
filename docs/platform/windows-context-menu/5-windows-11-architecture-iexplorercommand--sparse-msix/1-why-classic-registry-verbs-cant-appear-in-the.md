# Why classic registry verbs can't appear in the compact menu

The top of the Windows 11 right-click menu is a compact menu. It is filled only from `IExplorerCommand` COM handlers that are declared in the manifest of an app with package identity (MSIX).

Classic registry verbs under `HKCU\Software\Classes\SystemFileAssociations\.<ext>\shell`, which the Windows 10 registration writes, are never promoted into it, cascading or not. They appear only in the classic menu behind **Show more options** (Shift+F10). No registry value, group policy or manifest flag promotes a classic verb into the compact menu.

The only supported route, which 7-Zip (since 24.09) and PowerToys also use, has two parts:

1. An in-process COM DLL that implements `IExplorerCommand`.
2. Package identity for a plain Win32 app, obtained by registering a sparse MSIX package ("package with external location") whose manifest declares the DLL as a context-menu handler.

Package identity also gives toasts the Iqleb name and icon. Toasts of an unpackaged app are attributed to "Windows PowerShell" (see [Package identity, AUMID, and toast branding](5-package-identity-aumid-and-toast-branding.md#package-identity-aumid-and-toast-branding)).
