# Show in folder

This page describes what Show in folder does on Linux, and what happens when no file manager answers.

Show in folder first asks the desktop over D-Bus to select the file in a file manager. It needs a session bus and tries `org.freedesktop.FileManager1`, then the `org.freedesktop.portal.OpenURI` portal. These are missing in a minimal window manager session, in an SSH or `su` session without a session bus, or with a file manager that does not implement FileManager1.

When the D-Bus request fails, Iqleb runs `xdg-open` on the canonical absolute path of the file's parent folder. The folder then opens without the file selected. Iqleb polls the command for at most 1.5 seconds, because it runs on the main thread and `xdg-open` often stays in the foreground until the file manager window closes:

| Within 1.5 seconds | Result |
|---|---|
| `xdg-open` exits with 0 | Success |
| `xdg-open` is still running | Success; a background thread waits for it to end |
| `xdg-open` exits with another status, or does not start | The localized `no-file-manager` error ("No file manager available") |

The error takes the place of the D-Bus error name or an operating system error that blames the file.

Only a file that the session wrote or opened is ever shown. macOS and Windows use their native function.
