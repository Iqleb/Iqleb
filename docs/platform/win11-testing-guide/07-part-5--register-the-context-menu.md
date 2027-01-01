# Part 5 — Register the context menu

This page registers the Explorer menu of the build.

```powershell
.\scripts\windows\register.ps1 -RestartExplorer
```

The script runs `iqleb-app.exe register-context-menu`, the same command as the
installer, and then restarts Explorer so that the registration takes effect
immediately. Explorer caches shell-extension metadata, and without a restart the
menu can take minutes to appear.

Restarting Explorer ends `explorer.exe` and lets Windows start the shell again by
itself. Every open File Explorer window is closed and is not restored, and no new
window is opened.

If Iqleb is also installed on this computer, the command takes the menu over from
the installed copy. [Roll back](09-roll-back.md) says how to return it.

Success prints `Windows 11: registered the Iqleb context-menu package.`
For any other output, see [Troubleshooting](10-troubleshooting.md#troubleshooting).
