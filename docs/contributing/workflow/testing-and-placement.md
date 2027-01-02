# Narrow test runs, test placement, and worktrees

This page covers narrow Rust test runs, where test code belongs, the test binaries of `core` and the other registries, fresh worktrees, Windows interpreters, and tests that cut a file. It is part of the [contributor workflow](../workflow.md).

## Narrow Rust test runs

Run a narrow Rust test as `cargo xtask test [<cargo test args>...]`, for example:

```sh
cargo xtask test --test integration -- count_wording::
```

The command runs `cargo test` with the arguments of the full preflight, followed by yours, so it reuses every artifact the preflight builds. Those arguments are `FULL_TEST_ARGS`: `--workspace --locked --no-fail-fast --features iqleb/ts-export`.

It refuses to run, with exit 1, without `--no-run` or at least one argument after `--`, because `--test integration` otherwise runs the `integration` binary of every package that has one. A failed test also ends with exit 1.

A filter that matches no test still exits 0, so check in the output that the tests you meant ran.

`cargo xtask test --no-run` is the one warm-up command. It builds in one pass, unlike the full preflight. [`Build jobs and memory`](../../ci/host-resources.md#build-jobs-and-memory) gives the job count that fits a host's memory.

### Runs with `-p`

Never use `cargo test -p <crate>` for a narrow run. Cargo unifies features over the packages it is asked to build, so `-p` builds the dependency graph under a different feature set from the preflight's. Measured times:

| Build | Time |
| --- | --- |
| First run in the other feature set | 187 to 314 s |
| The same run in the set already built | 9 s |
| Cold first build at 4 CPUs | About 20 minutes: 381 s for `-p iqleb-cli` plus 815 s for the workspace |

A narrow run may use `-p` in these cases only:

- As the fallback on a host without the GTK and WebKit development libraries that `--workspace` needs for `src-tauri`. It costs another copy of the graph.
- `cargo test -p xtask`, typed by hand in a tooling-only PR. The preflight runs the same tests for a docs and tooling diff, but in the feature set of its own build ([the narrowed `test` step](../../ci/gates/ci-jobs.md#documents-and-the-narrowed-test-step)).
- `cargo test -p iqleb-formats`, typed by hand. The crate has no default dependencies.

### Disk space for a build

Plan for one feature set, not two, when deciding whether the disk can hold a build. Export `CARGO_INCREMENTAL=0` whenever free disk is below 24 GB, the size of one set. The full preflight refuses to build only below a lower [disk floor](developer-commands.md#the-disk-floor-of-preflight).

That size was measured with `du -sh $CARGO_TARGET_DIR` after `cargo xtask test --no-run` (`--locked`, 4 CPUs, Linux, `CARGO_INCREMENTAL=0`). The build took 575 s, but it resumed an interrupted one, so this is not a cold time. Afterwards `cargo xtask test --test integration -- count_wording::` printed no `Compiling` line and took 16 s.

The same build without `CARGO_INCREMENTAL=0`, started empty, filled a disk with 35 GB free before it finished. The incremental caches therefore cost more than the whole set under `CARGO_INCREMENTAL=0`, and free disk above 24 GB does not show that a build with them fits.

## Test placement

Implementation files hold implementation only. Write test code in a separate test file in the associated test folder, so that source files stay small and quick to read:

- Rust crates: integration tests go in the crate's `tests/` directory (for example `core/tests/`, `cli/tests/`), one file per behavior, sharing helpers through `tests/common/`.
- Private items: a test that needs private items `tests/` cannot reach goes in a sibling `tests.rs` submodule declared with `#[cfg(test)] mod tests;`, as in `src-tauri/src/commands/*/tests.rs`.
- Frontend: a `*.test.ts` or `*.test.tsx` file for the module under test, never test code in the component or module itself.
- Scripts: a `*.test.mjs` file next to the script, as in `scripts/`. Register it in `NODE_SCRIPT_TESTS` (`xtask/src/preflight/steps.rs`), `ci.yml` and the list in [`gates.md`](../../ci/gates.md#registering-a-suite), or `cargo test -p xtask` fails.

Never add an inline `#[cfg(test)] mod tests { ... }` block, fixtures, or test-only helpers to an implementation file.

A `#[cfg(test)]` static that counts or records work, or lowers a limit for a test, and the lines that use it, may stay beside the code they touch. The test that reads or sets it goes in a sibling `tests.rs` ([elapsed-time bounds](../../ci.md#elapsed-time-bounds-in-tests)).

A helper, field or counter that only tests use is gated with `#[cfg(test)]`, never silenced with `#[allow(dead_code)]`: the allow keeps it compiled and running in production builds. A real staged seam or platform difference takes `allow` or `expect` on the one item, never on a module tree.

Add the test in the same change as the code it covers. Inline tests that already exist stay where they are until their file is otherwise touched; do not migrate them in unrelated PRs. The reviewer flags new test code in an implementation file.

### Scratch files

A test creates its scratch files with `tempfile::tempdir()`, never under the workspace `target/` (`CARGO_MANIFEST_DIR/../target`). `cargo xtask merge-check` builds in a worktree that has no `target/` of its own, so such a test fails there with `NotFound` until another test, such as `fuzz_smoke_harness` of `xtask`, creates the folder.

### Tests that execute a file they write

A test that writes a script, or copies a program, and then executes it must not share the file's write descriptor with the children that sibling test threads fork. Such a child can still hold the descriptor, and the exec then fails with `ETXTBSY` (`Text file busy`), which looks like a timing flake under load. Each group of tests has its own helpers:

| Tests | Helper | How it avoids the failure |
| --- | --- | --- |
| `xtask/tests/` | `write_executable` of `xtask/tests/common/mod.rs` | Outside Windows a short `sh` writes the file, so the test process never opens it for writing and needs no lock |
| Unit tests in `xtask/src/` | `write_executable` of `xtask/src/exec_ready.rs` | It writes the file itself and starts it until that works |
| `cli/tests/addon_unavailable.rs` | None; it copies the program with `cp` | The test process never opens the copy for writing |
| The `src-tauri` lib test binary | `write_executable`, `locked_spawn()` and `locked_output()` of `src-tauri/src/test_exec.rs`, and `spawning(..)` for app code that spawns the stub itself | One static `Mutex` is held around both the write and each `spawn()`; the wait for the child is outside the lock |

### Races with the removal of a folder

A test that races with the removal of a folder must allow for a slow removal. On Windows one can take longer than the 85 ms that the command line waits: a removal of 98 ms was measured.

The race tests in `cli/src/inputs/tests/pending_removal.rs` therefore repeat an attempt that was refused after the whole wait, once the removal has ended. A second refusal fails the test.

### Memory measurements

A test binary with a tracking allocator counts the whole process, so each test holds one static `Mutex` from its first measurement until its last assertion. If a test releases it before asserting, the backtrace of its failure is allocated while the next test measures, and that test fails too.

Readers and writers also run on separate threads, so whether their fixed buffers overlap the peak depends on timing. Measure at sizes where those buffers stay well inside the margin.

### Tests that need a certain memory limit

A test whose result needs a certain memory limit must not take the default one, a quarter of the memory that is free at that moment:

- A test that starts a program sets `IQLEB_MEMORY_BUDGET_MB` for it.
- A unit test of `iqleb-core` converts with `convert_with_resources` and a `ResourceArbiter` of its own. That fixes the limit that admits the conversion, not the one that its readers take.
- Code that reads the limit from its thread runs inside the `map` of an arbiter with the limit that the test needs, as `charge` in `core/src/convert/resources/tests/image_charges.rs` does.

### Release fragments

For user-visible changes, add `docs/changes/issue-<num>.md` following the [fragment format](../../changes/README.md). Internal maintenance needs no release fragment.

Preserve existing fragments with legacy task names; never rename them simply to adopt the current convention, and never hand-edit `CHANGELOG.md`. Archived roadmap section numbers and legacy IDs remain stable historical references.

## Core test binaries

`core/tests` registers its modules in eight test binaries instead of one, to bound the memory of one rustc process. Most of that memory goes to copies of the conversion pipeline when each progress closure that a test passes compiles its own. Measured with such copies:

- One binary with all modules needed 13.7 GB of RAM and was OOM-killed in a 15 GB sandbox.
- With four binaries, `integration` and `integration_documents` grew past 8 GB each, more than an 8 GB cloud session holds.

Without the copies, `integration` compiles in 62 s instead of 309 s, with a 2.5 GB peak instead of 12.7 GB. The `closure-copies` preflight step keeps them out. Peak compile memory per binary is in [Sandbox resources](../../ci/host-resources.md#sandbox-resources).

Run a module with the binary that holds it. To find that binary:

```sh
grep -l '^mod <name>;' core/tests/integration*.rs
```

In PowerShell:

```powershell
Select-String '^mod <name>;' core\tests\integration*.rs -List
```

| Binary (registry) | Holds |
| --- | --- |
| `integration` (`core/tests/integration.rs`) | inspection, notes, temporal and decimal values, SQLite, geodata, `stata`, `xpt` and every module not named below |
| `integration_text` | CSV, JSON, JSONL, delimited, fixed-width and plain-text input, HTML tables, input encodings and XML records |
| `integration_archives` | archives (`archive_`, `zip_`, `gzip_`, `cab_`, `iso_`, `codec_`, `compressed_`), `binary_json`, `cut_files`, staging, atomic and streaming output |
| `integration_columnar` | Parquet, Arrow IPC, ORC and their damage and support modules |
| `integration_spreadsheets` | spreadsheets (`excel_`, most `xls_`, `xlsx_`, `xlsb_`, `ods_`, `workbook_`) and Avro, whose `avro_declared_counts` the XLS and XLSB seeded tests use |
| `integration_documents` | `docx`, `odt`, `odp`, `pptx`, the document model and PDF damage wording |
| `integration_markup` | `markdown`, `html`, `rtf`, `epub`, `fb2`, `mail`, notebooks and legacy records |
| `integration_media` | `audio_`, `video_`, `image`, `font_`, `model_`, `slide_`, `captions`, `pdf` and `table_pdf` |

### Registry files

Every `core` registry also declares `mod common;`. Do not edit a registry by hand: create the test file or `<dir>/mod.rs`, then run `cargo xtask gen-test-registry`.

A new module joins `integration`. To move it to a lighter binary, cut its `#[path]`/`mod` pair into that registry once and rerun the command, which keeps it there. A module can only reach support modules of its own binary, so move a module to the registry that holds the support module it uses (`crate::<support>`).

The command also removes a registration whose file is gone, keeps only one registration of a module that two registries hold, and sorts each registry by module name. Both preflight profiles run `cargo xtask gen-test-registry --check` and fail on any difference, so a forgotten or doubled registration cannot reach a PR.

After merging main, a registry can hold both sides' lines (the `merge=union` driver keeps both) or conflict. Run `cargo xtask gen-test-registry` and commit the result; never resolve those files by hand. The command refuses a registry that still has conflict markers (`unrecognised registry line`): take either side of the whole file first, then run it. A module that no registry holds after that joins `integration`.

The registries are committed rather than generated by a `build.rs`. The classifier reads the text of the `core` registries and `merge-check` reads the `iqleb-image` registry's. A `build.rs` would also rerun on every `core/tests` edit and rebuild `iqleb-core`, `iqleb-cli` and `xtask` before every pre-commit gate.

### Tests with a binary of their own

A `core` test file joins a registry unless one of the conditions below holds. Then it gets a `[[test]]` stanza of its own in `core/Cargo.toml` and its name in `CORE_TEST_TARGETS` of `scripts/ci/classify-changes.mjs`:

- It installs a `#[global_allocator]`, or reads a counter of the whole process: `VmHWM` or `/proc/self/io` of its own process.
- It sets an environment variable that product code reads, in its own process, or calls something that acts on the whole process: `remove_live_claims`, `emit_diagnostic_reasons`, a set-once source of `iqleb-image`.
- It asserts a deadline short enough to fail when other tests hold the cores, or copies its own executable.
- It is run by target name: `fuzz_conversions` (the `fuzzing` feature), `independent_readers` (the `independent-readers` step), `roundtrip_props` (with `claim_sweep`, the floor of `merge-check --tests`), and `release_warnings`, which starts a Cargo build.

A test that needs such state only in a child process does not need a binary of its own. It starts `std::env::current_exe()` with `--exact` and its full name, `<module>::<test>`, and asserts `common::passed_one_test(&output)`. A name that matches nothing runs no test and exits 0, so the exit status alone proves nothing.

Prefer a memory cap relative to the child's current address space, because the size of the registry's executable counts toward a fixed one.

### Registries of other crates

`cli`, `iqleb-image` and `xtask` have one registry each (`tests/integration.rs`, `autotests = false`), written by the same command. The test binary is named `integration` in `cli` and `iqleb-image`, and `integration_xtask` in `xtask`. A file named by a `[[test]]` stanza of the crate's `Cargo.toml` is a binary of its own and joins no registry.

#### `iqleb-image`

An `iqleb-image` test needs a process of its own when it does one of these:

- installs a `#[global_allocator]`
- calls a set-once source: `set_memory_budget_source`, `set_address_space_source`, `set_total_budget_source`, `set_concurrent_files_source`, `set_advised_files_source`, `set_encode_target_source` or `set_charge_source`
- holds a process-wide lock

Add a `[[test]]` stanza with its `name` and `path` to `iqleb-image/Cargo.toml`, which keeps it out of the registry. A unit test of `xtask` fails when such a file is registered as a module.

`iqleb-image` sets `clippy::duplicate_mod` to `allow` because several registered modules load the same file under `tests/support/`.

#### `xtask`

The `xtask` tests start the one `target/debug/xtask.exe` from many threads at once, so no test may make that file move. On Windows, a start at that moment fails with os error 2 or 32.

A test that runs `preflight`, `merge-check`, `test` or `test-map` for more than its help therefore points `CARGO_MANIFEST_DIR` into a scratch checkout, and `CARGO_TARGET_DIR` too when that checkout has a `Cargo.toml`. The file then stays where it is ([when `xtask` moves its own file](../../ci/local-preflight.md#the-running-xtaskexe-on-windows)).

### Sweeps over many items

libtest gives one test one thread, so a sequential sweep keeps one core busy long after the short tests have finished. A test that loops over every byte, cut or step of several fixtures uses a helper of `common::parallel` instead:

| Sweep | Helper |
| --- | --- |
| Several fixtures or items | `common::parallel::for_each(&items, \|item\| { ... })` |
| Items that differ a lot in size, as fixture files do | `common::parallel::for_each_position(&items, positions, \|item, piece\| { ... })` |
| Spreadsheet reads, or a sweep that would need a directory and an offender list per worker | `common::parallel::in_processes("<module>::<test name>", range, \|indexes\| { ... })` |

All three use every core, or fewer when `IQLEB_TEST_WORKERS` sets a lower number.

#### `for_each`

It runs the items with scoped threads. The closure must not share a scratch directory or a mutable collection between items. A failing item panics in a worker, so the other workers finish before the test reports it.

`integration_media` took 1682 s alone with sequential sweeps and 294 s with sweeps that use the helper.

#### `for_each_position`

It hands out 32 positions of one item at a time, so the largest file does not keep one core busy after the others have finished. Pieces of one item run at the same time, so a scratch directory is created inside the closure.

#### `in_processes`

Spreadsheet reads gain nothing from threads: the product runs one at a time in a process, so a sweep of thousands of reads also holds up every short spreadsheet test of its binary. One such short test, which takes 1.8 s alone, reported 517 s.

`in_processes` starts the test binary again once per core with `<name> --exact` and `IQLEB_TEST_SHARD=<shard>/<shards>`. Each child runs the test from the top, gets every `<shards>`-th index of the range in the closure and prints the number the closure returns. The parent adds those numbers and returns `Some(total)`; a child gets `None`, so an assertion on the total is written `total.is_none_or(|total| ...)`. These rules apply:

- The name is the test's full path without the binary name. A wrong name fails the test, because every child must report one passed test.
- Everything before the call runs in every child, so build the input the same way each time.
- One sweep runs at a time in a binary, which keeps the child count at the core count (about 40 MB each). The other tests of the binary keep running.

`integration_documents`, measured while it held the spreadsheet tests that are now in `integration_spreadsheets`, took 360.6 s alone without `in_processes`, and 144.4 s and 188.1 s in two runs with 27 of its sweep tests using it. The rest of the time went to the ordinary spreadsheet tests, which still read one at a time; all the tests that were not sweeps were 287 s of work on one thread.

## Fresh worktrees and Windows interpreters

A new worktree has no `node_modules`. Run `pnpm install --frozen-lockfile` before `cargo xtask preflight`; the `typecheck` and `frontend` steps fail with that command in the message when the install is missing.

On Windows, `python3` can resolve to the Microsoft Store alias under `WindowsApps`, which shadows the real interpreter and stalls or fails to launch when stdin is not a console. Run `py -3`, or the interpreter's full path, with stdin closed.

Check a named WSL distro with `$null | wsl.exe -d <name> -- true` before relying on it. A distro whose virtual disk is gone fails there and can be removed with `wsl --unregister <name>`.

Tests must hold on a Windows checkout too:

- Build expected paths with `Path::join` per component rather than `"a/b"`.
- Compare OS error text against the error the same call returns rather than English words: a localized Windows reports its own language.
- Run scratch repositories with `-c core.autocrlf=false` when the bytes matter.
- Never let a checkout path reach an assertion about message text.
- Do not retry a start of `xtask.exe` that fails with os error 2 or 32: something moved the file, and the retry hides it.

## Tests that cut a file

A file that stops in the middle, such as half a download, must be refused or carry a note that content is missing. `core/tests/cut_files` cuts a file of each format in its list at 23 fixed places and before its last byte, and checks that. Some formats cannot tell: a CSV file that ends after a row is a whole CSV file. `core/tests/common/cut_file.rs` lists those formats, each with a rule and its reason.

- A new test that cuts a file must not accept every success. It calls `assert_cut_is_seen` for each cut (`common::edge_cases::assert_cut` converts the piece and does that), or expects a refusal for all of them.
- A rule belongs to a format and says where such a file may end. It must not name a file or an offset.
- When a cut is read without a word and no rule fits, that is a defect: file an issue. A rule that covers a known gap names its issue.
- A new input format needs a line in `core/tests/cut_files/sources.rs`.

These formats have no line there:

| Formats | Reason |
| --- | --- |
| Avro, dBase, Shapefile, PSD and camera RAW | Their own tests cut them |
| GeoPackage and `.cb7` | They are read as SQLite and 7z files |
| Fixed-width text, HTML tables and plain text | They have no end mark |
