# Part 4 — Build and package

This page builds the app and packs it.

```powershell
.\scripts\windows\build-and-package.ps1
```

The script runs these steps:

1. Build the frontend.
2. Build `iqleb-app.exe` and `iqleb_shell_ext.dll` in release mode.
3. Generate the manifest with `cargo xtask gen-sparse-package`.
4. Pack with `makeappx`.
5. Sign with `signtool` and the certificate of Part 3.
6. Stage the result into `.\dist\iqleb-win11-dev\`.

The first run takes several minutes; later runs are faster. On failure the error
names the broken step; see [Troubleshooting](10-troubleshooting.md#troubleshooting).

Confirm `Get-ChildItem .\dist\iqleb-win11-dev` lists `iqleb-app.exe`,
`iqleb_shell_ext.dll`, `iqleb-sparse.msix`, and an `Assets` folder.

`pnpm build` writes the frontend to `.\dist\frontend\`, and the app embeds
only that folder. The staged and release files beside it in `.\dist\` never
become part of a later build of the app.

## Build the installer

To build the installer as well, add `-Installer`:

```powershell
.\scripts\windows\build-and-package.ps1 -Installer
```

It writes `dist\release\Iqleb_<version>_x64-setup.exe`,
`iqleb-windows-x64.zip`, `iqleb-cli-x64.exe` and `SHA256SUMS`, checks the
checksums, and prints `SIGNED` or `UNSIGNED` per shipped file; see
[Building the Windows installer locally](../../engineering/releases/local-builds.md#building-the-windows-installer-locally).
The first run downloads the NSIS toolchain into Tauri's cache.
[Lifecycle testing](../win11-lifecycle-testing.md) installs, upgrades and
uninstalls it with one command.

## Check the app window

The script builds the app with `--features iqleb/custom-protocol`, so the
staged exe loads the frontend embedded in it. A plain `cargo build --release
-p iqleb` without that feature makes a development build whose window loads
`http://localhost:1420` and stays empty unless `pnpm dev` runs.

To check the built window itself, run the real-app harness against the
release exe and CLI:

```powershell
cargo build --release --locked -p iqleb-cli
pnpm e2e --exe target\release\iqleb-app.exe --cli target\release\iqleb.exe
```

It needs every scenario to print `PASS` and exits 0; see
[Real-app tests](../../engineering/real-app-tests.md). It does not reach the
native Open dialog, the native folder dialog, a real drag from Explorer, the
Explorer context menu or Windows toasts: those remain the manual checks of
[Part 6](08-part-6--functional-testing.md).

To try the app's window by hand, use a debug build (`pnpm tauri dev` or
`pnpm tauri build --debug`), not the staged `iqleb-app.exe`:

| Build | Identifier | Settings and WebView2 profile |
|---|---|---|
| Debug | `com.iqleb.desktop.dev` | Apart from an installed Iqleb's |
| Release, which includes the staged app | `com.iqleb.desktop` | Shared with an installed Iqleb |

See [Build & run](../../../CONTRIBUTING.md#build--run).

The menu checks do not depend on the identifier. Registration uses the sparse
package's own identity, and a menu click runs `iqleb-app.exe convert-silent`,
which reads no settings and opens no window in a debug or a release build.
