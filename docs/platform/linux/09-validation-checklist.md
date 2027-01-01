# Validation checklist

This page lists the manual checks of the Linux files of a release. Run them once a release has files, and fill in the [results template](10-results-template.md).

Two scripts stand in for step 3 without a VM. They do not replace a real desktop session:

- `node scripts/linux/build-deb.mjs` installs, uses and removes the `.deb` in Ubuntu 24.04 and 26.04 and Debian 12 and 13.
- `node scripts/linux/e2e-deb.mjs --deb <file>` drives the installed app under Xvfb ([Real-app tests](../../engineering/real-app-tests.md#running-it-on-linux-against-the-installed-deb)).

## Steps

1. In a checkout of this repository at the release's tag, create an empty directory and `cd` into it. Run `gh release download <tag>` there. The `cargo xtask` commands of step 2 work only inside a checkout.
2. Check the files against the same expected set that the release job checks:
   - `sha256sum -c SHA256SUMS`
   - `cargo xtask verify-checksums --dir . $(cargo xtask sbom-files | sed 's/^/--expect /') --expect 'Iqleb_*_x64-setup.exe' --expect iqleb-windows-x64.zip --expect iqleb-cli-x64.exe --expect LICENSE --expect THIRD-PARTY-NOTICES.md --expect '*.deb' --expect iqleb-cli-x64.tar.gz --expect 'Iqleb_*_universal.dmg' --expect iqleb-cli-macos-universal.tar.gz --expect iqleb-changes.md --expect iqleb-release-manifest.json`

   For a release without macOS files, leave out the two macOS names and replace `cargo xtask sbom-files` with `(cargo xtask sbom-files --job windows; cargo xtask sbom-files --job linux)`.
3. In a clean Ubuntu or Debian VM, run `apt install ./Iqleb_*.deb`, launch `iqleb-app`, and run `iqleb convert` on a CSV. Then run `apt remove iqleb` and confirm that `/usr/bin/iqleb` and `/usr/bin/iqleb-app` are gone.
4. Repeat step 3 on a Debian-based distribution other than Ubuntu.
5. Extract the command-line tarball onto `$PATH`, then, from the root of the checkout, run `scripts/linux/install.sh` and `scripts/linux/uninstall.sh`. Confirm that the second removes what the first added. Thunar's `uca.xml` is the exception: `uninstall.sh` leaves it unchanged and says that it still holds Iqleb's actions.
6. Run the smoke test, which generates the actions first:
   - Run `cargo build -p iqleb-cli` and `IQLEB_BIN=target/debug/iqleb scripts/linux/smoke-test.sh`. It must exit 0 with `0 failed`.
   - Expect `skip` lines for the 11 targets per file manager with no offline fixture (seven video and four font) and for the four beta Thunar archive actions (offered only on `.cab` and `.iso`). [Known limitations](07-known-limitations-v1.md#skipped-actions) lists them.
   - Confirm the Dolphin `.csv` count with `grep -l 'MimeType=.*text/csv' scripts/linux/kde/*.desktop | wc -l`. It prints 14: twelve stable entries and the beta Markdown and PDF.
7. On each desktop (Nautilus, Nemo or Caja; Dolphin; Thunar), right-click a `.csv` and a `.png` and convert. Compare the offered entries and the `notify-send` popup with [Known limitations](07-known-limitations-v1.md#not-tested-yet).
8. On a real GNOME (Wayland and X11), KDE and XFCE session, confirm that:
   - the applications menu shows Iqleb with its icon and the `Comment` in the session language;
   - opening a `.csv` with Iqleb from the file manager (Open With) starts the app with that file;
   - Show in folder opens the file manager on the output folder;
   - the native Open and folder dialogs, drag and drop from the file manager, and notifications work.
