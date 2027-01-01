# Microsoft Store distribution (Windows 11 MSIX)

This page covers the full, non-sparse Windows 11 MSIX package of Iqleb that is planned for the Microsoft Store: its design, how to build and test it, its limits and the recorded checks. Iqleb is not in the Microsoft Store yet.

## Distribution route

- The Store package is a full, non-sparse MSIX with `rescap:Capability Name="runFullTrust"` only. It omits `uap10:AllowExternalContent` and `unvirtualizedResources`.
- Microsoft Store re-signs submitted MSIX packages for free, so Store distribution does not require a Certum or OV code-signing certificate. Store-installed copies bypass SmartScreen warnings.
- Store packaging does not affect the direct GitHub release files: the NSIS installer (`Iqleb_<version>_x64-setup.exe`), the zip bundle (`iqleb-windows-x64.zip`) and the standalone CLI (`iqleb-cli-x64.exe`). `.github/workflows/release.yml` builds them, and they need commercial Authenticode signing, except for v0.1.0 (see [Releases](../engineering/releases.md)).

## Before a submission

Only the project owner submits the package. Before that, the owner does these steps:

1. Maintain a Microsoft Partner Center developer account.
2. Reserve the app name Iqleb in Partner Center.
3. Obtain the assigned `Identity/@Name` and `Identity/@Publisher` values from Partner Center.
4. Rebuild the Store package with `scripts/windows/build-store-msix.ps1`. Pass those exact values as `-PackageName` and `-Publisher`, and pass `-SignedPublisher "Iqleb"` (or the Store publisher display name).
5. Host the privacy policy at a publicly reachable URL, for example on GitHub Pages at `https://iqleb.github.io/Iqleb/privacy`. It must match the [privacy policy summary](microsoft-store-listing.md#privacy-policy-summary-for-store-listing--privacy-url).

An MSIX submission to the Microsoft Store needs no commercial Authenticode certificate. Local sideload testing uses a self-signed development certificate installed only on the test machine (see [Build, local trial, and WACK runbook](#build-local-trial-and-wack-runbook)).

## Package layout and manifest design

`cargo xtask gen-store-package` generates the Store manifest and stages the package.

### Capabilities

The manifest declares only `<rescap:Capability Name="runFullTrust" />`.

- `uap10:AllowExternalContent` is omitted because this is a full MSIX
  package: all executables, DLLs, notices, and visual assets live inside the
  package itself rather than beside an external installer folder.
- `unvirtualizedResources` is omitted because app settings and WebView2
  user data can virtualize cleanly under the package's `LocalCache`. Converted
  user files are written directly next to the user-selected source files.

### Single `<Application>` and CLI execution alias

The package declares a single application entry:

```xml
<Application Id="Iqleb" Executable="iqleb-app.exe" EntryPoint="Windows.FullTrustApplication" desktop4:SupportsMultipleInstances="true">
```

`desktop4:SupportsMultipleInstances="true"` is required by `makeappx.exe`
semantic validation (`0x80080204`) whenever a console execution alias is
declared on the application.

The bundled command-line tool (`iqleb.exe`) is exposed through an app execution
alias attached to that application rather than a second hidden application:

```xml
<uap5:Extension Category="windows.appExecutionAlias" Executable="iqleb.exe" EntryPoint="Windows.FullTrustApplication">
  <uap5:AppExecutionAlias desktop4:Subsystem="console">
    <uap5:ExecutionAlias Alias="iqleb.exe" />
  </uap5:AppExecutionAlias>
</uap5:Extension>
```

Keeping a single `<Application>` avoids the refusal of headless apps with
`AppListEntry="none"` and eliminates the need for a `HeadlessAppBypass` waiver.

### File Explorer context menu

The Windows 11 compact context menu is declared in the manifest:

- `<com:Extension Category="windows.comServer">` has a `com:SurrogateServer`
  that loads `iqleb_shell_ext.dll` for `CLSID_IQLEB_CONVERT_COMMAND`
  (`ThreadingModel="STA"`).
- `<desktop4:Extension Category="windows.fileExplorerContextMenus">` maps
  the same supported extensions as the sparse package.

See [Windows Explorer right-click integration](windows-context-menu.md) for the
menu behavior, toast format, and extension rules.

### Windows versions and processor

The manifest allows `Windows.Desktop` from `10.0.19041.0`, the same `MinVersion` as the sparse package, so it does not limit installation to Windows 11. The compact context menu exists only on Windows 11. `scripts/windows/build-store-msix.ps1` builds x64 only. Another `-Arch` needs `-SkipBuild` and prebuilt binaries.

### Visual assets, PRI, and packing

Staging scales `app-icon.png` (1024×1024) to these assets:

- `StoreLogo`
- `Square44x44Logo` plus `targetsize-{16,24,32,48,256}` and `_altform-unplated`
  variants
- `Square71x71Logo`
- `Square150x150Logo`
- `Wide310x150Logo`
- `Square310x310Logo`

`scripts/windows/build-store-msix.ps1` then finishes the package:

- `makepri.exe` compiles the assets into a single `resources.pri`. The script removes the `<packaging>` node from the temporary `priconfig.xml`, so that all scale and target-size qualifiers stay in one file.
- `makeappx.exe pack` packs with semantic validation, without `/nv`.

Passing `--listing-assets-dir` optionally renders Partner Center submission
art from the same source icon:

- `store-logo-300x300.png` (300×300)
- `box-art-1080x1080.png` (1080×1080)
- `poster-art-720x1080.png` (720×1080)

### Layout check

`build-store-msix.ps1` runs this check before it packs. To run it by hand, verify a staged Store directory before packing with:

```powershell
cargo xtask check-release-layout --layout windows-store --dir <dir>
```

The declared notices and binaries are indexed in
[`docs/legal/README.md`](../legal/README.md#where-the-notices-sit-in-each-deliverable).

## Runtime behavior

- The `app_info` command reports the install kind `microsoft-store`. Either condition is enough:
  - The process runs with a package identity, `AppxManifest.xml` sits beside `iqleb-app.exe`, and `iqleb-sparse.msix` does not.
  - `AppxManifest.xml` sits beside `iqleb-app.exe`, and neither `uninstall.exe` nor a `.msix` file does.
- `cliInstalled` reports `true` because `iqleb.exe` ships beside `iqleb-app.exe` inside the package.
- The About page displays `aboutUpdateStore` and no Check for updates button: "Iqleb never checks for updates. Iqleb’s own code contains no networking. Updates for this copy come through Microsoft Store."
- No other screen offers the update page to this copy. `app_info` omits `updatePageUrl`, and `open_update_page` returns `no-application`.
- Windows manages the context menu. At startup the app does not repair it, and `register-context-menu` and `unregister-context-menu` leave Store packages and `HKCU` untouched.
- Settings and WebView2 user data virtualize under the package's `LocalCache`.
- User files converted in the window, from the Explorer context menu or with the `iqleb.exe` CLI are written directly next to the source files, or to the explicit destination chosen by the user.

## Build, local trial, and WACK runbook

Build and stage the MSIX package with:

```powershell
scripts/windows/build-store-msix.ps1
```

| Output | Default location |
|---|---|
| Staged layout, the `<dir>` of the [layout check](#layout-check) | `target\store-package` (`-StageDir`) |
| `Iqleb_<version>_x64.msix`, the optional `.dev-signed.msix`, `listing-draft.md`, `SHA256SUMS` and the listing art in `assets\` | `dist\store-submission` (`-OutDir`) |

Override the identity fields when building for Partner Center or a specific test identity: pass `-PackageName` and `-Publisher` to this script, or `--package-name` and `--publisher` to `cargo xtask gen-store-package`.

### The signed publisher

`-SignedPublisher` sets `IQLEB_SIGNED_PUBLISHER` during compilation, so that About reports a signed publisher instead of `Not signed`.

- Pass `-SignedPublisher "Iqleb"` only when building the final Partner Center submission package that Microsoft Store will re-sign.
- Omit it on local unsigned or dev-signed builds. The script then clears any ambient `IQLEB_SIGNED_PUBLISHER` during `cargo build`.
- It cannot be combined with `-SkipBuild`.

Pass `-PfxPath` to also write a dev-signed copy of the package, for example with the `dev-cert\iqleb-dev.pfx` that [`new-dev-certificate.ps1`](win11-testing-guide/05-part-3--create-a-local-test-certificate-one-time.md) creates. Without `-PfxPath`, the script removes any stale `.dev-signed.msix`.

### Local trial

`Register` and `Cleanup` remove every package named `AhedJneed.Iqleb` of the current user. The sparse package of an installed Iqleb has the same name, so its Explorer menu is removed too. If you built with another `-PackageName`, pass the same one here.

Exercise the built package locally with:

```powershell
scripts/windows/test-store-msix.ps1 -Mode Register
scripts/windows/test-store-msix.ps1 -Mode Sideload -MsixPath <path>
scripts/windows/test-store-msix.ps1 -Mode Wack -MsixPath <path>
scripts/windows/test-store-msix.ps1 -Mode Cleanup
```

| Mode | What it does | Elevation |
|---|---|---|
| `Register` | Registers the unpacked staged layout directly under Developer Mode. | Standard user (Developer Mode ON) |
| `Sideload` | Runs `Add-AppxPackage -Path <msix>` (with optional `-AllowUnsigned`). Installing a dev-signed `.msix` requires importing the dev certificate into `LocalMachine\TrustedPeople` first from an elevated shell. | Elevated PowerShell required for `LocalMachine` trust / unsigned executable packages |
| `Wack` | Runs the Windows App Certification Kit (`appcert.exe`) against the packed `.msix` and writes `dist\store-submission\wack-report.xml` (`-ReportPath`). | Elevated PowerShell required |
| `Cleanup` | Removes the test package registration and fails if the `iqleb.exe` alias is still there. It leaves an imported dev certificate in place. | Standard user |

## Shell-integration and certification limitations

- Partner Center requires a written justification for `runFullTrust`. Ready-to-paste text and reviewer steps are in the [listing draft](microsoft-store-listing.md#runfulltrust-restricted-capability-justification).
- Iqleb relies on the WebView2 runtime included in Windows 11. It does not bundle or download the runtime (see [WebView2 on Windows](../engineering/releases.md#webview2-on-windows)).
- The Store package writes no `HKCU` shell verbs. Windows package deployment alone installs, updates and uninstalls the Explorer context menu and the `iqleb.exe` alias.
- The context menu keeps the limits described in [Known limitations (v1)](windows-context-menu/4-known-limitations-v1.md) and [`SECURITY.md`](../../SECURITY.md#files-on-network-shares): the `.txt` non-tabular sniff, the fixed Snappy codec for Parquet from `convert-silent`, and network-share file access.
- Add-ons run only on Linux and are not shipped in a release. The Store package contains no add-on downloader or external converters.

## Validation record

The checks ran on the computer below, in a shell without administrator rights (`Administrator = False`):

| Item | Value |
|---|---|
| Windows | Windows 11 build `10.0.26300.0` |
| Windows SDK | `10.0.22621.0` |
| WACK (`appcert.exe`) | `10.0.22621.3233` |
| Developer Mode | On (`AllowDevelopmentWithoutDevLicense = 1`) |

| Check | Result |
|---|---|
| [PE imports](#binaries) (`cargo xtask check-pe-imports`) | PASS |
| [PE security flags](#binaries) | Recorded |
| [Stage, pack and sign](#packaging) (`build-store-msix.ps1 -SkipBuild`) | PASS |
| [Layout](#packaging) (`cargo xtask check-release-layout --layout windows-store`) | PASS |
| [Registration](#registration) (`test-store-msix.ps1 -Mode Register`) | PASS |
| [App launch from the package](#app-launch) | PASS |
| [Cleanup](#registration) (`test-store-msix.ps1 -Mode Cleanup`) | PASS |
| [Sideload](#checks-that-need-elevation) (`test-store-msix.ps1 -Mode Sideload`) | Blocked by elevation |
| [Certification kit](#checks-that-need-elevation) (`test-store-msix.ps1 -Mode Wack`) | Blocked by elevation |
| [Real-app tests](#automated-checks) (`--install-kind microsoft-store`) | PASS |
| [Second build](#second-build), without `-SignedPublisher` | PASS |
| [Unit, interface and smoke checks](#automated-checks) | PASS |
| Linux | Not exercised: Store MSIX packaging is Windows-only, and no Linux build or test ran |

### Not exercised

- Interactive right-click rendering in `explorer.exe`, including the visual placement in the compact menu. COM activation and silent conversion were exercised directly with `iqleb-menu-probe.exe` against the live Windows registration.
- Elevated install, upgrade and uninstall under `WindowsApps`.

### Binaries

`check-pe-imports` found 0 refused imports and 0 delay-loaded imports:

| File | Imports | DLL characteristics |
|---|---|---|
| `iqleb.exe` | 6 | `0x8160`, CUI |
| `iqleb_shell_ext.dll` | 8 | `0x0160` |
| `iqleb-app.exe` | 29 | `0x8160`, GUI |

All three binaries are PE32+ (`0x20B`) with `HIGH_ENTROPY_VA`, `DYNAMIC_BASE` (ASLR) and `NX_COMPAT` (DEP). `GUARD_CF` (`0x4000`) is absent on default Rust MSVC release builds.

### Packaging

- 37 tile PNGs and 3 listing PNGs were staged.
- `makepri.exe` compiled a single `resources.pri` of 5,248 bytes.
- Semantic `makeappx.exe pack` (no `/nv`) exited 0 and wrote `Iqleb_0.1.0.0_x64.msix`, 53,643,551 bytes.
- `signtool sign /fd SHA256` exited 0 and wrote `Iqleb_0.1.0.0_x64.dev-signed.msix`, 53,645,535 bytes.
- `SHA256SUMS` was generated.
- The layout check found all 23 declared files present and non-empty.

### Registration

`Add-AppxPackage -Register` succeeded without elevation under Developer Mode. These checks passed:

- `iqleb.exe --version` printed `iqleb 0.1.0`.
- `convert` turned a CSV into Parquet (2 rows, 23 B to 768 B).
- The pipe `convert - --from csv --to json` reported `standard input -> stdout (2 rows)`.
- COM activation worked (`CoCreateInstance` without `--in-proc`), and all 13 CSV targets matched the format matrix.
- `--invoke json` wrote `sample.json` next to `sample.csv`, byte-identical to the CLI output.

The machine also had an HKCU verb that pointed to an `iqleb-app.exe` in another checkout. `test-store-msix.ps1` leaves such a verb alone and fails only if the verb references `$StageDir`.

`Cleanup` removed `AhedJneed.Iqleb`. `%LOCALAPPDATA%\Microsoft\WindowsApps\iqleb.exe` was absent afterward, and `iqleb-menu-probe.exe` failed with `0x80040154` (class not registered).

### App launch

The app was launched as `shell:AppsFolder\AhedJneed.Iqleb_wb2543s36gr38!Iqleb`:

- `iqleb-app.exe` ran from `target\store-package\iqleb-app.exe` (`MainWindowTitle = Iqleb`, `Responding = True`) with 6 child `msedgewebview2.exe` processes.
- The existing HKCU verb stayed unchanged, so the startup menu repair did nothing.
- `CloseMainWindow()` exited cleanly (`APP_PROCS_AFTER_CLOSE = 0`).

### Checks that need elevation

Both modes were tried without elevation:

- Sideloading the dev-signed `.msix` exited 1 with `0x800B0109` (root certificate not trusted in `LocalMachine`).
- Sideloading the unsigned `.msix` with `-AllowUnsigned` exited 1 with `0x80073D2C` (publisher not in the unsigned namespace `OID.2.25.311729368913984317654407730594956997722=1`).
- `Wack` exited 2 with instructions for an elevated command, because `appcert.exe` `10.0.22621.3233` requires administrator privileges.

The sideload into `C:\Program Files\WindowsApps\` with the certificate in `LocalMachine\TrustedPeople`, and the certification kit, still have to run in an elevated shell.

### Second build

A later `build-store-msix.ps1` run without `-SignedPublisher` wrote these files:

| File | Size in bytes |
|---|---|
| `Iqleb_0.1.0.0_x64.msix` | 53,629,658 |
| `Iqleb_0.1.0.0_x64.dev-signed.msix` | 53,631,652 |
| `listing-draft.md` | 12,327 |
| `SHA256SUMS` | 272 |

These checks passed in the same round:

- `iqleb` unit tests (`commands::app_info`, `commands::update_page`): 21/21
- `AboutPage.test.tsx`: 25/25
- Mutation sweep: 2/2 killed
- Store real-app tests (`launch`, `panels` asserting `updatePageUrl === undefined`, `no-network`): 3/3
- Direct release real-app tests (`launch` with `windows-zip`, `panels`): 2/2
- `Register` and `Cleanup`: alias, stdin pipe, COM probe and byte-identical `--invoke json`

### Automated checks

The real-app tests passed 5/5, with 0 failed and 0 skipped: `launch` (`platform windows, installKind microsoft-store, cliInstalled true`), `panels`, `convert-csv`, `no-network` and `missing-webview2`.

| Check | Result |
|---|---|
| `gen-ipc-contract`, `gen-test-registry` | Exit 0 |
| `locales.mjs missing` | Exit 0 |
| `node --test scripts/e2e/{args,checks}.test.mjs` | 22/22 |
| `pnpm typecheck` | Exit 0 |
| Vitest | 7/7 files (244/244 tests) |
| `xtask` integration tests | 25/25 |
| `store_manifest` | 5/5 |
| `sparse_manifest` | 2/2 |
| `iqleb` lib tests | 34/34 |
| `pnpm build && pnpm gui-smoke` | 1752/1752 checks |

## Implementation

- `xtask/src/store_manifest.rs` generates the manifest and scales the icons with the `image` crate. It shares `pad_version`, `xml_escape` and `item_types_xml` with `xtask/src/sparse_manifest.rs`, so both packages list the same extensions.
- `src-tauri/src/commands/app_info.rs` sets `InstallKind::MicrosoftStore`, from `packaged_menu::is_full_packaged()` or the files beside the executable.
- When `MenuForms::self_packaged()` is `true`, `heal_menu` and the two context-menu commands in `src-tauri/src/shell_common/menu.rs` change nothing.
- `AboutPage` in `src/components/panel/AboutPage.tsx` shows the update text.
- `src-tauri/tauri.conf.json` sets `webviewInstallMode` to `skip`.
