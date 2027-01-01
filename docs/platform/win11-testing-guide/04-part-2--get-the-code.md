# Part 2 — Get the code

This page clones the repository.

```powershell
cd $HOME\Documents
git clone https://github.com/Iqleb/Iqleb.git
cd Iqleb
```

All commands of this guide run from this `Iqleb` folder.

If PowerShell refuses a `.ps1` script because running scripts is disabled on the
system, allow scripts for the current window only, and repeat this in every new
window:

```powershell
Set-ExecutionPolicy -Scope Process -ExecutionPolicy Bypass
```
