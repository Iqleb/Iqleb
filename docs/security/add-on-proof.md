# Offline proof with add-ons

This page records one run of release builds with add-ons off and on: what was run,
and what was not. An add-on is a separate program that the user installs and Iqleb
starts for a conversion. Add-ons are off by default. The rules that the run checks
are in [`security.md`](security.md#add-on-processes).

Two tests in the repository check the same subject: the
[offline socket guard](offline-socket-guard.md) traces conversions without an add-on,
and `addon-runner/tests/linux_sandbox.rs` tries to get out of the sandbox from inside
an add-on.

## What was run

| | |
|---|---|
| Date | 2026-12-24 |
| System | Ubuntu 24.04.5, x86-64, kernel 6.18.44, strace 6.8 |
| Build with the add-on system | SHA-256 `d1848d27c73f788160e41cd02330954578554427934ff5741ce859adc9a6d6ec` |
| Build without it | SHA-256 `f2852407201b47a9ce10b8012a112ce1888c19b013f9bd0d19121f65db7d5efe`. Built from an older commit, before the add-on system was added. The source of the other build includes that commit |
| Build command | `cargo build --offline --release -p iqleb-cli`, each from an empty folder on this system. These are not the files of a published release |
| Add-on | The fake add-on in `cli/tests/fake_addon/`. No real add-on exists |

## Add-ons off: the same results

Both programs converted 244 files of this repository with 95 extensions to every
output their format lists: 2,150 conversions.

| Result in both programs | Conversions |
|---|---|
| Succeeded, with equal bytes | 1,434 |
| Refused, with the same status and the same words | 716 |

The output of `iqleb formats --json` is equal too, except for the key `addonRoutes`,
which only the build with the add-on system prints.

## What the kernel was asked for

`strace -f` recorded each conversion. The add-on was installed and enabled first. For
the rows with "off", `iqleb addons off` followed. The last column lists the files of
Iqleb's data folder, where add-ons are installed, that the conversion used.

The fake add-on does not decode HEIC: it hands over a prepared PNG. The HEIC row with
add-ons on shows how Iqleb starts an add-on, not that Iqleb can convert HEIC. The HEIC row
with add-ons off shows that no add-on is started.

| Conversion | Network calls | Programs started | Files used in the data folder |
|---|---|---|---|
| CSV to JSON, add-ons off | none | Iqleb | none |
| HEIC to PNG, add-ons off: refused | none | Iqleb | `addons.lock.json`, Iqleb's own record of the switch. No file of the add-on |
| CSV to JSON, add-ons on | none | Iqleb | none |
| HEIC to PNG, add-ons on | the seven calls below | Iqleb and the add-on | the record and the add-on's files |

The seven calls are:

- Two calls that each create a pair of local sockets between Iqleb and the new process.
- One message sent and two receive calls on these sockets.
- Two attempts of the new process to open a socket, one `AF_UNIX` and one `AF_INET`.
  Both must fail before the add-on may start. Both failed with `ENOSYS`.

The build with the add-on system links the socket functions of the C library for
these calls. The build without it links none. For a Linux build with the add-on
system, an inspection of the program's imports is therefore not a proof by itself:
the trace is.

## Demo

[`demo.sh`](../../cli/tests/fake_addon/demo.sh) installs the fake add-on in a
temporary folder, enables it, converts one file and shows three bad add-ons refused.
It needs Linux on x86-64 with kernel 6.2 or later, and `rustc`:

```sh
cargo build --release -p iqleb-cli
cli/tests/fake_addon/demo.sh target/release/iqleb
```

## Release-mode tests

The tests also ran against release builds of the same source:

| Command | Result |
|---|---|
| `cargo test --release -p iqleb-addon-runner`: the runner, and the escape suite from inside the sandbox | 76 passed. One is reported as ignored: it is the helper process of `an_addon_dies_with_iqleb`, which starts it and kills it |
| `cargo test --release -p iqleb-cli --test integration offline_socket` | 10 passed, one for each format family |
| `cargo test --release -p iqleb-cli --test integration addon` | 47 passed |

The test `an_addon_and_its_program_share_the_memory_of_the_job` checks that an
add-on and its program share one memory limit, and the limit held:

- Beside an add-on that kept 100 MiB, a program got 93 blocks of 1 MiB. Without
  that, it got 192.
- Each block costs a page more than 1 MiB, so 100 MiB are 99.6 blocks. The test
  requires a difference of at least 99 blocks.

## Not exercised

- Systems other than Linux. Add-ons are refused on them, and nothing was run on them.
- 64-bit ARM, where add-ons are refused.
- Any package or installer, such as a `.deb`, an AppImage, a Flatpak or a Snap. Iqleb plans only a `.deb` for Linux.
- The desktop app, which has no add-on support.
- A real add-on or a real program behind one.
