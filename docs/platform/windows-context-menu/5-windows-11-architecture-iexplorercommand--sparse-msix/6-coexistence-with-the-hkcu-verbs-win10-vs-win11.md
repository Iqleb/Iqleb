# Coexistence with the HKCU verbs (Win10 vs Win11)

On Windows 11, packaged `IExplorerCommand` verbs appear in both the compact menu and the classic **Show more options** menu. With the `HKCU` verbs also registered, the classic menu would show two "Convert with Iqleb" entries. A machine therefore has one of the two, never both:

| | Windows 10 (build below 22000) | Windows 11 (build 22000 or later) | Windows 11, package refused |
|---|---|---|---|
| Sparse package and DLL | Not registered | Registered | Not registered, or removed |
| `HKCU` verbs | Registered | Not registered, or removed | Registered |
| Compact menu | Does not exist | Top-level "Convert with Iqleb" flyout | No entry |
| Classic menu (Shift+F10) | Top-level entry | Served by the packaged handler, once | Served by the verbs |
| Toast attribution | Windows PowerShell | Iqleb, through the package AUMID | Windows PowerShell |

## When the package is refused

The last column is the fallback for a machine with no working Iqleb package. A package that was registered before is handled first:

- When its folder still holds the handler DLL and the msix, the package stays. The command adds no verbs and exits 1.
- When its files are gone, the command removes the package and then writes the verbs. If the removal fails, it adds no verbs and exits 1.

## Registering and unregistering

`register-context-menu` reads the OS build once (`RtlGetVersion`, threshold build 22000).

- On Windows 11, `register` adds the package and deletes any `HKCU` verbs left from an earlier Windows 10 registration or an OS upgrade.
- `unregister` removes both unconditionally. Each removal does nothing when there is nothing to remove.
- After an upgrade from Windows 10 to Windows 11, the next normal start of the desktop app registers again and moves the machine to the packaged handler ([registration lifecycle](7-registration-lifecycle-in-the-future-installer.md)).

## Why Windows 10 does not use the package

The package could give Windows 10 branded toasts, but it is not registered there. Packaged context-menu verbs also appear in the classic menu of Windows 10, which would duplicate the `HKCU` entries or force Iqleb to drop them, and the flyout of packaged verbs is not reliable on Windows 10. Windows 10 therefore keeps the registry verbs and the attribution to Windows PowerShell.
