# Linux file-manager integration

These scripts add "Convert with Iqleb" to Nautilus, Nemo, Caja, Dolphin and
Thunar. How the integration works, its known limitations and the record of tested
desktops are in [`docs/platform/linux.md`](../../docs/platform/linux.md).

```sh
./install.sh     # add the menu entries for whichever file managers are present
./uninstall.sh   # remove them
IQLEB_BIN=../../target/debug/iqleb ./smoke-test.sh   # run every action's command against a real iqleb and fixture files
```

`uninstall.sh` leaves Thunar's `uca.xml` unchanged, because that file can hold
actions of your own. If the file still holds Iqleb's actions, the script names the
entries to remove by hand.

## Generated files

`nautilus/`, `kde/` and `xfce/` are not tracked in Git. Do not edit their files by
hand: `cargo xtask gen-linux-actions` writes them from
`iqleb_formats::allowed_outputs`, the same matrix the Windows registry verbs read.

- `install.sh` and `smoke-test.sh` run the generator first, so both need a
  checkout with `cargo` installed. In a copy of this folder that is not inside a
  checkout, they use the files already there and fail if there are none.
- The generator deletes any file in `nautilus/` and `kde/` that the run did not
  write, so a renamed script or dropped service menu does not stay behind. It
  deletes nothing anywhere else.
- In `xfce/` the generator writes `iqleb-uca-fragment.xml`. It also rewrites
  `src-tauri/linux/iqleb.desktop` and the targets table in
  [Registered extensions and their targets](../../docs/platform/linux/04-registered-extensions-and-their-targets.md).
- A target with both stable and beta inputs gets one unmarked and one `(beta)`
  entry in `kde/` and `xfce/`.

`install.sh` and `uninstall.sh` are written by hand. `install.sh` copies every
script in `nautilus/` and every service menu in `kde/`.
