# macOS Finder Quick Action

"Convert with Iqleb" is a Quick Action in the right-click menu of Finder. It converts the selected files offline with the local `iqleb` command-line tool. The released app carries both and installs the menu itself. You can also [install the menu from a checkout](#generate-install-and-uninstall-from-a-checkout). The app needs macOS 13 or later, on Apple silicon or Intel.

## Installed by the app

At each start the app installs `~/Library/Services/Convert with Iqleb.workflow` or brings it up to date. The switch in Settings is on by default; switching it off removes the menu.

- Closing the window leaves the app running. After an update or a move of the app, quit it and open it again: that start brings the menu up to date.
- The app rewrites or removes only a menu that holds `iqleb-cli-path`. A menu installed by `scripts/macos/install.sh` or by hand stays as it is.
- An app running from a read-only volume, such as the disk image, or translocated by macOS installs nothing. Quit it, move it to Applications and open it from there.
- macOS runs no uninstaller. Switch the menu off before moving Iqleb to the Trash, or delete `~/Library/Services/Convert with Iqleb.workflow` afterward. A menu left behind says that Iqleb was moved or deleted.

The states and commands behind the switch are in [Finder menu](../architecture/desktop-ipc/app-history-and-files.md#finder-menu).

### When the menu is missing in Finder

Right-click a file, choose **Quick Actions > Customize...** and tick **Convert with Iqleb**. The same switch is in **System Settings > Privacy & Security > Extensions > Finder**, or **System Settings > General > Login Items & Extensions > Finder** on newer macOS releases.

Recent macOS versions can keep a Quick Action that a program copied switched off, so Finder does not list it under **Quick Actions**:

- When the app adds a menu that was not there, at its first start or when the switch is turned on again, it also switches the menu on in Finder.
- When the app updates a menu, it does not, so a menu unticked in Finder stays off.
- `scripts/macos/install.sh` does not switch the menu on.

### Files in the app

```text
Iqleb.app/Contents/
  MacOS/iqleb                              the command-line tool, universal
  Resources/Convert with Iqleb.workflow/   the generated Quick Action
```

The app copies the workflow and writes `Contents/Resources/iqleb-cli-path` into the copy: one line, the absolute path of the tool inside the app.

`release.yml` adds both with the overlay `src-tauri/macos/bundle.conf.json` ([macOS signing](../engineering/releases/macos-signing.md)). A plain `tauri build` does not read it, so such an app holds neither and installs no menu.

## Selection, unsupported files and errors

Each output is written beside its input file. Each selected file runs on its own, so one failure does not stop the rest of the batch. A plain success shows a notification. Failures, skipped files and unsupported files show an alert.

| Selection or event | What happens |
|---|---|
| Supported files with a common target | A picker asks for the target format |
| Supported and unsupported files together | The supported files are converted, and the alert says how many unsupported files were skipped |
| Only unsupported files | An alert; exits `0` without running `iqleb` |
| Files without a common target, for example `.csv` and `.ttf` | An alert says that the files cannot all be converted to the same format; exits `0` |
| A folder | Unsupported, except an `.rtfd` document, which is a folder that Finder shows as one file. The alert names the next step: the app's **Open a folder** |
| A HEIC or HEIF photo | Unsupported. The alert names the next step: export it as JPEG from Preview |
| The output already exists | It is never overwritten. When nothing was converted for that reason, an alert says to move or rename the existing output; otherwise an alert counts the skipped files |
| Cancel in the picker | Exits `0` without running `iqleb` |
| A file fails | The alert counts the failures and gives the messages of the first five. The other files are still converted, and the script exits `1`. The workflow treats that as success, so Automator adds no second dialog |

- Extensions: the longest matching suffix in `formats.tsv` counts, in any letter case, so compound and compressed extensions such as `data.csv.gz` and `archive.tar.gz` resolve.
- Plain text (`.txt`) is offered Word and Markdown as well as the table and data targets, as in the Windows menu.
- Beta routes: when the route of any selected supported file is at beta maturity, the picker adds ` (beta)` to the label of that target. The script passes the plain token to `--to`.

## How the script finds the command-line tool

The script looks for `iqleb` only on this Mac, in this order:

1. `$IQLEB_CLI`, when it is set and executable
2. The path in `iqleb-cli-path` beside the script, which the app writes
3. `iqleb` on `PATH`
4. `/usr/local/bin/iqleb`
5. `/opt/homebrew/bin/iqleb`
6. `/Applications/Iqleb.app/Contents/MacOS/iqleb`
7. `$HOME/Applications/Iqleb.app/Contents/MacOS/iqleb`

When none is there, a menu with `iqleb-cli-path` says that Iqleb was moved or deleted, and to quit Iqleb and open it again to repair the menu, or to delete it. A menu without that file says to install `Iqleb.app` in `/Applications` or to put `iqleb` on `PATH`, `/usr/local/bin` or `/opt/homebrew/bin`.

## Generate, install and uninstall from a checkout

These commands are for work on the menu from a repository checkout. The released app needs none of them.

```sh
cargo xtask gen-macos-actions
scripts/macos/install.sh
scripts/macos/uninstall.sh
```

`install.sh` does the following:

- It runs `cargo xtask gen-macos-actions` when it is invoked from a checkout without `--workflow-dir`.
- It prints a warning, and continues, when `iqleb` is not installed yet.
- It replaces `~/Library/Services/Convert with Iqleb.workflow`, also one the app installed. The app then leaves the menu alone.
- It makes `iqleb-quick-action.sh` executable.
- It refreshes the services cache with `/System/Library/CoreServices/pbs -update` when that program is present.

`uninstall.sh` removes either kind of menu. While the switch in Settings is on, the app installs its own again at the next start.

| Command | Options |
|---|---|
| `cargo xtask gen-macos-actions` | `[--out-dir <dir>]` (default: `scripts/macos`) |
| `scripts/macos/install.sh` | `[--services-dir <dir>] [--workflow-dir <dir>]` |
| `scripts/macos/uninstall.sh` | `[--services-dir <dir>]` |

## The workflow bundle

`cargo xtask gen-macos-actions` generates the bundle from `iqleb_formats`:

```text
Convert with Iqleb.workflow/
  Contents/
    Info.plist
    document.wflow
    Resources/
      formats.tsv
      iqleb-quick-action.sh
```

| File | Purpose |
|---|---|
| `Info.plist` | Registers the `NSServices` entry **Convert with Iqleb** for Finder (`com.apple.finder`), accepting `public.item` selections |
| `document.wflow` | Configures an Automator `servicesMenu` Quick Action that runs `Resources/iqleb-quick-action.sh` through `/bin/bash`, with the selected paths passed as arguments (`inputMethod = 1`) |
| `Resources/formats.tsv` | Lists each input extension with its allowed target tokens, menu labels, maturity (`stable` or `beta`) and canonical target rank |
| `Resources/iqleb-quick-action.sh` | Shows the picker and runs the conversions |

`formats.tsv` is never edited by hand. It covers:

- every supported shell input extension
- the compound extensions `fb2.zip`, `tar.gz`, `tar.zst`, `tar.zstd`, `tar.xz` and `tar.bz2`
- compressed text wrappers, for example `csv.gz`

The target `microdvd` and same-format conversions are omitted.

`iqleb-quick-action.sh`:

- works with Bash 3.2 and BSD `awk`
- makes no network calls
- passes all user prompts and file names to `osascript` through `on run argv`, and never puts a path into AppleScript source
- runs `iqleb convert --to <target> --skip-existing -- <file>`

## Signing, notarization and packaging

The `macos` job of `release.yml` generates the workflow with `cargo xtask gen-macos-actions`, signs the command-line tool, and puts both into `Iqleb.app` before Tauri signs and notarizes the app ([macOS signing](../engineering/releases/macos-signing.md)).

## Manual macOS verification checklist

Automated tests in `xtask` run on Linux. They check:

- the structure of the XML and plist files
- that `formats.tsv` matches the format registry
- install, reinstall and uninstall round trips
- the behavior of `iqleb-quick-action.sh` with a stubbed `osascript` and a stubbed `iqleb`

For a manual smoke run on Linux, `IQLEB_CLI` can point at a built `iqleb`. Real macOS behavior must be checked on a Mac.

### With the scripts of a checkout

1. Run `scripts/macos/install.sh`, confirm `~/Library/Services/Convert with Iqleb.workflow` opens cleanly in Automator with **Run Shell Script** (`Pass input: as arguments`, `/bin/bash`).
2. Confirm **Convert with Iqleb** appears in **System Settings > Privacy & Security > Extensions > Finder** and, once ticked under **Quick Actions > Customize...** if it is not there yet, in Finder's **Quick Actions** submenu.
3. Convert a single file (`.csv` -> `JSON`), verifying the `osascript` target picker, output file creation, and completion notification.
4. Multi-select files with spaces, quotes, Arabic/CJK/emoji names, and a leading dash (`-weird.csv`), verifying all convert verbatim.
5. Verify a mixed supported + unsupported selection skips the unsupported item and converts the rest.
6. Verify a disjoint selection (`.csv` + `.ttf`) and an unsupported-only selection show clear alerts and leave files untouched.
7. Verify Cancel in the picker exits cleanly with no output written.
8. Verify a beta target shows `(beta)` in the picker and produces output cleanly.
9. Run `scripts/macos/uninstall.sh`, confirm the Quick Action disappears from Finder, and verify re-running `uninstall.sh` is a clean no-op.

### With the app from a release `.dmg`

1. Open the app from the disk image and confirm it installs no menu.
2. Quit Iqleb, copy it to Applications, open it from there on a Mac that never had the menu, and, ticking nothing, confirm right-clicking a `.csv` offers **Quick Actions > Convert with Iqleb**. Convert the `.csv` and a TextEdit `.rtfd` with it; convert the `.csv` again and read the alert. `defaults export pbs - | plutil -p -` shows the three modes of its entry as `true` and the entries of other services as before.
3. Move the app to another folder, use the menu (it says Iqleb was moved), quit Iqleb, open it from the new folder, and use the menu again.
4. Switch the menu off in Settings and confirm it disappears from Finder; switch it on again and confirm Finder offers it.
5. Untick the menu under **Quick Actions > Customize...**, quit Iqleb, move it, open it again and confirm the menu stays off.
