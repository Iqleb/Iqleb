# Installing

This page describes how to install the `iqleb` command line and the "Convert with Iqleb" menu entries on Linux, and how to remove the entries.

Download the `.deb` or the tarball from the [releases page](https://github.com/Iqleb/Iqleb/releases).

The menu entries are neither in the `.deb` nor in the tarball. Adding them needs a clone of this repository and `cargo` (from [rustup](https://rustup.rs)).

## Install the menu entries

The menu entries all run `iqleb`, so that binary has to be on your `$PATH` first.

- With the `.deb`, `apt install ./Iqleb_*.deb` puts `iqleb` on `$PATH` at `/usr/bin/iqleb`, beside the desktop app (`iqleb-app`). Go straight to `install.sh`:

  ```sh
  cd scripts/linux
  ./install.sh
  ```

- Without the `.deb`, use the command-line tarball, or [build from source](../../../README.md#install) and go straight to `install.sh`:

  ```sh
  mkdir -p ~/.local/bin
  tar -xzf iqleb-cli-x64.tar.gz -C ~/.local/bin iqleb   # the tarball is flat; no --strip-components
  command -v iqleb                                      # confirm it's on $PATH before continuing

  cd scripts/linux
  ./install.sh
  ```

From a checkout, `install.sh` first generates the menu entries with `cargo xtask gen-linux-actions`. A first build may take a few minutes.

`install.sh` detects which of Nautilus, Nemo, Caja, Dolphin and Thunar are present and installs only for those. You can run it again safely; a new run also removes the Nautilus, Nemo, Caja and Dolphin entries that an update dropped. If the menu does not show up, reopen the file manager or log out and in again.

`install.sh` does not look for elementary Files. It writes the Nautilus scripts only when the `nautilus` command or the `nautilus` data folder exists.

### Thunar

`${XDG_CONFIG_HOME:-~/.config}/Thunar/uca.xml` holds every custom action of a user, not only those of Iqleb.

- When the file does not exist, `install.sh` creates it. The new file starts with the actions of the system-wide `Thunar/uca.xml`, such as "Open Terminal Here", which Thunar no longer reads once the user has a file.
- When the file exists, `install.sh` leaves it untouched and prints instructions for pasting the `<action>` blocks in by hand. A blind XML merge could damage the user's own actions.

### Folders

`install.sh` and `uninstall.sh` honor `XDG_DATA_HOME` and `XDG_CONFIG_HOME`, and fall back to `~/.local/share` and `~/.config` when they are unset or empty.

Flatpak Nautilus always reads `~/.local/share/nautilus/scripts`. When `XDG_DATA_HOME` points elsewhere, `install.sh` writes the Nautilus scripts to both folders, and `uninstall.sh` removes them from both.

## Remove the menu entries

```sh
cd scripts/linux
./uninstall.sh    # removes the Nautilus, Nemo and Caja scripts and the Dolphin service menus;
                   # says so when uca.xml still holds Iqleb's actions
```

`uninstall.sh` never changes `uca.xml`. Remove the actions named "Convert with Iqleb" in Thunar under Edit > Configure Custom Actions.

Removing the `.deb` with `apt remove iqleb` does not remove the menu entries, which fail once `iqleb` is gone. Run `uninstall.sh` as well.
