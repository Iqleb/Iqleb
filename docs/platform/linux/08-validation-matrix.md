# Validation matrix

This page records on which Linux environments the `.deb` and the command-line tarball have been tested. A cell is `untested` unless it cites a dated observation or is not applicable. No cell describes a file downloaded from a release.

| Environment | `.deb` | CLI tarball + `install.sh` |
|---|---|---|
| Nautilus / GNOME | untested | untested |
| Nemo (Cinnamon) / Caja (MATE) | untested | untested |
| Dolphin / KDE | untested | untested |
| Thunar / XFCE | untested | untested |
| Clean Ubuntu/Debian VM, no desktop actions | 2026-12-06, `scripts/linux/build-deb.mjs`: in `ubuntu:24.04` and `debian:12` containers with `--network none`, `apt-get install`, `iqleb --version`, CSV to Parquet read back with `iqleb inspect`, `man iqleb` and `apt-get remove` leaving no file all passed (also verified 2026-08-15 in `ubuntu:24.04`); a VM install untested | untested |
| Xvfb and openbox in Docker (`ubuntu:24.04`, `--network none`) | 2026-12-06, `scripts/linux/e2e-deb.mjs`: the installed `/usr/bin/iqleb-app` passed all eight real-app scenarios over WebKitWebDriver (`e2e: 8 passed, 0 failed, 0 skipped of 8 scenarios (webdriver, linux)`); not a desktop session | not applicable |
| Ubuntu 24.04 and 26.04, Debian 12 and 13, Fedora 45 (tarball only), containers with `--network none` | 2026-12-31, `scripts/linux/build-deb.mjs --check` on a release build made on Ubuntu 24.04: install, convert, read back, `man iqleb` and removal passed on all four | 2026-12-31, the same command: `iqleb` started, converted and read back on all five; `install.sh` untested |
| KDE Frameworks 6 of Debian 13, without Dolphin itself | not applicable | 2026-12-31: `KFileItemActions`, the library Dolphin takes its menu from, listed the generated "Convert with Iqleb" entries for a CSV, a PNG and a WAV |
| Non-Ubuntu distro | untested | untested |

The [`smoke-test.sh`](../../../scripts/linux/smoke-test.sh) run is recorded under [Known limitations](07-known-limitations-v1.md#last-recorded-run). None of the recorded results comes from a real file manager.

## Library and symbol check

The binaries are linked on Ubuntu 24.04 and have to start on Debian 12, which has no GLIBC_2.39. The build scripts of the two amd64 GNU/Linux binaries therefore redirect the optional `pidfd_spawnp` and `pidfd_getpid` references to unresolved weak symbols, so that linking does not request GLIBC_2.39. These binaries use Rust's fallback for starting child processes on all supported distributions.

The offline install check runs `ldd -r` on both executables and fails on missing versions, missing libraries and unresolved required symbols.
