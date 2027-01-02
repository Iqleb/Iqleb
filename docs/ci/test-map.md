# Test map: run only the tests a change can affect

`cargo xtask preflight --merged --affected` runs the tests that a change can affect instead of all of them. Use it while iterating; `CI` [selects the tests](public-repository.md#what-runs-when) of a pull request with the same map. It is not evidence on its own: the summary shows `test` as `SKIP`, and [`pr-evidence`](solo-maintainer-policy.md#the-saved-preflight-and-pr-evidence) refuses it.

## Commands

| Command | What it does |
| --- | --- |
| `cargo xtask preflight --merged --affected` | The full profile, with the test step narrowed by the map |
| `cargo xtask test-map run [--base <ref>] [--wide]` | Only the affected tests, for the work tree against its merge base |
| `cargo xtask test-map list [--base <ref>] [--head <ref>] [--wide]` | Names the recorded tests that would run, and builds nothing |
| `cargo xtask test-map record [--from-scratch]` | Records a map for `HEAD` (Linux) |

When the change cannot be judged, `--affected` prints the reason and runs every test. `test-map run` fails with the reason instead: run `cargo xtask preflight --merged` then. It adds the other checks, and for some diffs it [skips or narrows steps](gates/ci-jobs.md#full-preflight-diff-skips). Its exit code is 1 both for that and for a failed test, so read the message.

`--base` defaults to the merge base of `origin/main` and `HEAD`. `list --head <ref>` judges that commit instead of the work tree. [`--wide`](#what---wide-adds) selects more tests.

`test-map run` and `record` do not take the [build slot](../contributing/long-command-watch.md#heavy-slot), so start them through the launcher:

```sh
node scripts/watch-command.mjs --name test-map --heavy -- cargo xtask test-map run
```

### Build time

`test-map run` is the fastest check while you edit. It builds only the programs that hold a selected test.

It always builds incrementally, also where `CARGO_INCREMENTAL=0` is set, because that makes the rebuild after an edit in `iqleb-core` three times as fast. The caches need about 2 GB in the target folder. `preflight --affected` builds the same way. A later full preflight in the same target folder builds the workspace crates again without the caches.

After an edit of one constant in `iqleb-core`, selecting, building and running 52 tests in 7 programs took this long on 4 CPUs:

| Run | Time |
| --- | --- |
| With a warm target folder | 57 s |
| The first run after a full preflight | 112 s |

## What the map holds

For each test, the map holds:

- the functions of this repository that the test executed, or that a program of this repository that it started executed;
- the files of this repository that it read, listed or looked for in vain.

It is recorded once, on Linux, one process per test, from a build with coverage counters and from `strace`. The tests of `xtask` are not in the map: they read the whole tree, so they are chosen by the changed files.

The map is `xtask/test-map.zst` and names the commit it was recorded at. When a clone does not have that commit, such as a shallow clone, the tool fetches it.

A recording is about 1 MB on its own. A new recording appends only what differs from the one before, through an ordinary pull request, and the last one in the file counts. Once the file is larger than 8 MiB, the next recording starts it again with one complete map. Functions are numbered in sorted order, so that two recordings differ little.

## How tests are chosen

The sources of the base and of the change are parsed and compared item by item. From the changed items the tool follows, by name, the code that can notice the change, as the table shows. A private function, or one with `pub(super)`, `pub(in …)` or `pub(crate)`, is only looked for in the files that can see it, and in every macro definition.

| Changed | Selected through |
| --- | --- |
| A function body | The function |
| A signature, a constant, a static, a macro, a type or an import | Every function that mentions it, and on through constants, types and aliases |
| A macro call that declares items | The functions that the macro generates, and every function that mentions what it declares |
| An attribute of a module, such as its `#[path]` | Its functions, tests and re-exports, and every function that mentions them |
| A trait implementation, `Drop` included | Every function that touches the type |
| A method | Every function that calls that name, if the same test also touches the type |
| A function that the map does not know, such as code for another system | Its callers, until known ones are reached |
| A file | The tests that read it, or listed its folder if it is new or gone, and the functions that embed it |

A test runs if it executed one of these functions or used one of these files.

### Tests that run besides these

A test that the map does not know starts a wider run in either of these cases:

- the change or, with `--wide`, also `main` edited its file;
- it leads by name to a changed function that the map does not know either.

Then all unknown tests of that program run, and every program of its crate without a recorded test. This covers new tests and, on Windows, tests that exist only there.

These run too:

- every test program of a crate without any recorded test, if the change edits a file of the crate;
- the tests of `xtask`, if the change edits a file outside the product's crates, `addons/`, `bench/`, `src/` and `docs/`;
- the documentation tests, if a `README.md` changed, or a `.rs` file in a `src/` folder that holds an example.

### The sample of a widely executed change

If more than 1,000 tests executed the change, the default runs a sample of them. These are the tests closest to the change; most of the others only pass through it. The sample is taken in this order:

1. For each changed function, and each other affected function of an edited file, the 100 tests with the largest share of their executed functions in that file, and the 100 with the largest share in its folder, small recordings first.
2. For each changed method that is found by its name, the 100 tests with the smallest recordings.
3. From the unchanged files that name the change, those near the edited files first, one test of each by each of the two shares, until the sample has 1,000 tests.

In a trial, one fault at a time was put into the body of a function that more than 1,000 tests execute, so that only the first of these rules applied. The sample or up to 800 other random tests of the function noticed 14 of the faults. For 12 of these 14, a test of the sample failed, after about a minute on 4 CPUs.

### Incomplete recordings

The recording of about 28 tests is incomplete: the test failed, it starts `git`, `cargo`, `node` or `rustc`, one of its programs left no counters, or it executed a function that the build did not name. Such a test runs only if the recording shows that it executed the changed code. One of them compiles the whole library in release mode, which takes up to three minutes.

### Changes that select every test

A change to one of these selects everything:

- a manifest, except for the edit described in [Changed manifests](#changed-manifests);
- a lock file, toolchain file, Cargo configuration, build script or input of the Tauri build;
- a source file that the parser cannot read;
- a crate attribute other than a lint or documentation attribute. In the root file of a test program it selects only that program;
- an attribute of a module whose files the tool cannot all find;
- a function with an `impl` inside that mentions `Drop`.

### Build jobs and lanes

On a host with 16 GiB of memory or less, after an earlier test build in the same target folder, `--affected` builds with the [job count of the check steps](host-resources.md#build-jobs-and-memory). The chosen programs run in the same lanes as in the full run, `IQLEB_TEST_LANES` included.

## Changed manifests

One manifest change is judged: a modified manifest of a crate, not the root one, whose only difference is in `[[test]]` and `[[bench]]` tables. An added, removed or edited table may have no other keys than `name`, `path` and, for a bench, `harness`. Comments and blank lines are ignored.

Such a table declares a target of its own crate. It cannot change dependencies, features or how another target is built, so dependents are not selected. These run:

- every test of the crate, its test programs without a recorded test included;
- every test with an incomplete recording, because it may start `cargo`;
- the tests of `xtask`;
- the tests that read the manifest.

Every other line that differs selects everything, and so does a manifest that is added or removed, or holds a multi-line string.

Dependency, feature, version and lock changes are not judged, for two reasons:

- Features are unified across the workspace, so one crate's edit can change how a shared dependency is built for all of them.
- `cargo metadata` joins the features of all platforms and dependency kinds, which hides such a change.

## An older map

The map does not have to be of the merge base. A test is selected if it executed the changed code when the map was recorded, so a selection hardly grows while `main` moves on; only a function that the map does not know yet selects through its callers.

An older map has these gaps:

- A test that only reaches the code since the recording is not selected. Only a run of every test finds what it would have found.
- New tests that `main` added since the recording run if the change edits their file, or if another test of the same program is selected.
- A file that `main` renamed selects its readers only after the next recording.

### Measured accuracy

The measurement compared a map more than 60 merges old, with two clean-ups of over 900 files among them, against a complete new recording of 17,982 tests. It used complete selections, as `--wide` and every change that at most 1,000 tests execute have them.

Those tests executed 34,784 functions that the old map knows:

- For 96.7 % of these the old map selects every test that now executes them, and for all but one at least one such test.
- A defect that makes one random executing test fail is missed in 0.4 % of the cases, one that makes three fail in 0.1 %.

### What `--wide` adds

`--wide` runs all of these:

- every test that executed the change, however many;
- every test with an incomplete recording;
- the tests of `xtask`;
- for a `.rs` file in a `src/` folder, the documentation tests.

It also compares what `main` changed since the recording. The tests of a function are selected as well in these cases:

- `main` added to it a call that leads to the change;
- `main` added or edited it, and it names a changed file, also through a constant;
- `main` added to it a call of a helper function that names a changed file, also through a constant;
- an unchanged call in it now means another function, because `main` changed an import, an alias, a constant or a macro, removed a function of that name, or added one that takes its place, such as an override of a trait's method.

The search goes by name, so it selects much more: a change to one function that selects 70 tests selected 1,571 two merges after the recording and about 14,000 after 60.

### What `--wide` does not follow

`--wide` does not follow six cases:

- `main` changed only a condition, or a value in a test, so that a test now takes an old path into the changed code;
- `main` made a test read a file whose name the code puts together from parts or gets through two helper functions, and the change edits that file;
- `main` made a test read a file that the test already named through a helper function without reading it, and the change edits that file;
- `main` changed a type, so that an unchanged call now reaches a method of the same name on another type, or gave a type its own method in place of a trait's, or changed its own `const fn` that an unchanged constant calls;
- `main` added a call that does not spell out what it calls: a method name passed to a macro that builds the call, or a method written in an `impl` of a type alias and called by the type's own name;
- `main` updated a dependency, and a test takes another path because of it.

A map of the merge base has none of these gaps. One case is not followed with any map: a name that `unstable_use!` now exports from another module.

## Recording again

Every recording adds to the history of `main` for good: 0.7 MB between two recordings a day apart, and a complete map when the file starts again. So do not record for one change. Record again when many functions have become unknown to the map or many tests are new, for example once a month.

`record` starts from the present map and traces only the tests that changed since then. It needs a clean work tree, `strace` and `rustup component add llvm-tools`, and puts its own build in `target/test-map`; delete that folder afterward. The compiler wrapper of the recording build is a `bash` script, because `dash` drops environment variables with a hyphen in their name, such as `CARGO_BIN_EXE_<program>`.

## Checking the choice

A test that fails in the full run of a change, and that `test-map list --wide` does not name outside [these cases](#what---wide-does-not-follow), is a defect of this tool. Add a case to `xtask/src/impact/tests/` that shows it, and fix the rule. Do not narrow the full run by this map.
