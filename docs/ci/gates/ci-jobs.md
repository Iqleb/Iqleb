# CI jobs and static gates

Part of [CI gates](../gates.md). This page describes the CI jobs `changes`, `ci-ok`, `msrv`, `supply-chain`, `python-mockdata` and `docs-lint`, and the gates `merge-check`, `api-surface`, `closure-copies`, `registration`, `alloc-lint`, `module-graph`, `unused-deps`, `unused-pub`, `test-hygiene` and `conflict-markers`. It also covers the diff skips of the full preflight and comment-only source diffs.

## `changes` — the planner

The `changes` job classifies the diff of a pull request and decides which downstream jobs run. The logic is in [`scripts/ci/classify-changes.mjs`](../../../scripts/ci/classify-changes.mjs), not in the workflow file, and [`scripts/ci/classify-changes.test.mjs`](../../../scripts/ci/classify-changes.test.mjs) tests it on its own.

The job feeds the changed file paths on standard input, one per line. If standard input has not ended within 5 seconds, the script exits non-zero with an error instead of waiting indefinitely or classifying a partial list. Pipe the list in from a command that exits.

The job writes these outputs to `$GITHUB_OUTPUT`:

| Output | Description |
|---|---|
| `rust` | Boolean gating the Rust compiler and test matrix. |
| `frontend` | Boolean gating the GUI build, linter, and smoke tests. |
| `windows_package` | Boolean gating the Windows sparse package verification job. |
| `workflows` | Boolean gating `workflow-lint` (`actionlint`). |
| `supply_chain` | Boolean gating `cargo xtask deny`. |
| `mockdata` | Boolean gating Python mockdata pytest execution. |
| `msrv` | Boolean gating the MSRV compatibility check. |
| `agent_config` | Boolean true when agent configuration changed. It gates no job. |
| `docs_only` | Boolean true only when every changed path is provably plain documentation or a release fragment. |
| `release_fragments` | Boolean true when `docs/changes/*.md` fragments are touched. |
| `rust_os`, `rust_parts` | JSON arrays: the systems and parts of the `rust` job for this event ([table](../public-repository.md#what-runs-when)). |
| `changed_files` | Multiline list of the changed files, without deleted ones, passed down to `docs-lint`. |

A change under `.github/` can change how any job runs, so it sets `rust`, `frontend`, `windows_package`, `workflows`, `supply_chain` and `msrv` to `true`.

### Fail-open semantics

The classifier fails open, because a missing check is a silent gap in verification, while an unnecessary check only costs runtime:

- If a run is neither a pull request nor in the merge queue, or its diff is empty, all booleans except the two below are `true` and the full pipeline runs.
- When the diff cannot be read, the job fails, and `CI` with it.

`docs_only` and `release_fragments` fail closed to `false`. `docs_only` turns on the documentation route of the fast preflight, and `release_fragments` the release-fragment step of `docs-lint`. A shortcut is never assumed without proof.

### Coarse globbing for Rust

The `rust` output is deliberately broad. Any change turns it on, agent config (`.agents/`, `.claude/`, `.codex/`, `scripts/agent-hooks/`, `AGENTS.md`) included, unless it is plain prose, a release fragment or part of the standalone `tools/mockdata/**` package. Two kinds of document turn it on as well:

- a document that Rust code reads (`RUST_READ_DOCS`);
- a document that the change deletes or renames.

Test fixture trees such as `core/tests/fixtures/**` and `data/test_datasets/**` are never prose, even a Markdown fixture.

`xtask` tests read non-Rust files directly, among them:

- `generated_frontend_formats_are_up_to_date` validates `src/formats.generated.ts`.
- `linux_install` runs `scripts/linux/install.sh` and `uninstall.sh`.

Skipping the Rust checks on a frontend-only diff would therefore bypass the tests that keep the two languages in step.

### Package and test narrowing

The script also prints the fields below. `ci.yml` does not use them: its `rust` job narrows through the [test map](../test-map.md). The [change-impact classifier](#change-impact-classifier-shadow) reads `rust_packages` only for an empty path list, which names every package.

`rust_packages` holds the changed Cargo packages, their transitive reverse dependencies and always `xtask`.

`test_targets` narrows the Test step of `iqleb-core`, and only when every path in the diff is a test source under `core/tests/`:

| Changed path | Selected targets |
|---|---|
| `core/tests/roundtrip_props.rs`, `core/tests/roundtrip_props/*.rs` | `roundtrip_props` |
| The root file of another `[[test]]`, or a `.rs` file directly in the folder of the same name | That target |
| Any other `core/tests/*.rs` file, a module of an `integration*.rs` registry | The registry binaries that hold it, or all eight when none does |
| Any other path | `[]`, which runs every target |

The eight registry binaries are `integration`, `integration_text`, `integration_archives`, `integration_columnar`, `integration_spreadsheets`, `integration_documents`, `integration_markup` and `integration_media` ([Core test binaries](../../contributing/workflow/testing-and-placement.md#core-test-binaries)).

Adding a path never narrows the run. The paths that run every target include:

- `core/src/**`, because every target links the library and `release_warnings` compiles all of it;
- `core/tests/common/**`, fixtures, datasets, fuzz corpora, manifests, `Cargo.lock`, the toolchain and workflows;
- documentation and release fragments, because a path classified as prose can still be a test input, such as a Markdown fixture.

[`classify-changes.test.mjs`](../../../scripts/ci/classify-changes.test.mjs) checks every emitted name against `core/Cargo.toml` and each target's module tree, so a new `[[test]]` target also needs its name in the classifier's `CORE_TEST_TARGETS`.

`runners` is `ubuntu-latest` alone with `--draft`, otherwise the three systems.

## `ci-ok` — the required check

`ci-ok`, which GitHub shows as `CI`, is the only status check that the GitHub branch protection rulesets require. It is declared with `if: always()`.

- It passes only when every job passed, or was skipped because the `changes` job reported that the change does not need it.
- It fails on a failure, a cancellation or any other skip.

`scripts/ci/workflow-rules.test.mjs` fails when a job is missing from `needs`, or when a job's condition and this check differ.

Requiring individual jobs, such as `rust`, would permanently block documentation-only pull requests, where those jobs are skipped.

## `msrv` — the compiler floor

The MSRV job enforces the `rust-version = "1.90.0"` declaration in the root `Cargo.toml`. It runs `cargo check --workspace --locked --all-targets` on toolchain `1.90.0`.

It does not run `clippy` or `rustfmt`: older toolchains reject current lint configurations for reasons unrelated to compiler compatibility.

The job runs on Ubuntu and Windows, not on macOS:

- The floor is currently set by tauri 2.12 (`tauri-runtime`, `tauri-runtime-wry`, `tauri-utils` and `tray-icon` declare 1.90.0), a dependency of `src-tauri/Cargo.toml` on every platform.
- macOS runners bill at a 10x multiplier, and no macOS crate declares more than the floor.

`cargo xtask preflight --msrv` runs the check locally; it is opt-in. The `xtask` unit test `msrv_policy_holds` asserts that all workspace members inherit the workspace `rust-version`.

## `merge-check` — the merged-tree lint check

`cargo xtask merge-check` is a local gate, not a CI job. It merges a head into `origin/<base>` in a worktree of its own, runs the lint-class steps there and reports which failures the head introduces. Run `cargo xtask merge-check [<pr-ref>] [--base <branch>]`; the head defaults to `HEAD` and the base to `main`. [Checking the merged tree](../solo-maintainer-policy.md#checking-the-merged-tree-with-merge-check) covers its use, `--pr-body` and `--bisect`. It checks the host platform only and never replaces the full preflight.

### Worktree and steps

The command creates a detached worktree for the run at `<git common dir>/merge-check-<pid>-<n>` on `origin/<base>`, after it removes the worktrees that dead runs left. There it runs `git merge --no-commit --no-ff <pr-ref>` and then the steps, with the caller's `CARGO_TARGET_DIR` (default `<repo>/target`):

- `alloc-lint`, only when the merge changes a path under `core/src/` or `iqleb-image/src/`
- `fmt`
- `clippy`
- `clippy-features`
- `ipc-contract`
- `frontend-formats`
- `site-data`
- `agent-skills`

The worktree is removed on every path. The primary worktree, index and branch are not touched.

The commands come from the constants in `xtask/src/preflight/steps.rs` and `xtask/src/ipc_contract.rs`; the preflight steps also run `FRONTEND_FORMATS_CHECK_ARGS`, `SITE_DATA_CHECK_ARGS` and `AGENT_SKILLS_CHECK_ARGS`. The arguments of `alloc-lint` are in `xtask/src/merge_check/plan.rs`. A unit test fails when the commands or the step names drift from the full or fast profile; for `alloc-lint` and `site-data` it checks only the name.

Without `--tests` or `--full` the command never runs `cargo test`. [While `main` is red](../../contributing/workflow/verification-and-delivery.md#while-main-is-red) has the rule for a red `main`.

### Artifacts in the shared target directory

The worktree's artifacts never pass for the checkout's in the shared target directory (`cargo_command` in `xtask/src/merge_check/exec.rs`).

- Every cargo step except clippy runs under a pass-through `RUSTC_WORKSPACE_WRAPPER`. On Unix it is `/usr/bin/env`; on Windows it is `iqleb-rustc-wrapper.exe` in the target directory, a copy of the running `xtask.exe` written at the start of each run. The wrapper gives the hashed artifacts of the workspace crates file names of their own.
- The artifacts of two crates carry no hash: `iqleb-shell-ext` and the `iqleb` library of `src-tauri`, both `cdylib`. On Windows the workspace binaries carry none either. The wrapper makes cargo rebuild these on each side's next build, so one `merge-check` costs the checkout a rebuild of those two crates and a relink of `xtask`.
- The clippy steps append `--cfg=iqleb_merge_check_tree` to the lint arguments. The checkout's next clippy run then sees a changed `CLIPPY_ARGS` and lints the workspace crates again.

[Differential evidence](../../contributing/workflow/evidence-and-sweeps.md#differential-evidence) has the mechanism.

### Introduced and inherited failures

A failing step runs again on the pristine base, after `git merge --abort`. When the head is already contained in the base there is no merge, and every failure is `inherited`.

- A failure is `inherited` when every diagnostic also occurs on the base with at least as many occurrences. A diagnostic is the message, file and source line; for rustfmt it is the file and the changed line.
- Any other failure is `introduced`, including when nothing parsable was printed or the base passes.
- `ipc-contract`, `frontend-formats`, `site-data` and `agent-skills` print no source span. Each is keyed by its step name and the first line it prints, with the worktree path removed, so the same `ipc-contract` drift on the base is `inherited`.
- A test run with a failure that no `FAILED` line names is `introduced`, even when every named failure also occurs on the base, and also when the base run crashed too. Examples are a test binary killed by a signal or ending with another exit status than 101, also after its results are printed, more `N failed` results than named tests, or a killed cargo.

The `clippy`, `clippy-features` and `ipc-contract` steps run with `--keep-going` on both trees, so the compared diagnostic lists are complete. [How a failure is judged](../../contributing/workflow/verification-and-delivery.md#how-a-failure-is-judged) states the limits.

A step that fails with no failing id, such as a build that dies on a full disk, prints `introduced <step>` or `inherited <step>`. Below it come the last 20 lines of its output. For a cargo step they end with `cargo exit code: <n>`, or `cargo exit code: none (killed by a signal)`. A spanless generator step never takes that line as its failure key.

Every failing step also prints `  log: <path>`. The file `<git common dir>/iqleb-merge-check-<step>.log` holds the step's full output on the merged tree and on the base. The next run that fails that step overwrites it, as do a `--bisect` prefix run and a concurrent run that shares the git common dir.

### Exit codes of `merge-check`

| Code | Meaning |
|---|---|
| 0 | Nothing introduced |
| 1 | Something introduced |
| 2 | Conflict |
| 3 | Could not run, also for invalid arguments; or nothing introduced, but the [selected tests](#selected-tests) did not run |

A run on one head whose tree checks exit with 0 records HEAD and BASE in the marker file `iqleb-merge-check-<key>.txt`. `cargo xtask pr-evidence` reads it to accept a moved base: its `Base lag` line shows `merge-check passed: yes`.

### Selected tests

`--tests` is opt-in. It adds the steps `tests` and `tests-targets` after the lint steps, in the same worktree. They cover the test modules whose files either side changed since the merge base (`xtask/src/merge_check/select.rs`). Both run `FULL_TEST_ARGS` of `xtask/src/preflight/steps.rs`, never `-p`, plus:

| Step | Added arguments |
|---|---|
| `tests` | `--test` for each of the eight `integration*` binaries of `core` and for `integration_xtask`, `--lib --bins` when a unit test module is selected, then `-- <module>::` for each module |
| `tests-targets` | `--test <name>` for each selected target |

When either side changed `Cargo.lock`, a `Cargo.toml`, `rust-toolchain.toml` or `.cargo/config*`, the command instead runs the whole workspace with `FULL_TEST_ARGS` as the `tests-deps` step and prints `tests: whole workspace (dependency change)`.

A changed source path on either side also selects tests through two tables in `xtask/src/merge_check/select.rs`:

- `SOURCE_TARGETS` lists the standalone `core` targets and module filters for `core/src/write/` and `core/src/read/`. For example, `core/src/write/ods.rs` selects `roundtrip_props`.
- `READER_TARGETS` lists them for single readers, such as `core/src/read/parquet`, and adds a fixed set of targets and filters. Its entries replace the `core/src/read/` entry of `SOURCE_TARGETS`, unless a path under `core/src/read/` that no entry of `READER_TARGETS` covers changed too.

A listed test that lives in a registry is a module filter of the same entry. A unit test fails when a listed name is neither a `[[test]]` of `core/Cargo.toml` nor a registered module. The listed tests count toward `MAX_MODULES`.

The command prints one of these lines when it does not run a selection:

| Line | When |
|---|---|
| `tests: not run (...)`, exit 3 when nothing is introduced | More than `MAX_MODULES` (60) modules are selected, or the target directory has no `integration_documents-*` test binary. Only the tests of `core` build that one, while an `integration*` binary also comes from other crates. After a dependency change a cold target directory prints this line too, never `tests: 0 selected`. |
| `tests: 0 selected (source change under core/src/ without a mapped target)` | Nothing is selected and a `.rs` file under `core/src/` changed. This is not a pass. |
| `tests: 0 selected` | Nothing is selected otherwise |

A unit test fails when a `.rs` file under `core/tests`, `cli/tests`, `core-formats/tests`, `iqleb-image/tests` or `xtask/tests` maps to no filter or target.

#### Retry of a failing test

A failing id, without the ` - should panic` ending that libtest prints, runs once more with `--exact` on the merged tree. There is no retry, and the first run stands, when it has failures that no `FAILED` line names:

- more `N failed` in its `test result:` lines than named ids;
- more `test failed, to rerun pass` lines than failed results, as from a crashed test binary;
- a `cargo exit code:` line other than `101`, the code of a normal test failure, as from a cargo killed by a signal or terminated;
- cargo's `process didn't exit successfully:` line, printed for a test binary that ends by a signal or with another status than 101, even after it printed its `test result: FAILED`.

A retry that passes keeps the first run's failure unless each id that ran again has its own whole-name `test <id> ... ok` line in the retry's output (` - should panic` allowed before ` ... ok`) and no `FAILED` line. An id that matched no test, such as a doc-test id whose spaces make `--exact` match nothing, or that was only `ignored`, is therefore never covered by another id that passes in several binaries.

After the retry the step runs on the base, and each id prints `introduced: <id>` or `inherited: <id>`.

### Batches

`--batch <pr-head-sha>...` (`xtask/src/merge_check/batch.rs`) merges every head into the same worktree with `git merge --no-ff --no-verify` under the identity `iqleb-merge-check <merge-check@iqleb.invalid>`. It runs the step list once and runs a failing step again on the pristine base (`git checkout --detach --force <base sha>`) for the `inherited` or `introduced` verdict.

The step list is the lint-class steps above plus `test-hygiene` (`batch_steps` in `xtask/src/merge_check/plan.rs`). Two options add tests and cannot be combined:

- `--tests` adds the union of the selections of all heads.
- [`--full`](../solo-maintainer-policy.md#the---full-option) adds the tests of four crates, one step each for `core` (`--tests`, so no doc tests), `iqleb-image`, `cli` and `xtask`. The tests of the other workspace crates, the frontend, fuzz smoke, GUI smoke and Windows are not run.

Heads are resolved to commits first:

- A head that is not available locally is fetched from `origin`. When the fetch fails, the command stops with exit 3.
- A duplicate head, the same commit under any name, is refused.
- A head already in `origin/<base>` is skipped with a `skipped <sha>` line.

A conflict prints `batch conflict: <sha> with <earlier sha or origin/<base>> in <files>` and exits 2, the code of a conflict with one head.

`test-hygiene` is a node step that `cargo_step` runs through `run_program("node", ...)`, not cargo. Its failure lines (`path:line: <rule>: <text>`) are keyed one per line as `error: test-hygiene: <line>` and listed under `introduced test-hygiene`. It prints `PASS|FAIL test-hygiene (<n>s)` like the other steps, and a `--bisect` run repeats it on each prefix.

`--expect-tree <sha>` (7 to 64 hex digits) compares the abbreviated or full tree with `origin/<base>^{tree}`. It exits 0 when they match and 1 when they differ.

## Full preflight diff skips

`cargo xtask preflight` (full profile) skips a step only when every path that differs from `origin/main` (including deletions and untracked files) is on that step's allow-list in `xtask/src/preflight/diff_skip.rs`. An unlisted path, an empty diff or an unreadable diff runs everything, and `--all-steps` runs everything. The `docs-lint`, `deny`, `other-platform` and `mockdata` steps read a list without deleted and untracked files, so such a file does not count as a changed path for them.

| Step | Skipped when every changed path is |
| --- | --- |
| `fmt`, `clippy`, `ipc-contract` | a `*.md` under `docs/` or at the root (except `THIRD-PARTY-NOTICES.md`, which the desktop builds compile in), or under `scripts/`, `.agents/`, `.claude/`, `.codex/`, `.githooks/`, `.github/`, `tools/` |
| `clippy-features`, `fuzzing-build` | the same, plus `xtask/` except, for `fuzzing-build`, the code that runs it (`xtask/src/preflight/shared_graph.rs`, `cargo_step.rs`, `steps.rs`) |
| `test-workspace` (replaced by `--bin xtask --test integration_xtask`) | the same as `clippy-features`; the Rust tests that read a changed doc then run as `test-doc-readers` |
| `typecheck` | docs, tooling other than `scripts/gui-smoke*`, `scripts/png-diff*`, `scripts/e2e/checks.mjs` and `.github/`, or under `core/`, `cli/`, `iqleb-image/`, `bench/`, `addons/`, `addon-runner/`, `addon-author/` |
| `frontend` | the `typecheck` list, plus `core-formats/`, without the files of `PAGE_TEST_READS` ([files read](#files-that-frontend-and-gui-smoke-read)) |
| `gui-smoke` | the `typecheck` list, plus `core-formats/`, without `docs/design/accessibility-table.md` ([files read](#files-that-frontend-and-gui-smoke-read)). It also skips when `frontend` skips |
| `independent-readers` | anything except a path that `touches_independent_readers` names (the ODT writer, the image PDF code, the reader tests and their helpers), or the code that runs the step (`xtask/src/preflight/shared_graph.rs`, `cargo_step.rs`, `steps.rs`) |
| `other-platform` | anything except a `.rs` file, a `Cargo.toml`, `Cargo.lock` or `rust-toolchain.toml` |
| `api-surface` | anything except a path under `core/src/`, `core-formats/src/` or `iqleb-image/src/`, `core/Cargo.toml`, `docs/architecture/library-api-surface.tsv`, `scripts/api-surface.mjs` or `xtask/src/api_surface*`, or the code that runs the step (`xtask/src/preflight/shared_rustdoc.rs`, `cargo_step.rs`, `steps.rs`) |
| `alloc-lint` | anything except a `.rs` file under `core/src/` or `iqleb-image/src/`, `.agents/policy/alloc-lint-allowlist.txt`, or `xtask/src/alloc_lint*` |

`src/**`, `src-tauri/**`, `public/**`, `THIRD-PARTY-NOTICES.md`, `package.json`, lockfiles, `Cargo.toml`, `Cargo.lock`, `rust-toolchain.toml`, `data/**` and every other path are on no list of the steps `fmt` to `gui-smoke`.

Two of these steps cover more than one build:

- `fuzzing-build` also compiles every `core/fuzz` target.
- `clippy-features` also lints `iqleb-core` alone with default features, the build without `unstable-api` that a library caller gets. It then builds the documentation of that crate with `RUSTDOCFLAGS="-D warnings" cargo doc -p iqleb-core --no-deps --locked`.

These steps have rules of their own:

- `docs-lint` is skipped, apart from `--skip docs-lint`, only when the diff holds nothing but deleted or untracked paths, is empty or cannot be read.
- `mockdata` runs for a change under `tools/mockdata/` or `data/test_datasets/`, for an unreadable diff and with `--all-steps`. Without `uv` on `PATH` it is skipped.
- `deny` runs for a changed `Cargo.toml`, `Cargo.lock` or `deny.toml` and with `--all-steps`. An unreadable diff skips it.
- `msrv` runs only with `--msrv`.
- `node-script-tests` runs only the suites that `node scripts/ci/node-suites.mjs --run selected` picks for the diff.
- The early `node-modules` check runs unless `typecheck`, `frontend` and `gui-smoke` all skip, so a diff-safe skip of all three skips it too.
- The early `other-platform` refusal and `third-party-notices` are described under [Early checks](../local-preflight.md#early-checks).

A table-driven unit test lists one path per class for every step. Another feeds frontend inputs to `scripts/ci/classify-changes.mjs` and fails when `isFrontendInput` accepts a path that a frontend step would skip.

### Documents and the narrowed `test` step

When every changed path is on the `test-workspace` list, the `test` step is narrowed to the tests of `xtask` (`--bin xtask --test integration_xtask`). A `test-doc-readers` step then runs the Rust tests that read a changed doc, listed in `DOC_READERS` in `diff_skip.rs`.

The check that converts every `.md` file in the repository (`core/tests/markdown_tree_bound.rs`) reads no named doc, so a docs-only diff skips it.

### Files that `frontend` and `gui-smoke` read

`frontend` also runs for a file outside `src/` that a page test reads: `PAGE_TEST_READS`, which holds `DESIGN.md`, `docs/design/` and the engine files whose reasons, refusals, slide objects and subtitle codes the interface puts into words. `gui-smoke` also runs for `docs/design/accessibility-table.md`, which it compares with the controls of every screen.

`scripts/ci/classify-changes.mjs` has the same list. `xtask/src/preflight/page_test_reads_tests.rs` compares both lists with the relative paths in `src/**/*.ts(x)` that lead out of `src/`, so a new `../` read of a file the step would skip fails until it is listed. It does not see a path that starts with `/` or one built in code, such as `path.resolve(...)` or `readFileSync("core/...")`.

A `gui-smoke` step that finds no browser (`node scripts/gui-smoke-chrome.mjs` exits 1, `$CI` unset) is a `SKIP` with that reason, never a `PASS`. `xtask/src/preflight/tests/gui_smoke_browser.rs` pins the decision and `scripts/gui-smoke-chrome.test.mjs` pins the browser layouts.

### A proven move (`--moved-only`)

`cargo xtask preflight --moved-only <proof-file>` replaces the workspace `test` by `cargo test --workspace --no-run` with the full test's flags. The narrowed test of `xtask` still runs. The proof file is the saved output of `node scripts/move-proof.mjs`, run with `--list-old` and `--list-new` on `cargo test -- --list` saved at base and head. All of these must hold:

- The proof has a `TEST LISTS: LISTS-IDENTICAL` line and ends `MOVE PROOF: IDENTICAL`.
- Its `--base` is the merge base with `origin/main`, and its `--head` resolves to `HEAD`.
- The work tree is clean.
- Every changed path is a `.rs` file that the proof names, or a path that cannot affect the test.
- The `other-platform` step runs, because the test compile covers only the host OS. Its gate (target and linker present, no `--skip other-platform`, no `--allow-skip other-platform`) is computed first and reused. A `Skip` or `Fail` gate prints `other-platform skipped (<reason>)` and runs the full `test`.

A different proof, a proof without the list line, a stale base or head, a dirty tree or an unnamed changed file prints the reason on standard error and runs the full `test`.

The step line reads `test: moved-only [proof <sha>]` and passes only when that compile succeeds. It is a run step, not a `[diff-safe]` skip. The proof's list check compares the test names, not a second build.

The proof ignores `use`, `mod` and visibility prefixes, so a move that changes behavior through a `static` initialization order or a `cfg` gate is not caught; `clippy --all-targets` still compiles every test target. The run time of a `--moved-only` preflight has not been measured.

`xtask/src/preflight/moved_only_tests.rs` covers each refusal, `moved_only_other_platform_tests.rs` the `other-platform` fallbacks and `moved_only_compile_tests.rs` a clean compile, a failed compile and the summary line.

### Output and lanes of the `test` step

A passing `test` step prints `PASS  test  (<total>s: build <b>s, run <r>s)` and up to five `slowest: <binary> X s` lines (`xtask/src/preflight/step_timing.rs`, described under [A passed `test` step](../solo-maintainer-policy.md#a-passed-test-step)). `pr-body-check` reads only the `PASS  test` prefix and `HEAD`, and has a test for these lines.

On a host without `CI`, the full `test` step runs the test binaries in lanes after the same build (`xtask/src/preflight/test_lanes.rs`, see [Test lanes](../host-resources.md#test-lanes)). A serial lane holds the heavy and the timed binaries, beside a pool sized from available memory. The serial path is used when fewer than two lanes fit.

| Setting | Effect |
|---|---|
| `IQLEB_TEST_LANES=0` | The serial path |
| `IQLEB_TEST_LANES=<n>` | One pool of n |
| `IQLEB_TEST_LANES=report` | The same lanes, with the [lane report](../host-resources.md#lane-report) |

A binary that fails in a lane runs again alone, and the step still fails, with a `rerun alone:` line per binary in the summary.

### Change-impact classifier (shadow)

[`scripts/ci/change-impact.mjs`](../../../scripts/ci/change-impact.mjs) is one expected-job plan for local preflight steps and hosted `ci.yml` jobs. It is in shadow mode: it decides nothing, the full run and the skip rules above stay authoritative, and no workflow reads it.

`node scripts/ci/change-impact.mjs plan --base origin/main` prints the plan as JSON: selected steps with the path and family that selected each, excluded steps, hosted jobs, path families, Rust packages, `iqleb-core` test targets and Node suites.

The command loads `change-impact.mjs`, `classify-changes.mjs` and `write-access.mjs` from the `--base` revision, not from the branch. A base without them selects everything.

#### What the plan selects

The plan expands to everything for:

- a missing or empty diff;
- an unrecognized path;
- verification tooling (`scripts/`, `xtask/`, `.github/`, `.githooks/`, `.agents/`, `.claude/`, `.codex/`, any `AGENTS.md` or `CLAUDE.md`);
- manifests, lockfiles, toolchain and build configuration.

It always selects `node-script-tests`, `docs-lint`, `conflict-markers`, `test-hygiene`, `module-graph`, `test-registry`, `lock-packages`, `network-crates` and `third-party-notices`. The `node-script-tests` step narrows its suites itself; the plan has the hook `selectNodeSuites` for that selection, which the `plan` and `record` commands do not set, so they report `all`. Only `scripts/bench-merge.mjs` sets it.

The narrowed families are the `FAMILIES` table in the script: datasets, shared fixtures, mockdata, formats and generated files, locales, bundled notices, frontend, desktop, the design pages, the engine files a page test reads, Rust, the API surface list and prose. Prose selects `test`, because Rust tests read many documents. Any path under `core/`, `core-formats/` or `iqleb-image/`, the crates the independent-reader tests compile, adds `independent-readers`. Renames count both paths. A step that no changed path's family requires is excluded with that reason.

Rust packages and `iqleb-core` test targets are not narrowed. Rust tests read files that other packages own (`core-formats/tests/csp_guard.rs` reads `src-tauri/tauri.conf.json`), and Cargo dependencies do not show those reads. The log compares whole steps, so it could not record such a miss.

#### Shadow log and misses

After its steps the full profile appends one record to `target/impact-shadow.jsonl`: head SHA, changed paths, selection, step outcomes, `misses` (an excluded step that failed) and `gaps` (an excluded step with no pass or fail, so nothing was compared). It never changes the exit status. The log is per clone and is lost with `target/`.

A recorded miss makes every family in that diff expand to everything until the base revision's rules select the missed step for those paths. An unreadable log line expands everything until the log is removed. Fix a miss with the rule change and a case in [`change-impact-replays.json`](../../../scripts/ci/fixtures/change-impact-replays.json).

One head SHA in ten, chosen by hash, is marked `sampled` when the plan excludes something, and the run prints its coverage gaps. Nothing starts a full comparison run by itself; a maintainer approves its budget and starts it by hand. `--all-steps` lifts the diff skips for a comparison by hand; `msrv`, `deny`, `mockdata` and host-only steps keep their own rules and stay gaps.

#### Shared records

A record with a miss, or of a sampled head, is also posted as an `IMPACT-SHADOW` comment on the issue that `RECORD_ISSUE` in the script names. `plan` and `record` read those comments beside the local log, so a miss in one clone quarantines its family in every clone.

- Only the first line of a comment counts, and only from an account with write access to the repository. A failed lookup of that access counts as GitHub not being reached.
- An unreadable record expands the plan to everything.
- Sharing needs `gh` and an `origin` that is this repository.
- When GitHub cannot be reached the plan uses the local log alone, and a failed post is not repeated. This is acceptable only while the plan is advisory: before promotion an unread or unposted record must expand the plan.

#### Replay cases

The replay cases cover PDF image embedding, an image PDF layout change, a dependency bump, a mixed reader change, a rename, documents and sources read across families and packages, a helper the ODT writer calls and seeded cross-family failures. They check the selection only; no old tree was rebuilt and run.

The plan has no miss on these cases. The authoritative `independent-readers` skip rule misses helpers that the ODT writer calls outside `odt_write`, such as `core/src/rich_content/odt/lists.rs`. It also misses `core/src/image.rs`, `core-formats/src/model.rs` and the fixtures under `iqleb-image/tests/support/`, which the cases hold as well.

## `api-surface` — the recorded public surface

`cargo xtask api-surface` fails when the public surface of `iqleb-core` differs from [`docs/architecture/library-api-surface.tsv`](../../architecture/library-api-surface.tsv). It is a step of the full preflight, so the `checks` part of the `Rust` job in `ci.yml` runs it too. After a wanted change of the public surface, [regenerate the list](#api-surface-failures-and-skips).

### What `api-surface` runs

1. `cargo rustdoc --locked -p iqleb-core --lib` under `RUSTC_BOOTSTRAP=1` with `--output-format json --document-hidden-items`, once with `--features unstable-api` and once with default features. The output goes to `<CARGO_TARGET_DIR or target>/api-surface` as `full.json` and `preview.json`. In the full preflight on Unix the dependencies come from the [shared target folder](../host-resources.md#one-build-for-several-steps).
2. `node scripts/api-surface.mjs full.json --check <list> --preview preview.json`.

`--json <file> --preview-json <file>` compares two existing files and builds nothing. `--list <file>` names another list.

In the preflight the step runs only when the diff against `origin/main` touches one of the paths in the [table](#full-preflight-diff-skips); any other diff skips it as `[diff-safe]`. `--all-steps` runs it.

### `api-surface` failures and skips

The command fails with exit 1 when:

- a public path, its kind, its public fields or variants, its non-blanket trait impls or its `doc-hidden` or `cfg` flag differs from the list (the differing rows are printed with `-` and `+`);
- the default build reaches a path that is not tagged `keep`, or lacks one that is;
- `cargo rustdoc` fails to compile the crate.

To accept a wanted change, regenerate the list and tag the new rows, as [the review page](../../architecture/library-api-review/surface-and-gate.md#how-the-list-was-made) shows.

It prints `SKIP api-surface - <reason>` and exits 0 when:

- the JSON cannot be built because the registry cache is missing offline or the compiler refuses the flags. The reason is taken from cargo's message (`UNBUILDABLE` in `xtask/src/api_surface.rs`);
- the list was made with another rustdoc JSON `format_version` (exit 3 of the script).

Of the build failures, only a failed download, a registry that cannot be updated and a compiler that rejects the flags are skips. Cargo's `failed to get` is not one, because a broken path dependency prints it too.

In the preflight such a skip is a `SKIP  api-surface` line without `[diff-safe]`. `api-surface` is one of the required steps of `cargo xtask pr-evidence`, so the verdict reads `NO (steps skipped: api-surface)`.

The check does not catch a changed function signature, field type or constant value: the list records names and shapes, not types.

### `api-surface` cost

With two jobs and a target directory that has no `api-surface` folder yet, the first build took 189 s and the second 6 s. The folder holds check metadata of the dependencies, about 2 GiB. In the full preflight on Unix it holds only the two JSON files and the `rustdoc.sh` wrapper.

The preflight's free-disk floor does not add this folder. The step runs after the first check and before the one ahead of `test`, so that second check sees the space the folder takes.

### `api-surface` tests

- `xtask/tests/api_surface.rs`: a pass, a new path, a gated path the default build reaches, a skip. On Unix, with a stub `cargo` on `PATH`, also the two builds and their flags, a missing registry cache as a skip, a compile error as a failure, the three outcomes in the preflight summary, and the three commands of `clippy-features` in order.
- `xtask/src/api_surface/tests.rs`.
- `xtask/src/preflight/tests/api_surface_step.rs`: a pass, a skip and a failure of the check become that outcome of the step, and a skipped step builds nothing.
- `api_surface_is_skipped_unless_a_surface_input_changed` and `a_skipped_api_surface_step_is_refused_unless_it_is_diff_safe`.
- `scripts/api-surface.test.mjs`: the comparison itself.

## `closure-copies` — one conversion pipeline, not one per test closure

[`scripts/ci/closure-copies.mjs`](../../../scripts/ci/closure-copies.mjs) keeps the conversion pipeline from being compiled once per closure. When the entry points of `iqleb-core` pass the caller's `impl FnMut(Progress)` type down the whole pipeline, each progress closure a test passes compiles a private copy of it. Built that way, the `integration` test binary held 422 copies of `convert_guarded` ([cause and figures](../host-resources.md#sandbox-resources)).

`node scripts/ci/closure-copies.mjs --binary <test executable> --max <count>` lists the symbols of one built `iqleb-core` test binary with `nm -C --defined-only`. `nm` (GNU binutils or LLVM) must be on `PATH`.

The script counts the distinct `iqleb_core` functions instantiated with a closure type of the test crate, the crate the binary is named after (`integration` for `integration-<hash>`). A function counts once however many closures instantiate it, so the count stays put as tests are added. A generic callback or writer that reaches the pipeline again adds every function it reaches.

### `closure-copies` verdicts

| Exit | Verdict | When |
|---|---|---|
| 0 | `PASS` | The count is at or below `--max` |
| 1 | `FAIL` | The count is above it (the functions are listed); the binary holds no `iqleb_core` symbol (a stripped binary, or not an `iqleb-core` test binary); or the binary cannot be read or `nm` cannot run or fails |
| 2 | None | Usage error |
| 3 | `SKIP` | A Windows executable (it starts with `MZ`), whose symbol names are in its PDB, which the check does not read. A `SKIP` is never a pass |

### Where `closure-copies` runs

The full preflight runs the `closure-copies` step right after the pass of the `test` step that builds `integration` together with `integration_text` and `integration_archives`, the first of the [`HEAVY_TEST_PASSES`](../host-resources.md#build-jobs-and-memory), and before the next pass starts. It asks cargo for that binary with the same arguments plus `--message-format=json`, which builds nothing, and checks the `iqleb-core` one against `MAX_FUNCTIONS` in `xtask/src/preflight/closure_copies_step.rs`.

| Summary line | When |
|---|---|
| `SKIP  closure-copies  — not on a Windows host: ...` | On Windows |
| `SKIP  closure-copies  — the test step built no iqleb-core integration binary` | The `test` step is skipped, narrowed to the tests of `xtask`, or failed before that pass |
| `SKIP  closure-copies  — --skip closure-copies` | With that flag |

`cargo xtask pr-evidence` does not require the step, so its skip on Windows or after a narrowed `test` step leaves the verdict alone. Its `FAIL`, like any other, and an explicit `--skip closure-copies` make the verdict `NO`.

### The recorded maximum

The maximum is 29, the count in the `integration` binary built in WSL2 Ubuntu with Rust 1.97.0 and the dev profile (`integration-81f36fad75969c99`, 251,952,168 bytes). The same build with entry points that pass the closure type down counted 575 (`integration-378e757a11a41564`, 2026-11-28).

- Eight of the 29 are the seven public functions of `core/src/convert/entry.rs` and `archive::pipeline::repack`, which take the caller's closure and pass it on as `&mut dyn`.
- The rest are generic helpers that tests call with a closure of their own, with their inner closures: `convert::pipeline::pipelined` and `inline`, `batch::map_parallel`, `ResourceArbiter::map` and `Credits::claim`. A closure added inside one of them adds one.

Raise the maximum only for a function that a test must instantiate with its own closure, and say why in the pull request. A progress callback or writer of the pipeline goes below the public function as `&mut dyn`.

### `closure-copies` tests

- [`scripts/ci/closure-copies.test.mjs`](../../../scripts/ci/closure-copies.test.mjs): generic arguments, test-crate closures at any depth, the count, a stand-in `nm`, each verdict and the usage.
- `xtask/src/preflight/tests/closure_copies_step.rs`: the step's place and skips, the cargo arguments, the executable it picks from cargo's messages, and that it runs after the pass that builds `integration` and before the next.

## `registration` — core test targets in the classifier

This is a step of the fast profile only. It lets the pre-commit gate catch a `[[test]]` target in `core/Cargo.toml` (`autotests = false`) that is missing from `CORE_TEST_TARGETS` in `scripts/ci/classify-changes.mjs`. It runs two checks (`xtask/src/preflight/fast.rs`):

1. `node --test --test-name-pattern='CORE_TEST_TARGETS matches' scripts/ci/classify-changes.test.mjs`, which takes about 0.15 s.
2. `crate::test_registry::check()`, the `cargo xtask gen-test-registry --check` comparison of the committed `core`, `cli`, `iqleb-image` and `xtask` test registries against their files.

The step runs when a staged path is one of these (`touches_registration` in `xtask/src/preflight/diff_skip.rs`):

- `core/Cargo.toml`, `cli/Cargo.toml`, `iqleb-image/Cargo.toml` or `xtask/Cargo.toml`;
- a path under `core/tests/`, `cli/tests/`, `iqleb-image/tests/` or `xtask/tests/`;
- `scripts/ci/classify-changes.mjs`.

An empty stage or a merge runs it too. Otherwise it prints a staged-path `SKIP` whose text names every one of those paths.

The full profile has no `registration` step. Its `node-script-tests` step runs the whole `classify-changes.test.mjs` suite when the [suite selection](../gates.md#suites-that-a-change-can-affect) names it. It runs the same registry comparison as its own `test-registry` step after `alloc-lint`, skipped only by `--skip test-registry`, so a `<dir>/mod.rs` test module missing from its registry fails the full preflight even when a commit bypassed the gate.

`xtask/src/preflight/registration_skip_tests.rs` pins the list membership, the skip rule and text, and that the pattern selects an existing test. `xtask/src/test_registry/tests.rs` pins that a missing directory module fails the comparison.

## `alloc-lint` — raw allocation sizes in the readers

`alloc-lint` is a step of both `cargo xtask preflight` profiles, and `cargo xtask alloc-lint` runs it alone. The fast profile, and so the pre-commit gate, runs it only when a staged path is a `.rs` under `core/src` or `iqleb-image/src`, the allowlist or `xtask/src/alloc_lint*`, and otherwise prints a staged-path `SKIP`. An empty stage or a merge runs it too.

It fails when `core/src` or `iqleb-image/src` gains a `with_capacity`, `vec![x; n]`, `reserve`, `resize`, `read_exact`, `read_to_end`, `repeat`, collected range or `zeroed` whose size is none of these:

- a literal;
- a `const`;
- a bounded `min`;
- a call to a `charged_*` helper.

A site listed in `.agents/policy/alloc-lint-allowlist.txt` is accepted. The allowlist only shrinks: an entry with no matching site fails, and the file cannot grow without a `# growth: #<issue>` line.

The recognition rules, the test-code exemptions and the entry format are in [The alloc-lint check](../local-preflight.md#the-alloc-lint-check).

## `module-graph` — every `.rs` file has a root

`module-graph` is a step of both `cargo xtask preflight` profiles. It is never skipped by path, because `rustc` says nothing about a file that no `mod` reaches, and a test in it never runs.

For every workspace member it walks `mod`, `#[path]`, `#[cfg_attr(.., path)]` and `include!("..")`, ignoring comments and strings, from these roots:

- `src/lib.rs`, `src/main.rs` and `build.rs`;
- `src/bin/`, unless `autobins` is `false`;
- `tests/`, unless `autotests` is `false`;
- each `path = "….rs"` of its `Cargo.toml`.

It fails and lists every `.rs` file under the member's `src/` or `tests/` that nothing reaches. Declare such a file with `mod` or delete it. The step does not see a module that only a macro expansion declares.

The code is `xtask/src/module_graph.rs`, with tests in `xtask/src/module_graph/tests.rs`.

## `unused-deps` and `unused-pub` — nothing declared and unused

`cargo xtask unused-deps` and `cargo xtask unused-pub` (`xtask/src/unused.rs`) read the tracked and untracked `.rs` files and `cargo metadata --locked --offline --no-deps`. They build nothing and need no network or extra tool.

They are not preflight steps of their own. Two tests of `xtask` run them on the repository, and every full preflight that runs `test` runs the `xtask` tests, also when it narrows `test` to them. Run a command by hand for a quick answer after removing code or a dependency.

Both compare names. A dependency that shares its name with a local module can pass, and so does a `pub` item that shares its name with any other identifier, that only a test uses, or that only calls itself. `pub` fields and enum variants are not checked.

### `unused-deps`

`unused-deps` covers every workspace member. `core/fuzz` is not a workspace member, so its dependencies are not checked.

A dependency counts as used when a path in the member's own code starts with its name (`some_dep::x`, `use some_dep;`, `extern crate some_dep;`). Comments, strings, variables and `crate::some_dep` do not count.

| Kind of dependency | Where it must be used |
| --- | --- |
| Normal | `src/` |
| Build | `build.rs` |
| Dev | Any file except `build.rs` |

`KEPT_DEPENDENCIES` lists the dependencies that are declared on purpose without a use:

| Member | Dependency | Why it stays |
| --- | --- | --- |
| `iqleb` (`src-tauri`) | `url`, `cookie`, `field-offset`, `pin-project-lite`, `tao` | version floors, see the [dependency policy](../../engineering/dependency-policy.md) |
| `iqleb-shell-ext` | `windows-core` | the `#[implement]` macro of `windows` expands to `windows_core` paths |

An entry whose dependency is used or no longer declared fails the check, so the list cannot go stale. A new entry needs a row here.

### `unused-pub`

`unused-pub` covers `src/` of the four internal crates `iqleb`, `iqleb-bench`, `iqleb-cli` and `xtask`, whose `pub` items are not a library interface. It reports an unrestricted `pub` item that is named nowhere else in the repository's Rust code, which `rustc` does not report for a library crate. A `pub use` of the item is not a use. Items behind `#[cfg(windows)]` are covered on every host, because the check reads text.

A use that exists only inside a string, such as `format!("{NAME}")` or `#[serde(default = "name")]`, or only through a renaming `pub use a::name as other;`, is not seen, and the item is reported. Make such an item `pub(crate)`: `rustc` then checks it exactly.

## `supply-chain` — the `deny.toml` gate

The `supply-chain` job enforces dependency security, license policy, banned crates and source hygiene. It runs `cargo xtask deny` (`xtask/src/deny.rs`), which delegates to `cargo-deny`, and uses a dedicated `supply-chain` cache bucket.

It is gated on changes to a `Cargo.toml`, `Cargo.lock`, `deny.toml` or a file under `.github/`.

`cargo xtask deny` runs the same check locally. It fails with the install command when `cargo-deny` is missing or older than the pin; a newer version only prints a warning.

### The pinned `cargo-deny`

The job installs a pinned prebuilt `cargo-deny` via `taiki-e/install-action`, which checks the tarball against the sha256 in its manifest. The version is named in four places, so bump all four together:

- `INSTALL` in `xtask/src/deny.rs`;
- `.github/workflows/ci.yml`;
- `.claude/hooks/session-start.sh`, which installs the version into `$HOME/.cargo/bin` whenever `cargo-deny --version` reports any other;
- the install command in `CONTRIBUTING.md`.

`cargo test -p xtask` fails when any of the last three differs from `INSTALL`.

The hook's download is pinned too. `CARGO_DENY_SHA256` in `.claude/hooks/session-start.sh` holds the sha256 of that release's `x86_64-unknown-linux-musl` tarball, and the hook warns instead of unpacking or installing a download that does not match it. No test checks that value, so a version bump replaces it with the new tarball's `sha256sum`, confirmed against the release's `.sha256` asset.

### Settings in `deny.toml`

- `unsound = "all"` relies on the pin. From cargo-deny 0.19, the default scope lets `unsound` advisories in transitive dependencies pass, and releases before 0.19 reject the key.
- `unused-ignored-advisory = "deny"` fails on an `ignore` entry that matches no crate. A dependency bump that drops an ignored advisory from the graph, such as a Tauri upgrade that moves gtk-rs past glib 0.18, deletes the entry in the same pull request.
- `unused-allowed-license = "deny"` fails on a `[licenses] allow` entry that no crate in the graph uses. A dependency bump that removes the last crate under a license deletes that license's allowance in the same pull request.
- `git-fetch-with-cli` is not set, and `cargo test -p xtask` fails if it is. cargo-deny fetches the RustSec advisory database with the `git` CLI, so git's proxy and CA settings apply, and it fetches only this way since 0.19.1.

## `python-mockdata` — the one non-Rust, non-frontend job

The `python-mockdata` job validates the mock data generator in `tools/mockdata/`, an independent Python package (`tools/mockdata/pyproject.toml`). It uses `astral-sh/setup-uv` to manage an isolated Python 3.11+ environment and runs `uv run --project tools/mockdata --locked pytest`.

It is gated on changes under `tools/mockdata/**` and `data/test_datasets/**`. A change to the committed datasets also sets `rust=true`, because Rust integration tests consume them directly.

### Local overlap experiment

Full preflight runs `mockdata` after `gui-smoke` by default. Set `IQLEB_PREFLIGHT_MOCKDATA_OVERLAP=1` to run it beside `node-script-tests` instead. It is a local experiment with no paired timing evidence, so it stays opt-in. It applies only when all of these hold:

- The run has `--all-steps`, and neither step is skipped. An absent `uv` still skips `mockdata` with its usual reason.
- The host has at least 16 logical CPUs, more than 16 GiB of memory and at least 8192 MiB free. A size that cannot be read counts as too small.

A run that asks for the overlap without `--all-steps`, or that fails one of the resource checks, prints `mockdata overlap not used: <reason>` and keeps the default order.

`gui-smoke` starts only after both steps have finished, so it never runs beside either. The output of `mockdata` is held until the Node suites end and is then printed under `=== mockdata output ===`, and each step keeps its own verdict.

The two steps share no state that matters. `uv run` writes `tools/mockdata/.venv`, `__pycache__` and `.pytest_cache`, all ignored by git, so the suites that list the checkout do not see them. The pytest tests write under their own temporary directories and only read `data/test_datasets/sample` and `scripts/corpus/producers.expected.json`. The remaining risk is CPU contention: the Node runner already uses all but one logical CPU, and some suites wait on deadlines.

To judge the overlap, compare the preflight wall time and both step times with and without the variable on the same commit and idle host, more than once. To roll back, unset the variable.

## `docs-lint` — the fast documentation gate

The `docs-lint` job gives feedback on documentation without the compiler matrices. It runs whenever the `changes` job succeeds; its lint step is skipped when there are no changed files to lint. When `release_fragments` is true, the job also compiles `xtask` and runs `cargo xtask release-notes` to validate the towncrier-style fragments in `docs/changes/`.

The gate never validates external URLs; the weekly `links.yml` does.

### `docs-lint` input

[`scripts/ci/docs-lint.mjs`](../../../scripts/ci/docs-lint.mjs) takes paths as arguments (`node scripts/ci/docs-lint.mjs <paths>...`) or on standard input.

| Input | Behavior |
|---|---|
| Arguments | A missing, exempt or non-documentation file is an error |
| Standard input | A missing path or a directory is an error too. Lines that are not documentation or are exempt are skipped, and standard error says how many (`docs-lint: skipped N input line(s) ...`) when that number is not zero. Empty input is an error |

Exempt are `docs/archive/` and `CHANGELOG.md`. The command exits 0 when it finds nothing and 1 on any finding or error.

Without arguments, standard input must reach EOF within 5 seconds, or the command exits non-zero with an error. Pass paths as arguments or complete the producer to resolve it.

Callers pass names exactly as git stores them (`git diff --name-only -z`, never git's quoted `\303\251` form) and leave deleted paths out (`--diff-filter=d`). `cargo xtask preflight` refuses a changed path that contains a newline, which one-per-line standard input cannot carry.

### Prose hygiene

The script checks UTF-8 encoding, LF line endings, a trailing newline, no trailing whitespace, and that links between documents and their anchors are valid. It also refuses two headings with the same anchor in one document, and a document under `docs/` that no other file under `docs/` links to (`docs/README.md`, `docs/changes/` and `docs/archive/` excepted).

### Document paths in code

For each path on standard input that is not documentation, every `docs/**/*.md` path its text names must exist (`<file>: names '<path>', which does not exist`). Markdown files, everything under `docs/`, `scripts/ci/fixtures/` and `scripts/ci/*.test.mjs` are not checked, nor is a deleted file.

[`illustrative-doc-paths.txt`](../../../scripts/ci/illustrative-doc-paths.txt) lists the made-up paths that are allowed. It is read from the checked repository, so a pull request can add an entry.

`xtask/tests/doc_path_refs.rs` applies the same rule and list to the whole tree in the preflight, so it also finds a document that was deleted while code still names it.

### Path and table claims

These checks cover a changed `docs/**/*.md` outside fenced blocks (rule 18 of the [resolver brief](../../contributing/resolver-brief.md#rule-18-every-name-in-a-doc-or-where-else-exists)). They live in [`scripts/ci/path-claims.mjs`](../../../scripts/ci/path-claims.mjs), shared with `pr-body-check`.

A backticked token looks like a repository path when it has a `/` and an extension of `.rs .md .mjs .py .ts .tsx .toml .json .yml .txt`, optionally followed by `:<line>`. It has no whitespace, `*`, `<`, `{`, `(`, `)`, and no `:` before the line number, so a URL is never a path. Such a token must:

- exist relative to the repository root or to the doc, or be the tail of a tracked path (`read/mod.rs` for `core/src/read/mod.rs`), otherwise `<doc>:<line>: path '<token>' does not exist`;
- with a `:<line>`, name a file with that many lines, otherwise `... has only <n> lines`;
- stay inside the repository. A path that resolves outside it (a `..` climb out of the repository, an absolute path) is refused as `path '<token>' is outside the repository` and is never read. A symlink is resolved first, so one that points outside the repository gets the same refusal and a dangling one is `does not exist`.

Fenced blocks follow CommonMark. A run of three or more backticks or tildes, indented up to three spaces, opens a fence; a backtick run has no backtick after it on its line. A run of the same character at least as long closes the fence, and an unclosed fence runs to the end of the doc.

A line with "the table below" needs a table row after it outside a fence, otherwise `<doc>:<line>: 'the table below' is not followed by a table`. A mention inside double quotes or backticks is skipped.

### Issue numbers

In a changed `docs/**/*.md`, each `#N` is looked up in an offline source of truth (also rule 18). Fenced blocks, backticked text, link targets, links to `http(s)` URLs and bare URLs are left out. A number is known when one of these names it:

- a `docs/changes/issue-<n>.md` file name;
- a git log subject or body of `origin/main` or `HEAD`, each that resolves, so a branch's own commits count;
- any other tracked `.md` file. The checked doc does not vouch for itself.

| Unknown number | Result |
|---|---|
| Below 1 | A finding |
| Above both the highest number in the git log and every number in the other tracked `.md` files | A finding: `<doc>:<line>: issue #N is above the highest number in the git log (#H)`. The second condition keeps the short history of the public repository from raising findings |
| Any other | A `REVIEW <doc>:<line>: issue #N is in no git log subject ...` line on standard error, because a follow-up issue that was never merged cannot be proven offline |

A REVIEW line never changes the exit status. A number that is unknown in several places prints one REVIEW line, at its first place, ending `(and K more places)`, so a run over many docs lists each unknown number once. A repository without git history has no highest number, so it prints only REVIEW lines for numbers from 1 up.

Write a number from another project in backticks (`` `#82433` ``), and also a hex color made of digits.

### "See" references to headings

A line with `see "<heading>"`, `see the "<heading>" section` or ``see `<heading>` section`` needs that heading's slug (`headingSlugs`) in the same doc or in another doc of the same invocation, otherwise `<doc>:<line>: 'see "<heading>"' names no heading in this doc or the changed docs`. A line that also names a `.md` file or a `dir/name` path is skipped.

A replay of the issue-number and "see" checks on 1677 non-archive docs gave 11 findings, among them 4 external issue numbers, one color and 3 `see` references to headings in another doc. With those fixed it gave 205 REVIEW lines.

The tests of these checks are in `scripts/ci/docs-lint.test.mjs`.

## `test-hygiene` — no host-dependent test added

[`scripts/ci/test-hygiene.mjs`](../../../scripts/ci/test-hygiene.mjs) refuses three kinds of added test line that pass on a fast host with much memory and fail on another:

- a wall-clock assertion, such as `elapsed < 20s` on a test that takes 19.55 s alone;
- a platform-specific test with no `cfg`, such as `sh -c "ulimit` on Windows and macOS;
- a large test that follows the host memory.

The rules and the allowlist are in [`ci.md`](../../ci.md#test-hygiene).

### `test-hygiene` input and output

`node scripts/ci/test-hygiene.mjs [--base <ref>]` reads `git diff -U0 --no-renames <ref>...HEAD -- '*.rs'` (default `origin/main`; a deleted file has no added line). It reads the text of each changed file from `HEAD` with one `git cat-file --batch`, plus one `git grep` per parent directory for the `mod` declarations. `--staged` reads `git diff --cached` and the index. Only added lines are judged, so a line already on the base is never reported.

| Exit | When | Output |
|---|---|---|
| 0 | Clean run | `test-hygiene: <n> changed Rust file(s) checked` |
| 1 | A finding, or a stale or malformed allowlist line | One `path:line: <rule>: <added line>` line per finding on standard output, then the allowlist lines: `<allowlist>:<n>: allowlist: <reason>` and `<allowlist>:<n>: stale-allowlist: <path>:<snippet>` |
| 2 | Any other argument | The usage |
| 2 | A base that does not resolve | `test-hygiene: cannot read the diff against <ref>: <git message>; <fix>` |
| 2 | A `git cat-file` that fails, instead of judging the files unread | `test-hygiene: cannot read the changed files with git cat-file: <git message>` |

[`resolver-selfcheck`](pr-and-script-gates.md#resolver-selfcheck) turns each line into a `REVIEW test-hygiene:` item.

In a merge, `--staged` keeps only the lines that differ from both parents (`git diff --cached` against `HEAD` and against `MERGE_HEAD`), so the lines a merged branch brings are not judged again. `git merge` that commits by itself runs the pre-merge-commit hook before it writes `MERGE_HEAD`, so the gate then reads the whole staged diff and can print lines of the other branch. Finish the merge with `git commit`, or start it with `git merge --no-commit`.

### Where `test-hygiene` runs

- `cargo xtask preflight` runs it as the `test-hygiene` step, with `--staged` in the fast profile and `--base origin/main` in the full profile, and so with `--merged`. Only `--skip test-hygiene` skips it, never a diff-safe or docs-only rule.
- `cargo xtask merge-check --batch` runs it as its `test-hygiene` step (`node scripts/ci/test-hygiene.mjs --base origin/<base>` on the merged commit). `merge-check` with one head does not run it: its merge is uncommitted, so `HEAD` is the base and the diff is empty.

### `test-hygiene` cost

The cost is linear in the changed text. The lexer keeps running state per block (no rescans), the attribute walk is a prefix table, and a size is evaluated in a window of 200 characters around its match. With every `.rs` file of the repository treated as added the script takes about 5 s.

The timing tests in `test-hygiene.test.mjs` feed 40,000 test functions, 50,000 lines in one open function, 100,000 attribute lines, 200,000 nested parentheses and 100,000 open braces. Each has a limit of 15 s of the scanner's own CPU time, user plus system, which a `--import` probe prints when the scanner exits. The scans take 0.2 s to 1.0 s on a laptop; quadratic code exceeds the limit by minutes.

The limit is not wall-clock time, because the same scans took up to 8 times longer on the clock (1.3 s to 10.3 s) beside 96 busy processes.

### `test-hygiene` tests and replays

[`scripts/ci/test-hygiene.test.mjs`](../../../scripts/ci/test-hygiene.test.mjs) builds throwaway git repositories from real lines of each kind and one accepted counter-example per rule.

Two replays ran the script over the diffs of 40 merged feature pull requests (`<merge>^1...<merge>^2`), on two bases. Each flagged three and found 37 clean:

- The first flagged two true wall-clock assertions, a 5 s bound and a 30 s bound, and one false alarm.
- The second flagged the same 30 s bound, the same false alarm and a 10 s bound.

The false alarm is six lines (`ods_ceiling.rs`, `ods_declared_size.rs`, `ods_staging_tests.rs`) that pass a test-local `budget` variable and a size to the code under test.

## `conflict-markers` — no committed merge-conflict marker

[`scripts/ci/conflict-markers.mjs`](../../../scripts/ci/conflict-markers.mjs) refuses a merge-conflict marker that a branch commits. Its main purpose is a file that a compiler never reads (Markdown, JSON, YAML, TOML, fixtures), but it checks every changed file.

### `conflict-markers` input and output

`node scripts/ci/conflict-markers.mjs [--base <ref>]` checks the files that `HEAD` changed against its merge base with `<ref>` (default `origin/main`; `git diff --name-only --no-renames -z <ref>...HEAD`), read from `HEAD`. `--staged` checks the files staged in the index (honoring `IQLEB_STAGED_INDEX`), read from the index. Files the branch did not change are never read, so a marker already on `origin/main` is not reported.

- A marker prints `path:line: conflict marker "<line>"`, and the script exits 1.
- Any other argument prints the usage and exits 2.
- A `--base` that does not resolve or has no merge base (a shallow clone) prints one `conflict-markers: cannot compute the changed files against <ref>: <git message>; <fix>` line on standard error and exits 2.

A marker is a line that is exactly seven `<` or seven `>` characters, optionally followed by a space and a label, as git writes them. A line of exactly seven `=` is also the underline of a Markdown setext heading, so it is reported only when the same file also has a seven-`<` line and a seven-`>` line. A trailing carriage return is ignored.

These files are skipped:

- a file with a NUL byte;
- a file over 4 MiB, with one `conflict-markers: skipped <path> (<size> bytes, over the 4 MiB cap)` line on standard error and the exit code unchanged;
- a file that cannot be read from the commit or index;
- any path listed in `.agents/policy/conflict-marker-allowlist.txt` (paths only, one per line, empty by default). List a document there that shows markers on purpose.

### Where `conflict-markers` runs

`cargo xtask preflight` runs it as the `conflict-markers` step, with `--staged` in the fast profile and `--base origin/main` in the full profile. Only `--skip conflict-markers` skips it, never a diff-safe or docs-only rule. `.githooks/pre-commit` runs `--staged` before the comment-only shortcut, so a comment-only commit is checked too.

[`scripts/ci/conflict-markers.test.mjs`](../../../scripts/ci/conflict-markers.test.mjs) builds throwaway git repositories, including one that runs the real pre-commit hook.

## Comment-only source diffs

[`scripts/ci/comment-only.mjs`](../../../scripts/ci/comment-only.mjs) provides a verified fast path for prose-only comment edits in Rust files. Run it with:

```sh
node scripts/ci/comment-only.mjs --base origin/main --merged
```

An accepted result, which prints the passing clippy command, serves as complete evidence for the pull request; no tests, other builds, or manual checks are required.

| Option | Compares |
|---|---|
| `--base <ref> --merged` | `HEAD` with `<ref>`, which must be an ancestor of `HEAD`. The work tree and index must be clean |
| `--base <ref>` | The index and the work tree with `<ref>` |
| `--staged` | The index with `HEAD`, as the pre-commit hook runs it. It cannot be combined with the other two |

| Exit | Output |
|---|---|
| 0 | `COMMENT-ONLY PASS: <files>` |
| 1 | `COMMENT-ONLY INELIGIBLE: <reason>` on standard error. The change then needs the normal checks |
| 2 | The usage |

### What is accepted

The script accepts full-line `//` prose comments in tracked Rust files when `rustfmt --edition 2021` (the workspace edition) leaves every changed file unchanged. It runs `$RUSTFMT` when set, as `cargo fmt` does, and otherwise `rustfmt` from `PATH`; a missing or failing `rustfmt` rejects the diff.

It compares rustfmt's output with the file because `rustfmt --check` exits 0 on standard input even when it prints a diff. The repository keeps no rustfmt config, and a test enforces that, because the check forces LF output and would read a config only from the root.

### What is rejected

- `///` and `//!` documentation comments in every crate: they are attributes, so their position can break the build and their text can fail clippy's documentation lints.
- Changed comments that contain the bidirectional text controls U+202A–U+202E or U+2066–U+2069, which rustc denies in comments.
- Executable code changes, macro modifications, attributes, and generated file markers.
- A change to any Rust file whose name, ignoring case, matches a literal `include_str!` or `include_bytes!` target, because the including file compiles that text, comments and all. The name decides rather than the path because rustc resolves an include path from the outermost macro call site.
- Every diff, when the tree holds any other inclusion form, such as `include!` or a computed path, or an inclusion target outside the repository or not a tracked regular file. A `comment-only.test.mjs` case fails when the repository's own tree gains one.
- A changed file that uses a guarded source-location or inclusion macro (`line!`, `column!`, `file!`, `module_path!`, `stringify!`, `dbg!`, `include*!`). The script looks for them on a code view with inline and trailing comments removed, skipping string, raw-string and character literals, so `line!/*k*/()` is caught.
- A changed file whose `use` declarations import or rename a guarded name, such as `use core::line as ll;`.

A `macro_rules!` macro defined in another file that expands to `line!()` is not caught; that needs a whole-crate scan.

### Clippy in `--merged` mode

In `--merged` mode, the PR-evidence run, the script also runs the full preflight's clippy step, `cargo clippy --workspace --all-targets --locked -- -D warnings` (`$CARGO` when set), and rejects the diff when it fails. Deleting a comment can re-enable a lint that skips commented code, such as `collapsible_if` or `needless_else`, and which lints do so changes between clippy releases, so the classifier runs clippy instead of listing them. A test pins these arguments to preflight's. The staged pre-commit run stays build-free.
