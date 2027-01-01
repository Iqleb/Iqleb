# Known limitations (v1)

This page lists the known limits of the Linux packages and the file-manager integration, and what has and has not been tested.

## Menu entries

- Scripts in GNOME Files: it is not verified that current GNOME Files still lists Scripts. The mechanism is present in Nemo (Cinnamon on Linux Mint), Caja (MATE), elementary Files and older Nautilus, and reports differ on recent GNOME releases. Where `install.sh` finds Nautilus, it installs into `${XDG_DATA_HOME:-~/.local/share}/nautilus/scripts/` either way; if Scripts is gone, the only cost is an unused directory. A `nautilus-python` extension would then be needed.
- Dolphin's menu is narrower than those of Nautilus and Thunar. JSON Lines and Parquet have no registered MIME type, and `text/plain` is excluded so that `.csv` and `.json` are not offered conversions that the engine refuses. See [Where Dolphin differs from the extensions](04-registered-extensions-and-their-targets.md#where-dolphin-differs-from-the-extensions).
- The Thunar merge is manual when `uca.xml` exists. `install.sh` does not edit an existing file, including one that it wrote itself; see [Installing](03-installing.md#thunar). After an update, replace the Iqleb `<action>` blocks with those of the new fragment by hand. Until then Thunar keeps the old actions.
- There is no MicroDVD target, because a file-manager action cannot ask for the `--frame-rate` that MicroDVD output requires.
- No confirmation appears without `notify-send`. GNOME, KDE and XFCE have it by default; a minimal window manager without a notification daemon shows no popup, and the conversion itself is unaffected.
- No package installs the menu entries. The `.deb` has the `iqleb` binary that they call, but `install.sh` is a separate, manual step.

## Release job

`release.yml` has run on GitHub Actions only as a dry run from a branch, on 2026-12-05 and on 2026-12-25. The Linux job built, packaged and checksummed in both, and no tag-only step ran. See [Actions status](../../ci.md#current-actions-status).

The `publish` job has not run on Actions. It merges the builds into one `SHA256SUMS` and, on a `v*` tag, creates the release.

The build, package and checksum steps were also rehearsed from start to end on 2026-08-15 in a fresh `ubuntu:24.04` Docker container. The rehearsal followed the `linux` job step by step:

1. The apt list of `setup-rust`.
2. `pnpm install --frozen-lockfile` and `pnpm build`.
3. `cargo auditable build --release --locked -p iqleb-cli`.
4. The `.deb` bundling.
5. `cargo xtask sha256sums` and `cargo xtask verify-checksums`.

`apt install ./Iqleb_0.1.0_amd64.deb` installed cleanly, and `iqleb convert data.csv --to parquet` produced a correct Parquet file through the installed binary.

## Testing status

The commands of the actions are tested mechanically. The menus have not been tried in a real Nautilus, Dolphin or Thunar.

### The smoke test

[`scripts/linux/smoke-test.sh`](../../../scripts/linux/smoke-test.sh) runs each generated action the way its own file manager would, against a built `iqleb` and a fixture whose path contains spaces, and checks that the expected output appears:

```sh
cargo build -p iqleb-cli
IQLEB_BIN=target/debug/iqleb ./scripts/linux/smoke-test.sh
```

- Nautilus scripts are executed directly, so the shebang picks the interpreter. A script that is not executable fails, because Nautilus lists only executable scripts.
- The `Exec=` line of a Dolphin menu is first put through desktop-entry string unescaping. `desktop-file-validate` also checks every menu; this check is skipped with a message when the tool is absent.
- The `<command>` of a Thunar action is first put through an XML parser.
- The number of skipped files is checked under dash with file names that contain backslashes.

Debian and Ubuntu use dash as `sh`. Treat a green run on a platform where `sh` is bash as no evidence at all.

#### Fixtures

Each action gets a fixture from its target's format family that is never in the target's own format:

| Action | Fixture |
|---|---|
| "to TSV" | CSV |
| "to Markdown" | DOCX |
| "to PNG" | GIF |
| "to PDF" | PNG |
| "to AIFF" | WAV |
| "to ASS" | SRT |
| "to KML" | GeoJSON |
| "to 7Z" | ZIP |
| "to ZIP" | TAR |
| "to STL" | OBJ |
| "to OBJ", "to PLY" | STL |

A beta Dolphin menu or Thunar action (`-beta`) is offered only for inputs whose route is beta, so it gets one of those inputs instead:

| Beta action | Fixture |
|---|---|
| The tabular targets | GeoJSON |
| "to Word (DOCX)", "to Markdown", "to plain text", "to HTML" | reStructuredText |
| "to PNG (beta)" | SVG |
| "to JPEG (beta)" | PPTX |
| The other image targets | PSD |
| "to PDF (beta)" | CSV |
| "to EPUB (beta)" | PDF |
| "to WAV (beta)", "to AIFF (beta)" | FLAC |

A Thunar action whose `<patterns>` do not list its source fails, so a fixture that the action would never be offered on cannot pass.

Every fixture is made offline:

- `printf` makes the text fixtures and the SVG.
- `python3` (`wave`, `zipfile`, `tarfile`, `zlib`, `struct`) makes the PNG, WAV, ZIP, TAR and PSD.
- The `iqleb` under test makes the DOCX, GIF, AIFF, FLAC, VTT, GPX, PDF and PPTX.

#### Skipped actions

The run prints every skip:

- The seven video targets (3G2, 3GP, M4V, MKV, MOV, MP4, WebM) and the four font targets (OpenType, TrueType, WOFF, WOFF2) are skipped in each of the three file managers, because the script cannot make a source file for them offline.
- The four beta Thunar archive actions (ZIP, TAR, TAR.GZ and 7Z) are offered only on `.cab` and `.iso`, which it cannot make either.

A target that `cargo xtask gen-linux-actions` adds without a mapping in `run_case` fails the run instead of being skipped.

#### Last recorded run

| Item | Value |
|---|---|
| Date | 2026-11-24 |
| System | Ubuntu 24.04.5, where `/bin/sh` is `dash` |
| Build | Debug |
| `desktop-file-validate` | 0.27 |
| Result | 336 passed, 0 failed, 37 skipped, exit 0; 93 of the passes are the service menus passing `desktop-file-validate` |
| Generated set | 75 Nautilus scripts, 93 Dolphin service menus and 111 Thunar actions |

### Not tested yet

These checks need a person at a real desktop:

- On a GNOME, Nemo, Caja or elementary desktop, run `install.sh` and right-click a `.csv`. The Scripts submenu shows all 75 entries, and the `notify-send` popup appears. "Convert to PNG" on a `.png` reports it skipped, and "Convert to PDF" on a `.png` writes the `.pdf` beside it. On GNOME this also settles whether Files still supports Scripts.
- On a Plasma desktop with Dolphin, run `install.sh`. The `Convert with Iqleb` submenu appears with the entries below, and does not appear at all for `.parquet`, `.jsonl` or `.txt`.
- On an XFCE desktop with Thunar, run `install.sh` with and without an existing `uca.xml`. The submenu grouping renders with the entries below.
- The `.deb` installs and launches cleanly with `apt install ./Iqleb_*.deb`.
- `uninstall.sh` removes the scripts and service menus that `install.sh` added, and names the `uca.xml` that still holds Iqleb's actions.
- The applications menu, Open With from a file manager, Wayland and the native dialogs work (step 8 of the [validation checklist](09-validation-checklist.md)).

| File | Dolphin entries | Thunar entries |
|---|---|---|
| `.csv` | 14: twelve stable, "to Markdown (beta)" and "to PDF (beta)"; no "to CSV" | The same 14 |
| `.png` | 11, one of them "to PDF"; no "to PNG" | The same 11 |
| `.parquet` | None | 13; no "to Parquet" |

On Actions, a tag push that produces the Linux files and one merged `SHA256SUMS` is also not tested yet.

### Tested in containers

- 2026-08-15: in the Docker rehearsal [above](#release-job), the `.deb` installed cleanly and the `iqleb` command line it puts on `$PATH` ran a real conversion correctly. The container had no display server, so the desktop app was not launched.
- 2026-12-06: in an `ubuntu:24.04` container with `--network none`, the installed `/usr/bin/iqleb-app` passed all eight real-app scenarios over WebKitWebDriver (`scripts/linux/e2e-deb.mjs`). Xvfb with openbox is not a desktop session.
- 2026-12-06: `scripts/linux/build-deb.mjs` installed, used and removed the package in `ubuntu:24.04` and `debian:12` with no file left behind.

The [validation matrix](08-validation-matrix.md) has the results by environment, including the runs of 2026-12-31 on Ubuntu 26.04, Debian 13 and Fedora 45.

## Implementation

- `convert_script` in `xtask/src/linux_actions.rs` writes the shell command of the Dolphin and Thunar actions. It captures the exit code of `iqleb convert` and exits with it; `notify-send` is best-effort and never overrides it.
- The only `%` in the `Exec` of a service menu is the trailing `%F`, because `%s` is not a desktop-entry field code. The skipped lines are therefore counted with `grep -c` on a temporary file, not with `echo`, which interprets backslash escapes in dash.
- How KDE's own parser treats an unknown field code is derived from the specification, not observed in a KDE session.
