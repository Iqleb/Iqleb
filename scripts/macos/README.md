# macOS Finder Quick Action

These scripts install "Convert with Iqleb" as an Automator Finder Quick Action
from a repository checkout. The released app carries the Quick Action and
installs it itself.

```sh
./install.sh     # generate and install into ~/Library/Services
./uninstall.sh   # remove from ~/Library/Services
```

[`docs/platform/macos.md`](../../docs/platform/macos.md) describes the
architecture, the offline guarantees, signing, notarization and packaging, and the
manual macOS verification checklist.

## Generated workflow

`Convert with Iqleb.workflow/` is not tracked in Git. `cargo xtask
gen-macos-actions` generates it from `iqleb_formats`: `Info.plist`,
`document.wflow`, `Resources/formats.tsv`, and a copy of `iqleb-quick-action.sh`.

`install.sh` takes the bundle from one of these places:

- In a checkout, it runs the generator first, which needs `cargo`, and installs
  the result.
- In a copy of this folder that is not inside a checkout, it installs the
  `Convert with Iqleb.workflow/` already there and fails if there is none.
- With `--workflow-dir <dir>`, it installs the bundle folder `<dir>` and does not
  run the generator.
