# Getting the binaries

This page lists the Linux files of a release, the systems they are checked on, and how to build the `.deb` yourself. Download them from the [releases page](https://github.com/Iqleb/Iqleb/releases).

| File | What it is |
|---|---|
| `Iqleb_<version>_amd64.deb` | The desktop app (`/usr/bin/iqleb-app`) and the `iqleb` command line (`/usr/bin/iqleb`) with its man pages and its bash, zsh and fish completions. Install it with `apt install ./Iqleb_*.deb`, or with a double-click in a file manager that handles `.deb` files. The name starts with a capital `I`, because Tauri names bundles after `productName`. |
| `iqleb-cli-x64.tar.gz` | The standalone `iqleb` binary with `LICENSE` and `THIRD-PARTY-NOTICES.md`, for using `iqleb convert` from a script or terminal without the desktop app. |

Both files are for 64-bit x86 (x86-64) only. Iqleb is not packaged as an AppImage or an `.rpm`.

## How the release job builds them

The `linux` job of `.github/workflows/release.yml` builds both files beside the `windows` job and needs no certificate. The `publish` job then lists them in one `SHA256SUMS` manifest with the Windows files; see [Releases](../../engineering/releases.md).

- The job runs on Ubuntu 24.04, not on `ubuntu-latest`, because a binary needs at least the glibc of the system that linked it. A binary built on Ubuntu 26.04 does not start on Ubuntu 24.04 or Debian.
- libbz2 and liblzma are compiled in, because Fedora has no `libbz2.so.1.0`.
- Before the job uploads anything, `node scripts/linux/build-deb.mjs --check dist/release` installs, uses and removes the `.deb` on Ubuntu 24.04 and 26.04 and Debian 12 and 13. It also starts the command line of the tarball on these systems and on Fedora.

## Building the .deb yourself

`node scripts/linux/build-deb.mjs` builds the same `.deb` in Docker with one command, on Linux or on Windows with Docker Desktop. It writes the package with a `SHA256SUMS` to `target/linux/`, and checks it:

1. It checks the package's layout, desktop entry and control fields.
2. It installs the package in Ubuntu 24.04 and 26.04 and Debian 12 and 13 with no network.

`node scripts/linux/e2e-deb.mjs --deb <file>` then runs the real-app scenarios against the installed package.

See [Building the .deb locally](../../engineering/releases/local-builds.md#building-the-deb-locally) and [Real-app tests](../../engineering/real-app-tests.md#running-it-on-linux-against-the-installed-deb).
