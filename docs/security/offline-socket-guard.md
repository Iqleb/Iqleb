# Offline socket guard

The offline socket guard is a Linux test that traces conversions of the `iqleb` CLI
and fails when one asks the kernel for a socket. It is the runtime proof of the
offline claim in [`product-boundaries.md`](../architecture/product-boundaries.md),
for the conversions listed below.

## What it does

The test runs one conversion for each format family. For each one it:

1. Builds or copies a small input into a temporary folder.
2. Runs `iqleb convert` under
   `strace -f -qq -e trace=%network -e signal=none -o <log>`.
3. Requires the conversion to succeed, the output file to hold data and the trace
   log to be empty.

`%network` covers `socket`, `socketpair`, `connect`, `bind`, `listen`, `accept`,
`sendto`, `sendmsg`, `recvfrom` and the other network system calls. `-f` follows
threads and child processes.

The test fails when a call is attempted, whether or not it would succeed: strace
records the attempt, including one that returns `ECONNREFUSED` or `EACCES`.

| Family | Conversion | Input |
|---|---|---|
| tabular | CSV to JSON | built by the test |
| image | PNG to JPEG | built by the test |
| document | Markdown to DOCX | built by the test |
| presentation | PPTX to PDF | `core/tests/fixtures/deck-render/decks/small-slide.pptx` |
| audio | WAV to FLAC | built by the test |
| video | MP4 to MKV | `core/tests/fixtures/video/mp4-h264-aac.mp4` |
| subtitle | SRT to WebVTT | `core/tests/fixtures/captions/basic.srt` |
| archive | TAR to ZIP | built by the test |
| font | TTF to WOFF2 | `core/tests/fixtures/fonts/latin.ttf` |
| model | OBJ with its `.mtl` material library to STL | `core/tests/fixtures/models/cube.obj` and `cube.mtl` |

The model conversion covers a route that reads a companion file beside its input.

No route in this table runs another program. The
[helper and packaging contract](../architecture/decisions/document-format-feasibility/4-helper-and-packaging-contract.md)
sets the conditions for a separate helper program for documents. Iqleb has none
enabled, so there is no such process to trace.

## Conversions with an add-on

The table has no add-on route, and the trace of an add-on route is not empty. Before
an add-on starts:

- Iqleb opens two pairs of connected local sockets to the new process. Over one of
  them the new process hands Iqleb an open file descriptor, through which Iqleb
  supervises it.
- The new process tries to open two sockets, to prove that it cannot. Both attempts
  must fail, or the add-on is not started.

While add-ons are off, none of this runs.

What the add-on itself can reach is tested from inside it, by
`nothing_gets_out_of_the_sandbox` in `addon-runner/tests/linux_sandbox.rs`. A
recorded run with add-ons off and on is in [`add-on-proof.md`](add-on-proof.md).

## Rule for AF_UNIX

Every network-class call counts, `AF_UNIX` included. The conversions in the table
have no reason to open any socket. A local socket, for example from a library that
talks to a resolver daemon or a logging service, is therefore a finding, never a pass.
The test has no allowlist: either the cause is fixed, or the test and this page are
changed to allow the call explicitly.

## What it does not cover

- The desktop window and the system web view. They are not the CLI and are not
  traced.
- Routes that the conversions above do not reach. One route per family is exercised:
  for example no video to audio extraction, no deck to image and no route to PDF but
  the one from PPTX. A socket on an unexercised route is not seen.
- A call that a conversion makes only on some inputs or hosts, such as name
  resolution that glibc starts only for certain locale or configuration files.

Name resolution or an `AF_UNIX` socket from an unrelated library is seen when a
traced conversion reaches it, and is a finding, not a pass.

## Run it

```sh
cargo xtask test --test integration -- offline_socket_guard --nocapture
```

The test needs `strace` on `PATH`, `bash`, and permission to `ptrace`:

- On Debian or Ubuntu, run `sudo apt-get install strace`.
- A container that denies `ptrace` needs `--cap-add SYS_PTRACE` or a relaxed seccomp
  profile.

## When strace is unavailable

Before each conversion the test checks strace with a canary: a bash command that
tries to open a TCP connection to port 9 of the local machine (`127.0.0.1`). It is not
part of Iqleb. If strace cannot start or records no socket call, the test fails with
the reason. Without the opt-out below, a host that lacks the prerequisites therefore
never reports a green run that proved nothing.

To skip knowingly on such a host, set `IQLEB_ALLOW_NO_STRACE=1`. Where strace works,
the variable has no effect and the test runs. Only the value `1` counts: `0` or `false`
still fail. When it skips, the test prints
`SKIPPED, NOT A PASS: the offline socket guard did not run` and a reason, and returns
`ok`.

A skipped run is not evidence of anything:

- Cargo hides the output of a passing test, so the notice is visible only with
  `-- --nocapture`.
- [Preflight](../ci/local-preflight.md), the checks run before a pull request, and
  `cargo xtask pr-evidence`, which prints their result for the pull request, cannot
  see the skip, because the test returns `ok`. The preflight option `--allow-skip`
  applies only to the step `other-platform`, not to a test inside `cargo test`.

That is accepted because the default is to fail: the opt-out is a deliberate act, and
the evidence run of a pull request must not set it.

## CI

On Linux, the `rust` job of `.github/workflows/ci.yml` installs strace and then runs
the tests. `IQLEB_ALLOW_NO_STRACE=1` is not set there, so the guard
cannot be skipped by the opt-out. A run of only the affected tests includes the guard
when the [test map](../ci/test-map.md) selects it.
[Current Actions status](../ci.md#current-actions-status) says whether the job runs.

## Why strace

- `strace -e trace=%network` records the attempt using only a system tool, and the
  full preflight (`cargo test --workspace`) runs the test with no extra step and no
  extra crate.
- A seccomp filter needs `unsafe` code and the `libc` crate. Only `addon-runner`
  depends on `libc` directly, so this test does not use a filter.
- `unshare -rn` gives the process an empty network namespace. Sockets can still be
  created, but nothing is reachable, and it does not report an attempt. A conversion
  that tried and fell back would pass.

## Implementation

| File | Role |
|---|---|
| `cli/tests/offline_socket_guard.rs` | The test. It is compiled only on Linux (`#![cfg(target_os = "linux")]`, the repository convention for Linux-only tests) |
| `cli/tests/offline_socket_guard_elsewhere.rs` | Compiled on other hosts instead. Nothing is traced there |
| `core-formats/src/family.rs` | Registers the format families |
| `cli/tests/address_space_arenas.rs` | Another test that uses the same canary and opt-out. It traces memory reservations, not sockets |
| `cli/tests/addon_unavailable.rs` | Another test that uses the same canary and opt-out. It makes the sandbox call of an add-on fail, and does not trace sockets |

Each test prints the skip notice with its own name in parentheses.

On other hosts `offline_socket_guard_elsewhere.rs` holds one placeholder test that is
always ignored, so that the test output states the skip. Cargo prints the reason as
`ignored, Linux only: the offline socket guard traces the CLI with strace (docs/security/offline-socket-guard.md)`.
