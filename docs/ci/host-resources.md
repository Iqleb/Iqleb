# Host resources and build parallelism

Part of the [CI architecture](../ci.md) documentation. Covers disk budgets, sandbox resource constraints, build job parallelism, the merge benchmark, the Windows linker and the builds that preflight steps share.

## Low disk

Every `cargo xtask preflight` run prints `free disk: <N> GiB on <mount>` first.
The full profile then refuses before any build when free space is below the
floor for the stages that will run, and checks again before the `test` step; a
refusal there is a failing `disk` step. The floors, the measurements behind
them, the cleanup order and the override `IQLEB_PREFLIGHT_MIN_FREE_GIB` are in
[Low disk](../contributing/workflow/developer-commands.md#low-disk) of the
developer commands.

## Sandbox resources

Plan a sandbox as follows:

- Keep 8 GB of memory free beyond other processes.
- Keep `CARGO_BUILD_JOBS` at 2 or lower on a 15 GB sandbox and at 1 on an 8 GB
  one.
- Keep the disk floors of [`Low disk`](#low-disk).
- Keep each binary's peak under about 6 GB at one job. When a registry grows
  past it, move modules to a lighter one, or split it, rather than raising the
  sandbox.

### Memory per core test binary

`cargo xtask preflight` compiles every `iqleb-core` test binary, and one rustc
process type-checks each binary's whole module list, so a binary's peak memory
grows with its module count.

The modules of `core/tests/` are split over eight binaries
([Core test binaries](../contributing/workflow/testing-and-placement.md#core-test-binaries)),
because a single binary does not fit: with 477 modules in one binary, rustc
peaked at about 13.3 GB on a 15 GB sandbox, where the kernel killed it. Profile
settings (`debug = 0`, `codegen-units = 16`, `opt-level = 0`) did not lower that
peak; only `CARGO_BUILD_JOBS=1` did.

Measured on a Windows 11 laptop (32 GB, Rust 1.100.1, 2026-12-09) with
`CARGO_BUILD_JOBS=1 CARGO_INCREMENTAL=0`, each binary built alone. The module
counts are those of the measured build, which still compiled one
[copy of the pipeline per progress closure](#progress-closures):

| Binary | Modules | Peak working set | Peak private bytes | Build |
| --- | --- | --- | --- | --- |
| `integration_spreadsheets` | 130 | 5.60 GB | 6.32 GB | 281 s |
| `integration_media` | 77 | 5.38 GB | 6.10 GB | 244 s |
| `integration_text` | 90 | 5.20 GB | 5.82 GB | 261 s |
| `integration` | 91 | 3.52 GB | 4.34 GB | 178 s |
| `integration_columnar` | 94 | 3.13 GB | 3.85 GB | 147 s |
| `integration_markup` | 44 | 1.95 GB | 2.63 GB | 74 s |
| `integration_archives` | 25 | 1.94 GB | 2.76 GB | 88 s |
| `integration_documents` | 55 | 1.17 GB | 2.07 GB | 43 s |

The module count is a weak guide: the peak follows the conversion paths a
binary's tests instantiate.

### Progress closures

The public functions of `iqleb-core` take the caller's `impl FnMut(Progress)`
and pass it on as `&mut dyn`. If the closure type went down the whole conversion
pipeline instead, each closure would compile a private copy of it. Counted in
such a build, when there were four binaries, the copies of `convert_guarded`
were:

| Binary | Copies |
| --- | --- |
| `integration` | 422 |
| `integration_documents` | 328 |
| `integration_media` | 186 |
| `integration_columnar` | 127 |

With `&mut dyn`, the peak of `integration`, measured alone on a Linux sandbox
(4 CPUs, 15 GB) while it was one of four binaries, fell from 12,669 MB to
2,462 MB, and its build from 309.4 s to 61.7 s. The `closure-copies` step keeps
the copies from coming back
([gate](gates/ci-jobs.md#closure-copies--one-conversion-pipeline-not-one-per-test-closure)).

### Address-space tests

A Linux address-space test that measures its room with
`cap_address_space_above_current` (`core/tests/common/address_space.rs`) caps its
child at the child's current size from `/proc/self/statm` plus a headroom. The
converter's budget is that cap minus `ADDRESS_SPACE_OVERHEAD_BYTES` (256 MiB).

Some capped children therefore reserve 256 MiB of inaccessible address space
before they cap themselves: their headroom stays the real room the decoders get,
and the budget stays above zero. `avro_bounds_memory.rs` does so itself. The
children in `parquet_text_lookup_memory.rs`, `parquet_reader_row_charge.rs`,
`caption_line_split_memory.rs` and `columnar_dictionary_expansion.rs` call
`cap_address_space_above_overhead` (`core/tests/common/capped_child.rs`).

`parquet_data_page_peak` and `parquet_dictionary_page_peak` use a headroom of
456 MiB instead: they assert the refusal against the environment budget, so the
extra room changes only how a regression fails.

### Disk of a hosted sandbox

A 15 GB, 4-CPU hosted sandbox with about 39 GB of disk cannot hold a whole test
build: `cargo xtask test --no-run` with
`CARGO_BUILD_JOBS=2 CARGO_INCREMENTAL=0` grew `target/` to about 28 GB and
failed with `No space left on device` (`ld` Bus error, rustc-LLVM IO failure)
before it finished.

### Incomplete cargo cache

A fresh cloud container can start with an incomplete cargo cache: the image
holds some crates but not every one `Cargo.lock` names (a git dependency, a
Windows-only crate). The offline steps then fail on the first full preflight:

- `third-party-notices` and the xtask test
  `committed_notices_match_the_locked_graph` report a crate such as
  `alloca v0.4.0` missing from `cargo metadata --offline`.
- `network-crates` reports `failed to download` from `cargo tree --offline`.

The fix is `cargo fetch --locked` before the run. The remote session-start hook
(`.claude/hooks/session-start.sh`) probes with `cargo fetch --locked --offline`
and runs `cargo fetch --locked` when the probe fails. When the fetch fails, it
warns naming that command instead of printing `ready`.

## Build jobs and memory

One rustc process compiles each test binary, and the registry binaries of
`iqleb-core` need more memory than a job count alone can bound: the memory of
one rustc grows with the threads it gets, and the binaries overlap whenever
more than one job is free.

### Measured memory and build time

The builds measured under this heading still compiled the
[per-closure copies](#progress-closures) of the conversion pipeline, which made up
most of each registry binary, and had four registry binaries. The build passes
and the job default below stay as they are until they are measured again on the
maintainer's machine.

Measured on a Windows 11 laptop (32 logical CPUs, 32 GB of memory, 37 GB commit
limit, Rust 1.97, 2026-11-22), peak private bytes of the rustc that compiles
`integration` alone:

| Setting | 3 jobs | 8 jobs | 16 jobs |
| --- | --- | --- | --- |
| Incremental (cargo's default) | 11.0 GB | 18.3 GB | 19.8 GB |
| `CARGO_INCREMENTAL=0` (16 codegen units) | 13.7 GB | not measured | 24.9 GB |
| `CARGO_INCREMENTAL=0`, 256 codegen units | not measured | 18.0 GB | 20.5 GB |
| The row above with `debug = 0` for `iqleb-core` | not measured | not measured | 16.9 GB |

The other large binaries peak at:

| Binary | 3 jobs | 8 jobs |
| --- | --- | --- |
| `integration_documents` | 9.0 GB | 15 GB |
| `integration_media` | 5.8 GB | 9.0 GB |

`integration_columnar` peaks at 3.6 GB and the unit-test binary of the library at
4.4 GB. A test binary outside these five peaks near 1.4 GB. Neither the
incremental setting nor the number of codegen units lowers the peak, so the lever
is which binaries compile at the same time.

`cargo test --workspace --locked --features iqleb/ts-export --no-run` after
`cargo clean -p iqleb-core`, with about 24 GB of commit free at the start:

| Build | Wall time | Lowest free commit |
| --- | --- | --- |
| `CARGO_BUILD_JOBS=3`, one pass | 1305.7 s | 4.5 GB |
| `CARGO_BUILD_JOBS=8`, one pass | 774.8 s | 0.5 GB |
| `CARGO_BUILD_JOBS=8`, `integration` first, then the rest | 857.7 s | 1.0 GB |
| `CARGO_BUILD_JOBS=8`, the four registry binaries one at a time, then the rest | 1157.4 s | 6.3 GB |
| `CARGO_BUILD_JOBS=8`, the [three passes](#build-passes-of-the-test-step) | 907.1 s | 6.8 GB |
| The default of 6 jobs, the three passes, `rust-lld.exe`, 20 GB free at the start | 1210.1 s | 3.8 GB |

Cargo's default job count and 12 jobs, in one pass, end in
`rustc-LLVM ERROR: out of memory`.

### Build passes of the test step

The `test` step of the full preflight builds in three passes before it runs
anything. The first two are `HEAVY_TEST_PASSES` in
`xtask/src/preflight/steps.rs`:

| Pass | Command | Builds |
| --- | --- | --- |
| 1 | The test arguments with `--no-run` and the named binaries | `integration`, `integration_text`, `integration_archives` |
| 2 | The same | `integration_documents`, `integration_spreadsheets`, `integration_markup`, `integration_columnar` |
| 3 | The whole test command | `integration_media`, the library's unit tests and every small binary |

No pass builds two of the three largest binaries together. The step line counts
all three passes as build time. The
[build table](#measured-memory-and-build-time) measured the three passes while
there were four registry binaries.

When a registry binary is added or renamed, change `HEAVY_TEST_PASSES`; an xtask
test fails while a registry binary other than `integration_media` is missing from
it.

`cargo xtask merge-check --tests` builds the same way before any test step that
uses the full test arguments: it prebuilds each heavy pass whose binaries the
step selects (all of them when the step names no `--test`), then runs the step.

### Test lanes

On a host without `CI` set, the full preflight then runs the test binaries in
lanes instead of one after another (`xtask/src/preflight/test_lanes.rs`). After
the passes it lists the test executables with
`--no-run --message-format=json-render-diagnostics`, and starts each one in its
package directory with `CARGO`, `CARGO_MANIFEST_DIR`, `CARGO_MANIFEST_PATH`,
`CARGO_PKG_NAME` and `CARGO_PKG_VERSION` set. It prints `lane start:` when a
binary starts, so a run that hangs names the binary it waits for.

A serial lane runs these binaries one at a time:

- the core binaries of `HEAVY_TEST_PASSES` and core `integration_media`;
- the `iqleb_core` unit tests;
- iqleb-image `integration`;
- the binaries of `TIMED_TEST_BINARIES`.

A unit test fails when a core test that reads the clock with `Instant::now()` or
`.elapsed()` belongs to a binary outside this lane.

Beside the serial lane, a pool runs every other binary, longest first by the
seconds of the last lane run (`iqleb-test-lane-seconds.txt` in the target profile
directory; an unknown binary counts as longest). The `iqleb-cli` binaries and
then the `xtask` binaries run as one job, so an `xtask` test that rebuilds
`iqleb-cli` never replaces the `iqleb` executable while a CLI test runs it.

There is one lane per 3,430 MiB of memory available at the start above a
4,096 MiB reserve, at most four in all. The serial lane is one of them, and the
pool has one worker for each of the others. With fewer than two lanes, or on
macOS, where the free memory is not read, the serial path runs. The figures come
from a measurement in which four overlapping binaries took 13.4 GiB. The lanes
are to be reverted if free memory falls below 4 GiB.

Results and failures are handled as follows:

- Each binary's output is printed whole after its `Running` line, so the
  failed-test collector and the `slowest:` lines read it as on the
  serial path.
- A binary that fails in a lane is run again alone and the step fails either way;
  the summary lists `rerun alone: <package> <binary> passed` or `failed` under
  the `failed:` lines.
- The doc tests run last through `cargo test --doc`.

A sweep that spreads over every processor (`core/tests/common/parallel.rs`) reads
its limit from `IQLEB_TEST_WORKERS`. When the test threads are capped, the lanes
set it to the processors left after the test threads of the other lanes; a rerun
alone has no limit.

`IQLEB_TEST_LANES` selects the path:

| Value | Effect |
| --- | --- |
| Not set or empty | The lanes above; a hosted run with `CI` set keeps the serial path |
| `0` | The serial path |
| `<n>` above 0 | Every binary in one pool of n workers without the serial lane (the `iqleb-cli` and `xtask` job stays one job), for measurement |
| `report` | The same lanes as not set, with the [lane report](#lane-report) |
| Anything else | A `test` step that runs the whole workspace fails after the build passes |

### Lane report

`IQLEB_TEST_LANES=report` is a diagnostic mode. It admits the same lanes as no
switch, including every serial fallback, and prints why when it takes one. On the
lanes path it also writes `iqleb-test-lane-evidence.txt` beside the seconds file
and prints its path.

For the whole run, the file holds the pool width, CPU count and test threads, how
many memory reads were made and how many failed, and the lowest value of them
all. It holds no time series. A read starts 10 s after the previous one ended and
is stopped after 30 s on Windows.

Per binary, the file holds:

- its class (`timed`, `heavy`, `chain` or `pool`);
- whether an earlier run had timed it, and whether it passed;
- its start and end in seconds;
- the lowest value of the reads that began and ended while it ran (`not read` for
  a binary with none; a read that crosses a start or end counts only for the
  whole run);
- the binaries that ran beside it.

A `collision` line names two binaries that overlapped although both belong to the
serial lane or both to the `iqleb-cli` and `xtask` job.

The report changes no result, and a file that cannot be written only prints a
line. Each sample on Windows starts PowerShell, so do not compare its timings
with a run without the report. Overlap in one report does not show that two
binaries are compatible: a change to the lane rules needs paired runs and a
decision by the maintainers.

### Default job count

When `CARGO_BUILD_JOBS` is not set, the full preflight and `merge-check` set it
from the installed memory, at least one job and at most the CPU count, and print
`build jobs: <n>`. A `CARGO_BUILD_JOBS` you set is kept. The advice of
[Sandbox resources](#sandbox-resources) for a 15 GB sandbox still applies to it.

| Installed memory | Jobs | Example |
| --- | --- | --- |
| More than 16 GiB | One per 6 GiB, rounded up | 6 on a 32 GB host |
| 16 GiB or less | One per 6 GiB, rounded down | 2 on a 15 GiB sandbox, where 3 jobs beside the Node lane were killed for memory while linking the `iqleb-core` integration tests |

On a host with 16 GiB or less the preflight also runs the Node lane (`typecheck`,
`frontend`) after the Cargo lane instead of beside it, whatever
`CARGO_BUILD_JOBS` says, and prints
`node lane: after the cargo lane (16 GiB of memory or less)`.

The memory is read from `/proc/meminfo`, or from `Win32_ComputerSystem` on
Windows. On a host where neither answers, neither the job count nor the lane
order changes.

The default is lower than the 8 jobs of the
[build table](#measured-memory-and-build-time) because other programs on the same
host took between 12 and 17 GB of commit during the runs, and the job count
changes the memory little once the passes are in place: the rustc of
`integration` alone peaks at 17.0 GB with 6 jobs, 17.7 GB with 7 and 18.3 GB with
8. The 6-job build took 16.3 GB of commit at its peak against 19.7 GB for the
one-pass build with 3 jobs.

The last pass of the build is not reproducible on the laptop (337 to 571 s for the
same 8-job pass), so the wall times of 6, 7 and 8 jobs cannot be ranked;
set `CARGO_BUILD_JOBS=8` to try the fastest measured run.

`cargo xtask test --no-run` and a bare `cargo test` build in one pass with
cargo's own job count, so set `CARGO_BUILD_JOBS=3` for those on a 32 GB host.

### Job count of the check steps

The steps that only check code (`clippy`, `clippy-features`, `api-surface`, the
fuzz targets and `other-platform`) link only build scripts and procedural macros,
never a test program. When `CARGO_BUILD_JOBS` is not set and the memory is known,
the full preflight therefore gives them one job per 3 GiB, rounded down, at least
one and at most the CPU count, and prints `check jobs: <n>`. On Windows
`api-surface` keeps the count of `build jobs:`.

`--affected` builds with that count too, 4 instead of 2 on a 16 GB host with
4 CPUs, when all of these hold:

- the host has 16 GiB or less;
- it selects tests;
- the target folder holds an earlier test build.

On that 16 GB host, the rebuild after a one-line change in `iqleb-core` took 150 and 156 s
instead of 254 and 263 s, with a peak of 5.0 GB in use. A cold build and a larger
host were not measured with that count, so a target folder without a test build, a
run that falls back to every test, and a host with more or unknown memory keep
the default job count.

### Size of the target folder

`target/` after the measured build is 50 GB either way: 27 GB of binaries and PDB
files under `debug/deps` and 23 GB under `debug/incremental`, of which the four
registry binaries hold 16 GB.

Incremental compilation stays on in cargo commands that you start: without it a
rebuild of `integration` after touching one test file takes 321 s instead of
108 s. For the commands that it starts, the full preflight sets
`CARGO_INCREMENTAL=0` when the variable is not set. When `--affected` selects tests,
it always sets `CARGO_INCREMENTAL=1`, even over a value you set.

## Merge benchmark

`node scripts/bench-merge.mjs` replays fixed workloads on one host, offline, so
that a change to merge isolation or to check selection can be compared before and
after. It takes the code under test from `--tree`, builds nothing, and works only
in temporary folders: no live ref, GitHub call, git configuration or machine
setting is touched.

| Workload | What runs | What it proves |
|---|---|---|
| `prose`, `frontend`, `rust`, `shared-tooling` | `node-suites.mjs`, `classify-changes.mjs` and the shadow plan of `change-impact.mjs` of the tree, on one fixed changed path each (`prose` is `docs/contributing/workflow/developer-commands.md`) | selection only; with `--checks` also a real run of the selected Node suites |
| `disjoint`, `overlap` | two concurrent sessions run `merge-batch.mjs` `gate` and `merge --no-sweep` of the tree on a pinned local Git fixture; both pass the gate before either merges | isolation, queueing, re-gates and that both heads reach the fixture `main`; the preflight is a sleep of `--check-ms`, and `pnpm`, `gh` and the merge lock are stand-ins |

No workload runs cargo, the frontend checks or the GUI, and the Rust preflight
selection (`xtask/src/preflight/`) is not observed because it needs a built
`xtask`. A change that narrows only that selection needs the step list of a real
preflight as separate evidence.

Because no workload runs these checks, the report's `verified_throughput` is always
`null`. `fixture_closures_per_hour` counts fixture merges with a simulated check
and says nothing about real merges per hour.

### Run and compare

Use one copy of the script and one host for both sides. `compare` refuses
reports whose script, host, Node or git version, `--check-ms`, `--checks`,
`--headroom` or `IQLEB_BATCH_*` variables (except `IQLEB_BATCH_DIR`) differ, or
whose tree changed during the run. Each tree must be a git checkout;
`change_hash` covers its diff and the bytes of its untracked files.

```sh
git worktree add --detach ../bench-before <base sha>
node scripts/watch-command.mjs --name bench-before -- node scripts/bench-merge.mjs run --tree ../bench-before --label before --checks --out target/bench-merge/before.json
node scripts/watch-command.mjs --name bench-after -- node scripts/bench-merge.mjs run --tree <candidate checkout> --label after --checks --out target/bench-merge/after.json
node scripts/bench-merge.mjs compare target/bench-merge/before.json target/bench-merge/after.json
git worktree remove ../bench-before
```

Repeat the pair in the order after, before when a timing difference is small.
`--repeat` sets the samples per workload (default 3), `--only <id,...>` picks
workloads. A second failed sample stops its workload. Every sample stays in the
report with its error.

| Exit | Meaning |
| --- | --- |
| 0 | `run`: no sample failed; `compare`: the reports are comparable, whatever the figures say |
| 1 | `run`: a sample failed; `compare`: `NOT COMPARABLE`; either: another error, such as an unknown workload or an unreadable report |
| 2 | Usage error |

The checkout pool admits a second slot only with enough free disk (30 GiB),
memory and idle processors. The default `--headroom real` keeps those limits and
records the disk and memory the tree read (`headroom_readings`) and why a slot
was refused (`slot_refusals`). Run a second pair with `--headroom synthetic`, which
reports ample resources to the tree, to measure isolation on the small
fixtures; it is not evidence that this host would admit two real checkouts.

To roll back, delete `scripts/bench-merge.mjs`, its test and this section, and
remove the test from its three registrations: `NODE_SCRIPT_TESTS` in
`xtask/src/preflight/steps.rs`, the `node-script-tests` job of
`.github/workflows/ci.yml` and the list in [`gates.md`](gates.md). The script
keeps no state outside `--out`.

### What the figures mean

| Field | Meaning |
|---|---|
| `wall_s` | one sample, including fixture setup |
| `scenario_s` | the two sessions from start to the last exit |
| `queue_s` | observed waiting only, summed over both sessions: the pauses after a busy refusal and each pause the tree asks for (slot, merge lock, fetch retry), all shortened to 100 ms; missing when a session never reached a gate or merge |
| `prepare_s` | active time of admitted attempts from their start to the install or merge lock, such as fetch and merge, without their pauses |
| `slot_waits`, `slot_refusals` | `QUEUE` lines of a pooled tree and the last one of each session |
| `busy_retries`, `regates`, `failed_attempts` | refusals retried after 100 ms, gates repeated because `main` changed a shared file, other failures |
| `checks_run`, `max_concurrent_checks` | simulated preflights, and how many overlapped |
| `node_cpu_partial_s`, `node_peak_rss_partial_bytes` | summed CPU of the sample's Node processes and the largest single one, including those of a nested benchmark; partial, as git, killed processes and replaced environments are not in them |
| `host_cpu_s` | OS CPU counters of the whole host at the end minus the start, not a peak; other processes are in it |
| `host_memory_peak_bytes`, `host_disk_peak_bytes` | largest fall of free memory or disk below its starting value among samples taken every 200 ms; other processes are in it and shorter spikes are missed |
| `scratch_bytes` | files left in the sample's temporary folder before it is deleted |

A `null` or `missing` value was not measured; it is never zero. Summaries give
median, minimum and maximum of the successful samples only.

### Baseline figures

Measured on 2026-12-29 from a clean detached tree that has neither the checkout
pool nor the narrowed checks for contributor prose. The host: Windows, AMD Ryzen 9
8940HX (32 logical processors), 31 GiB of memory, Node 24.14.0, Git 2.53.0, about
16 GB of memory and 11 to 12 GiB of disk free at the start, other sessions active
and not controlled.

Three samples per workload, none failed; medians, with the range of `wall_s`.

`--checks`, `--headroom real`:

| Workload | Node suites | `wall_s` | `node_cpu_partial_s` | `host_cpu_s` | memory peak | disk peak |
|---|---|---|---|---|---|---|
| `prose` | 6 of 77 | 289.8 (260.5 to 324.8) | 101 | 1526 | 3.0 GiB | 76 MiB |
| `frontend` | 3 of 77 | 17.6 (17.5 to 18.6) | 7.4 | 51 | 227 MiB | under 1 MiB |
| `rust` | 3 of 77 | 17.1 (17.1 to 17.2) | 7.0 | 46 | 203 MiB | 1 MiB |
| `shared-tooling` | 16 of 77 | 264.4 (262.1 to 265.5) | 158 | 916 | 1.8 GiB | 1.3 GiB |

Merge workloads, simulated 2 s check. This tree pools no checkouts, so
`--headroom` changes nothing in it, and the difference between the two rows of
one workload is noise from other load:

| Workload | headroom | `wall_s` | `queue_s` | `prepare_s` | busy retries | checks, at once | re-gates |
|---|---|---|---|---|---|---|---|
| `disjoint` | real | 6.8 (6.8 to 6.9) | 2.7 | 0.9 | 26 | 2, 1 | 0 |
| `disjoint` | synthetic | 8.3 (7.8 to 8.3) | 2.9 | 1.2 | 27 | 2, 1 | 0 |
| `overlap` | real | 9.4 (9.3 to 9.4) | 2.7 | 1.3 | 26 | 3, 1 | 1 |
| `overlap` | synthetic | 10.6 (10.6 to 12.6) | 2.9 | 1.7 | 27 | 3, 1 | 1 |

A candidate with another number of suites reports another total; compare the
selected names: `compare` lists the suites that are no longer or newly selected.
The JSON reports stay in the ignored `target/bench-merge/` of the checkout that ran
them.

## The Windows linker

`.cargo/config.toml` sets `rust-lld.exe` as the linker of
`x86_64-pc-windows-msvc`. It ships in the `rustc` component of the rustup
toolchain (`lib/rustlib/x86_64-pc-windows-msvc/bin/rust-lld.exe`), so nothing
is downloaded. Measured on the Windows 11 laptop of
[Measured memory and build time](#measured-memory-and-build-time) with the three
passes at 8 jobs:

| Measure | `link.exe` | `rust-lld.exe` |
| --- | --- | --- |
| Linking `integration` (734 MB `.exe`, 2.5 GB `.pdb`) | 27.7 to 151 s, 7.1 GB | 9.5 to 18.2 s, 2.5 GB |
| Linker process time, third pass | 890 s in 115 runs | 185 s in 87 runs |
| Third pass, wall time | 381.3 s | 337.0 s |

The PDB keeps the same size and the line tables that backtraces use. Cargo has
no stable per-profile linker setting, and a linker that differs between two
commands rebuilds every crate each time one follows the other, so the setting
covers every build in the checkout.

These builds use `link.exe` instead, set through
`CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_LINKER`:

- the build step of `.github/workflows/release.yml`,
  `scripts/windows/build-and-package.ps1` and
  `scripts/windows/build-store-msix.ps1`, which build the shipped Windows
  binaries;
- the sanitizer builds of `cargo xtask fuzz-smoke`, unless the variable names
  another linker ([why](../../core/fuzz/README.md#platforms)).

Other local `--release` builds (`cargo xtask hostile-replay`, `cargo xtask dev
--release`) link with `rust-lld.exe`. The first build in a checkout after
this setting changes recompiles everything once.

## One build for several steps

Cargo builds a dependency again when a command selects other packages,
features or profile values than the command before it. The full preflight
therefore keeps these steps in the build of its `test` step
(`xtask/src/preflight/shared_graph.rs` and `shared_rustdoc.rs`):

| Step | What it shares |
|---|---|
| `ipc-contract` | runs the `gen-ipc-contract` program that the `test` step built; Cargo still checks that it is fresh |
| `independent-readers` | selects the workspace and the `iqleb/ts-export` feature like the `test` step, with the same test filters |
| `fuzzing-build` | builds `iqleb-core` with `fuzzing` inside the selection of the `test` step; checks `core/fuzz` in the workspace's target folder with the workspace's `dev` profile, copied from the root `Cargo.toml` to `fuzz-profile.toml` there and passed as `--config` |
| `api-surface` | documents `iqleb-core` in the workspace's target folder |
| `clippy-features` | also selects `iqleb-cli`, so that the shared dependencies keep the features they have in `clippy` |

`core/fuzz` is a workspace of its own and does not inherit the profile. A test
in `xtask/src/preflight/tests/shared_graph.rs` fails when the
`[profile.dev]` tables of the root `Cargo.toml` are not found.

`RUSTC_BOOTSTRAP` makes the build scripts of several dependencies stale. On
Unix the `api-surface` step therefore sets it only for rustdoc, through a small
script in `<target>/api-surface/` that it passes as `RUSTDOC`. On Windows, and
in `cargo xtask api-surface`, the JSON is still built in
`<target>/api-surface/` with its own dependencies.
