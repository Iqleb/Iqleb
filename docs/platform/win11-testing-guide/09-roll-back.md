# Roll back

Every step of the setup can be undone. Run these in reverse order of setup:

```powershell
# Remove the menu
.\scripts\windows\unregister.ps1 -RestartExplorer

# Remove the test certificate's trust
# (the LocalMachine stores need an administrator window)
Get-ChildItem Cert:\CurrentUser\Root, Cert:\CurrentUser\TrustedPeople, Cert:\CurrentUser\My, Cert:\LocalMachine\Root, Cert:\LocalMachine\TrustedPeople |
    Where-Object { $_.Subject -eq "CN=Iqleb Dev, O=Iqleb Local Testing" } |
    Remove-Item

# Delete local build output and certificate files (optional)
Remove-Item -Recurse -Force .\dist, .\dev-cert, .\target
```

Do not open `.\dist\iqleb-win11-dev\iqleb-app.exe` before `.\dist` is deleted:
on launch the app registers the menu again.

If Iqleb is also installed on this computer, start the installed Iqleb after the
rollback. It registers its own menu again. If the menu does not come back, run
its installer again.

You can turn Developer Mode off where you turned it on (Part 1, step 5).

If something still seems wrong, open **Start** → `Recovery` → **Open System
Restore** and choose the restore point you created at the start. It reverts the
certificate trust, Developer Mode and the package registration in one step.
