# Local preflight and host checks

This page is part of the [CI architecture](../ci.md) documentation. It describes the local pre-commit gate, the full preflight, the platform checks, the replays and the allocation check.

Local checks are the fast inner loop. While the `Live checks` line of [Current Actions status](../ci.md#current-actions-status) names no check, they are also the merge signal. `cargo xtask preflight` has two profiles:

| Profile | Started by | Result |
|---|---|---|
| Fast | The [pre-commit hook](#the-pre-commit-hook), as `cargo xtask preflight --profile fast` | Commit-time development feedback. Its summary is not PR evidence |
| Full | `cargo xtask preflight`, or `cargo xtask preflight --merged` on a merged branch | The full local check, see [The full profile](#the-full-profile) |

`cargo xtask preflight` exits non-zero when a step ends in `FAIL`. A `SKIP` does not change the exit code. `cargo xtask pr-evidence` checks the saved summary of a full run against the final head and decides which skips it accepts, see [The saved preflight and `pr-evidence`](solo-maintainer-policy.md#the-saved-preflight-and-pr-evidence).

While the `Live checks` line of [Current Actions status](../ci.md#current-actions-status) reads `none`, a merge records its local evidence in a comment on the pull request, not in the PR body ([merging](../contributing/merging.md#test-the-merged-result)).

An agent starts a commit, like preflight, through `scripts/watch-command.mjs` as a background command, so that a hung gate is killed and reported instead of waited on. See [Watching long commands](../contributing/long-command-watch.md).

Preflight closes standard input for every step it runs. A gate started from a session that holds standard input open therefore cannot hang on a step that reads it.

## The pre-commit hook

`git config core.hooksPath .githooks` installs the hooks once per clone. `.githooks/pre-commit` runs these main checks in this order:

1. `node scripts/ci/staged-guard.mjs`, see [The staged guard](#the-staged-guard).
2. `node scripts/ci/conflict-markers.mjs --staged`.
3. `node scripts/ci/comment-only.mjs --staged`. A commit that only edits `//` comments in Rust files and that it accepts ([what is accepted](gates/ci-jobs.md#what-is-accepted)) passes here, without a build.
4. `node scripts/ci/light-commit.mjs`, see [Light commits](#light-commits). A commit that passes as a light commit ends here.
5. `cargo xtask preflight --profile fast` inside the build slot, see [The fast profile](#the-fast-profile) and [The build slot](#the-build-slot).

The hook hands preflight the absolute path of the index being committed as `IQLEB_STAGED_INDEX`, because `git commit <path>` and `git commit -a` commit a temporary index rather than `.git/index`.

Two other hooks belong to the gate:

- `.githooks/pre-merge-commit` runs the same hook for a `git merge` or `git pull` that creates a merge commit. A conflicted merge runs it once, through `git commit`.
- `.githooks/commit-msg` rejects a message that carries tool attribution, or that breaks the [withheld-issue policy](gates/pr-and-script-gates.md#withheld-hooks).

### The staged guard

`node scripts/ci/staged-guard.mjs` judges the staged files. `cargo xtask preflight --merged` runs the same checks over `origin/main...HEAD` with `--base`, so the verdicts match.

The guard refuses these added or changed files:

- A file over 1 MiB, unless `.agents/policy/large-file-allowlist.txt` lists it. The allowlist compares paths exactly and case-sensitively.
- A path with a directory named `target`, `target-*`, `node_modules` or `dist`, or a file named `target`, `node_modules` or `dist`.
- A file with one of the suffixes `.rlib .rmeta .so .dylib .dll .exe .pdb .o .a`.

Names are matched per path segment and without regard to case: `Target/`, `NODE_MODULES/` and `APP.EXE` are refused, and `tools/mockdata/mockdata/distributions.py` is not. The size limit applies to the blob that a path holds at the tip. With `--base`, a file grown past 1 MiB in a later commit is therefore refused, and one shrunk below it is accepted. These three rules do not judge deleted paths.

The guard also enforces the protected paths below and the locked tests of the test-writer handoff, which [PR and script gates](gates/pr-and-script-gates.md#staged-guard--locked-tests) describes.

#### Protected paths

`scripts/ci/protected-paths.mjs` enforces the protected paths, and `.agents/policy/changed-files.mjs` classifies them.

| Path | Refused unless |
|---|---|
| `CHANGELOG.md` | `IQLEB_RELEASE_COMMIT=1` is set |
| `Cargo.lock` | One of these holds: a `Cargo.toml` in the same change adds, removes or edits a dependency entry; the same change adds lines to `.agents/policy/advisory-lock-updates.txt` that name every bumped package for an advisory ([lock-only advisory fixes](../engineering/dependency-policy.md#checks-that-enforce-the-rule)); `IQLEB_RELEASE_COMMIT=1` is set |
| A generated file | One of its sources changes in the same commit |

Only the release procedure sets `IQLEB_RELEASE_COMMIT=1`. The guard then prints the files it let through.

The generated files and their sources are listed in `GENERATED_FILE_SOURCES` and the skill patterns of `.agents/policy/changed-files.mjs`:

| Generated file | Sources |
|---|---|
| `src/formats.generated.ts` | `core-formats/src/` |
| `website/data/formats.json` | `core-formats/src/` or `xtask/src/site_data.rs`. The release override waives this file for a release commit, which only stamps it |
| The generated skills | `xtask/src/agent_skills/` |
| `src/ipc.generated.ts` | `src-tauri/src/ipc_contract.rs`, or any file that defines a type or constant the contract embeds |

The files that define an embedded type or constant are:

- `core-formats/src/`
- `core/src/{types,inspect,stats,note,error}.rs`
- `core/src/convert/options.rs`
- `core/src/format/codec.rs` (`DEFAULT_ZSTD_LEVEL`)
- `core/src/rich_content/`
- `src-tauri/src/{lib,error}.rs`
- `src-tauri/src/commands/`
- the single files of the other types, such as `src-tauri/src/inputs/saving.rs`

`scripts/ci/repository-integrity.test.mjs` fails when the contract names a type or constant that no listed file defines. A new `InputFormat` or `NoteKind` variant therefore commits together with the regenerated `src/ipc.generated.ts`. `cargo xtask gen-ipc-contract --check` proves that the file is fresh.

A rename or delete of a source file counts as a change. A mode-only change does not.

#### Merge commits

For the protected paths, a merge commit is judged only on paths that differ from both parents, with two additions:

- The sources of a generated file count as changed when they differ from either parent. A regenerated `src/ipc.generated.ts` that combines contract changes from both sides therefore commits.
- A merged `Cargo.lock` that differs from both parents needs one of two things, unless the advisory lines or the release override above cover it. Either the dependencies in a `Cargo.toml` differ from both parents too, or each side has a reason since the merge base: a changed dependency or a change to this lock, with a changed dependency on at least one side.

### Light commits

A commit whose staged paths are all under `docs/` or `scripts/`, or are Markdown files at the top level, does not wait for the build slot. For such a commit, `node scripts/ci/light-commit.mjs` runs `test-hygiene --staged` and `docs-lint` on the staged files, after the `staged-guard` and `conflict-markers` checks that every commit gets. No other step of the fast profile reads such a file. The affected tests run [before the merge](../contributing/merging.md#what-a-merge-needs).

These take the fast profile instead:

- a `.rs` file
- `THIRD-PARTY-NOTICES.md`, which is compiled into the app
- `scripts/ci/classify-changes.mjs`, which the `registration` step reads
- a rename from another folder or a deletion in another folder
- a merge of anything other than `origin/main`, see [Merges of origin/main](#merges-of-originmain)
- an empty stage

The exit code of the script decides what the hook does next:

| Exit code | Meaning |
|---|---|
| 3 | The script checked the commit and it passed |
| 1 | A check failed |
| 0 | The commit needs the fast profile |

A broken script therefore never lets a commit through unchecked.

### The fast profile

The fast profile runs its quick checks and the typecheck before anything that compiles. When one of them fails, it skips clippy and the IPC contract steps, so a missing `node_modules` or a lint of the staged text costs seconds. The steps are:

| Steps | When they run |
|---|---|
| `fmt`, `agent-skills`, `agent-parity` | Skipped when every staged path is documentation |
| `frontend-formats`, `site-data` | Skipped for documentation and by the staged-path rule below |
| `docs-lint` | Only when every staged path is documentation |
| `conflict-markers`, `test-hygiene`, [`module-graph`](gates/ci-jobs.md#module-graph--every-rs-file-has-a-root) | On every staged set |
| `alloc-lint` | When a scanned path is staged, see [The alloc-lint check](#the-alloc-lint-check) |
| `registration` | When a path named below is staged |
| `typecheck` | When pnpm is available; skipped for documentation and by the staged-path rule |
| `clippy` | Skipped for documentation |
| `ipc-contract`, `ipc-contract-tests` | Skipped for documentation and by the staged-path rule |

When `agent-parity` fails, restore the missing shared fact in both paired agent files.

`registration` runs `node --test --test-name-pattern='CORE_TEST_TARGETS matches' scripts/ci/classify-changes.test.mjs` and the test-registry check. It runs when one of these is staged: the `Cargo.toml` of `core`, `cli`, `iqleb-image` or `xtask`, a path under one of their `tests/` folders, or `scripts/ci/classify-changes.mjs`. An empty stage or a merge in progress also runs it. See [the registration check](gates/ci-jobs.md#registration--core-test-targets-in-the-classifier).

#### Clippy at commit time

The `clippy` step runs workspace clippy without `--all-targets`. It then runs `cargo clippy -p <crate>… --all-targets --locked -- -D warnings` with each workspace crate that a staged `.rs` file belongs to, so a lint in a staged test file is refused at commit time.

With one staged test file in `core` and one in `src-tauri`, the workspace clippy takes 0.5 to 3.1 s on a warm worktree and the added call takes 4.8 s. The first such call in a worktree takes about 96 s, because selecting crates with `-p` builds dependencies once for that feature set.

#### The staged-path rule

The fast profile skips `frontend-formats`, `site-data`, `ipc-contract`, `ipc-contract-tests` and `typecheck` when every staged path is under `core/tests/`, `cli/tests/`, `xtask/tests/`, `xtask/src/`, `docs/`, `scripts/`, `.agents/`, `.claude/` or `.githooks/`. It then prints `SKIP <step> — no app or frontend path staged — fast-profile staged-path rule …`.

Paths in these folders that one of the steps reads always run the steps. They are listed as `STEP_READS` in `xtask/src/preflight/path_skip.rs`. Any other path, an empty stage or a merge in progress also runs them. A rename lists both paths, and a deletion lists the deleted path.

The full profile skips by path only as described in [Diff-safe skips](#diff-safe-skips). `cargo xtask pr-evidence` rejects a saved summary that skips `ipc-contract` or `typecheck` for any other reason.

#### Merges of origin/main

A merge of `origin/main` is judged by the paths that differ from `main` instead of by everything the merge stages, because `main` itself was checked before. This holds for the fast profile and for `scripts/ci/light-commit.mjs`. When the branch changes a `.rs` file, a `Cargo.toml` or a `Cargo.lock`, clippy also covers the test targets that `main` changed.

### The build slot

A commit that needs the fast profile runs it inside the host-wide build slot. `node scripts/watch-command.mjs --hold` takes the lock folder `~/.iqleb-heavy-lock` (or `$IQLEB_HEAVY_LOCK`) before cargo starts and frees it when cargo exits, so a commit waits while another session holds the slot.

- Start `git commit` without `--heavy`. A commit started under `--heavy` reuses that hold.
- `cargo xtask preflight` takes the slot itself when nothing around it holds it, and prints the owner while it waits. A `--merged` run whose diff [the comment-only classifier](#comment-only-branches) accepts does not wait.
- Start `merge-check`, a narrow `cargo test` and a mutation sweep with `--heavy`. A bare `cargo` call bypasses the slot.

See [Heavy slot](../contributing/long-command-watch.md#heavy-slot).

## The full profile

`cargo xtask preflight --merged` is the full local check for any diff that the [comment-only classifier](#comment-only-branches) does not accept. Before any step, `--merged` refuses to run when:

- `origin/main` cannot be resolved locally or is not merged into `HEAD`
- the working tree has uncommitted or untracked files
- [the staged guard](#the-staged-guard) refuses a file of the branch

Any full run also refuses to start when the free disk space is below the floor for its stages, see [Low disk](../contributing/workflow/developer-commands.md#low-disk).

`--skip <step>` skips one step by name and can be repeated. `cargo xtask preflight --help` lists the step names and every option.

The next four sections follow the order of the steps.

Preflight and the Stop-gate hooks read every changed-path list from git with `-z`, so a name with a non-ASCII character, space, quote, backslash, tab or newline reaches each step as its real name. A name with a newline fails `docs-lint`, because its standard input is line-based.

### Early checks

Before any build, a first group of checks runs that need no build output and take seconds:

- The `other-platform` refusal: a missing cross target or compiler on a dependency diff, or a toolchain probe that cannot start, see [The other-platform check](#the-other-platform-check). The cross-target clippy itself still runs last.
- `node-modules`: the `node_modules` folder exists. It runs when `typecheck`, `frontend` or `gui-smoke` is not skipped.
- `third-party-notices`: `gen-third-party-notices --check`. On a cold cargo cache its `cargo metadata --offline` fails, and the line names `cargo fetch --locked`, not stale notices.

When one fails, the run stops with its `FAIL` line and the summary, before `fmt` or the lanes start.

### Static and policy checks

These checks run next. When one fails, the run stops with its `FAIL` line and the summary before the lanes start:

- `fmt`, see [Formatting per package](#formatting-per-package)
- `docs-lint`, on every document changed against `origin/main` and the document paths that other changed files name
- `conflict-markers`
- `test-hygiene`
- `alloc-lint`
- `module-graph`
- `test-registry` (`cargo xtask gen-test-registry --check`)
- `deny`, see [the `deny.toml` gate](gates/ci-jobs.md#supply-chain--the-denytoml-gate)
- `lock-packages`, see [Checks that enforce the rule](../engineering/dependency-policy.md#checks-that-enforce-the-rule)
- `network-crates`, see [The network-crates check](#the-network-crates-check)

### The Cargo and Node lanes

The profile then runs two lanes at once. On a host with 16 GiB of memory or less, they run one after the other, see [Build jobs and memory](host-resources.md#build-jobs-and-memory).

The Cargo lane runs, in order:

1. `clippy`
2. `clippy-features`
3. `api-surface`, the public surface of `iqleb-core` against its [recorded list](gates/ci-jobs.md#api-surface--the-recorded-public-surface)
4. `test`, with [`closure-copies`](gates/ci-jobs.md#where-closure-copies-runs) on hosts other than Windows
5. `ipc-contract`
6. `msrv`, only with `--msrv`
7. `fuzzing-build`

The Node lane runs `typecheck` and `frontend` (`pnpm test` and `pnpm build`). It prints its captured output once it finishes, so the two logs never interleave.

When `clippy` or `clippy-features` fails, the Cargo lane stops after both have run, before `api-surface`, so a crate that does not compile is reported as a lint failure alone. When `api-surface` fails, the lane stops there. In both cases the run ends with the summary once the Node lane has finished, before `test`, `node-script-tests` or any later step.

Several steps select the packages and features of the `test` step so that they reuse its build, see [One build for several steps](host-resources.md#one-build-for-several-steps).

### After the lanes

These steps run after both lanes:

1. `node-script-tests`, the suites of the CI job of the same name
2. `gui-smoke`
3. `independent-readers`, see [Independent readers](../engineering/independent-readers.md#preflight)
4. `mockdata`
5. `pe-imports`
6. `other-platform`

`node-script-tests` and `gui-smoke` run one after the other, with no Cargo work running. Timing-sensitive script tests fail beside the Cargo lane, and Chrome starved by other work misses its CDP timeouts. The several browsers of `gui-smoke` also time out beside `node-script-tests`.

`mockdata` is the `tools/mockdata` pytest suite. It runs when `uv` is on `PATH` and `tools/mockdata/**` or `data/test_datasets/**` changed. Deleted and untracked files do not count as changed for this step. `--all-steps` or a diff that cannot be read counts as such a change. A `uv` that is there but cannot start fails the step with its OS error.

#### The gui-smoke browser

The output of `gui-smoke` is held back and printed under `=== gui-smoke output ===` once it has finished. `--skip frontend` skips `gui-smoke` too.

`gui-smoke` runs in a time zone where it is midday, so a run never crosses midnight, when "Today" turns into "Yesterday".

`gui-smoke` looks for a browser in this order:

1. `$CHROME`
2. Playwright's `chromium-<rev>/chrome-linux64/chrome` (and a `chromium` symlink to the binary) under `$PLAYWRIGHT_BROWSERS_PATH` or `/opt/pw-browsers`
3. a system Chrome

With none, preflight prints `SKIP  gui-smoke  — no Chromium found (set $CHROME to a browser binary to run it)`, and `pr-evidence` reports `steps skipped: gui-smoke` instead of accepting the run. With `$CI` set, a missing browser fails the step.

### Diff-safe skips

Before it starts, the full profile reads the paths that differ from `origin/main` (committed, uncommitted, deleted and untracked). For each step in [Full preflight diff skips](gates/ci-jobs.md#full-preflight-diff-skips) whose inputs no changed path can reach, it prints `SKIP <step> — only paths that cannot affect <step> changed vs origin/main [diff-safe]`. A path outside that table's allow-lists, an empty diff or a diff that cannot be read runs every step.

When only docs and tooling paths changed:

- The workspace test is replaced by the tests of `xtask` in the same build graph (`XTASK_TEST_ARGS` in `xtask/src/preflight/steps.rs`), and the summary shows `SKIP test-workspace`.
- A `test-doc-readers` step still runs the tests that read a changed doc.

`node-script-tests` runs only the Node suites selected for the diff. The merged gate narrows further for [inert contributor prose](#inert-contributor-prose).

For a run with such skips, `cargo xtask pr-evidence` prints `PREFLIGHT ON THE FINAL HEAD: yes (diff-safe skips: ...)`. `cargo xtask preflight --all-steps` runs every step regardless of the diff.

### Moved-only changes

`cargo xtask preflight --moved-only <proof-file>` replaces the workspace test by `cargo test --workspace --no-run` with the full test's flags. The tests of `xtask` still run. It is for a PR whose saved `move-proof` output carries `TEST LISTS: LISTS-IDENTICAL` and ends `MOVE PROOF: IDENTICAL` for the whole diff. The step line reads `test: moved-only [proof <sha>]`. [Full preflight diff skips](gates/ci-jobs.md#full-preflight-diff-skips) lists the other conditions.

### Feature-gated code

Some code compiles only under the `ts-export` feature of `iqleb` or the `fuzzing` feature of `iqleb-core`. Three parts of the preflight cover it:

- `clippy-features` runs clippy with both features.
- `ipc-contract` is the `gen-ipc-contract --check` freshness check. Preflight runs the generator that the test build made.
- The `test` step passes `--features iqleb/ts-export`, so the IPC contract suite runs in the same build as every other test instead of in a second `cargo test -p iqleb --features ts-export` pass.

`ts-export` adds only `ts-rs` derives and the `ipc_contract` module, and the feature-less clippy step still compiles `iqleb` without it.

`fuzzing-build` also checks the `core/fuzz` crate (`cargo check --manifest-path core/fuzz/Cargo.toml --bins --locked`), so every fuzz target compiles. No workflow runs the targets. `cargo xtask fuzz-smoke` runs them locally, see [Fuzz runs](../engineering/fuzz-runs.md#local-smoke-routine).

### Comment-only branches

A merged branch accepted by `node scripts/ci/comment-only.mjs --base origin/main --merged` needs only that classifier output. The classifier recognizes a supported prose-comment diff and runs the full preflight's clippy step, because deleting a comment can re-enable a lint. No other functionality checks, builds, typechecks, manual tests, or broad audit run.

### The running xtask.exe on Windows

Windows refuses to delete a running executable, and the `test` step relinks `xtask.exe`. On Windows, preflight therefore first renames its own running `xtask.exe` to `xtask-running-<pid>.exe` beside it and leaves a copy at the old path. The next command that does this deletes the leftover file.

These commands do the same:

| Command | Why it relinks `xtask.exe` |
|---|---|
| `cargo xtask merge-check` | Steps such as `frontend-formats` and `agent-skills` rebuild it from the merged tree |
| `cargo xtask test` | It runs `cargo test --workspace` |
| `cargo xtask gen-cli-docs` | It runs `xtask` again with the `cli-docs` feature |
| `cargo xtask test-map` | `cargo xtask test-map run` builds and runs the selected tests |

The file moves only when it lies inside the checkout it was started for or inside the target directory that cargo resolves for that checkout. That directory is `target_directory` from `cargo metadata --no-deps --offline`, so `CARGO_TARGET_DIR` and `build.target-dir` in any cargo configuration count.

An `xtask.exe` started for another checkout, as the tests start it, cannot be relinked by that run. Moving it would take the file away from every other process that starts it at that moment. For the same reason a target directory that does not exist yet does not count, and a `--help` or `-h` request never moves the file.

### Formatting per package

The `fmt` step of `preflight` and `merge-check` runs `cargo fmt -p <package> -- --check` once per workspace package, not `cargo fmt --all`. `--all` hands one `rustfmt` process the path of every target in the workspace, and on Windows one command line holds at most 32,767 characters. A workspace of 266 targets exceeds that in a checkout whose root path is about 80 characters long, such as a worktree under `.claude/worktrees/`. A workspace of 139 targets reaches it at about 200 characters.

To format by hand in such a checkout, run `cargo fmt -p <package>` per package. The Claude Code format hook (`.claude/hooks/fmt-rust.mjs`) formats only the package of each edited file for the same reason.

### The offline socket guard

On Linux the `test` step also runs the offline socket guard. It traces one CLI conversion per registered format family with `strace -f -qq -e trace=%network` and fails on any attempted socket call.

`strace` and permission to `ptrace` are Linux preflight prerequisites. The cloud session-start hook and the `rust` job of `ci.yml` install strace on Linux. Without them the test fails and names `IQLEB_ALLOW_NO_STRACE=1` as the knowing opt-out.

The opt-out makes the test return `ok` and print `SKIPPED, NOT A PASS`, which is visible only with `--nocapture`. Preflight and `pr-evidence` show that run as `ok`, so it is no evidence, and a PR's evidence run must not set it. See [Offline socket guard](../security/offline-socket-guard.md).

## Replays for reader changes

These commands are separate local checks. Preflight does not run them.

### Hostile replay

`cargo xtask hostile-replay [--reader <name>]` is the check for any change under `core/src/read`, `iqleb-image/src` or the memory budget. It converts generated hostile files through the release CLI under an address-space cap. It fails when an outcome differs from the recorded one, when the expected text is missing from the message, when the output exceeds the capture limit, or when the peak resident size or the wall time exceeds the bound of its case.

The replay itself takes about 20 seconds. The release build of `iqleb-cli` it needs takes about 14 minutes cold and a few minutes after a core change on a 4-CPU machine, and `--exe <path>` skips it. The replay runs on Linux, macOS and Windows, where it uses a job object with a process memory limit. See [Hostile replay](../engineering/stability/hostile-replay.md#hostile-replay).

### Damage replay

`cargo xtask damage-replay [--format <name>] [--budget <N>] [--seed <S>] [--exe <path>]` is the check for a reader change that may convert a damaged file with different values.

It flips one bit at a time in every small valid fixture under `core/tests/fixtures` (orc, parquet, arrow, dta, xpt, xlsx, xlsb, xls, ods; at most 64 KiB each) and converts to CSV with the release CLI under a 5 s limit.

| Result of a conversion | Report |
|---|---|
| The output differs from the unmutated conversion | `VALUE CHANGE <file> offset <n> bit <b>` with the first differing row |
| A crash, a panic or any exit that is not a refusal with an `errorKind` | `FAILED <file> offset <n> bit <b>` |
| A refusal or identical output | Passes |
| A change at an offset inside a value range derived from the fixture's own structure | Passes. `--accepted <file>` replaces those ranges |
| The 5 s limit is reached | Counted as timed out, not as a failure |

The default budget is 2000 mutations per file. The seed is printed, and the same seed gives the same digest line. See [Damage replay](../engineering/stability/status-and-replays.md#damage-replay).

### Producer replay

`cargo xtask producer-replay [--producer <name>] [--require-all] [--exe <path>] [--python <path>]` is the check for any change that adds a refusal or changes a limit of a reader.

It generates small and large files per producer and format with the producers installed: LibreOffice, pyarrow, reportlab, fpdf2, WeasyPrint, Chromium, Pillow and tifffile. It converts each through the release CLI under the budget in `scripts/corpus/producers.expected.json`. It fails when:

- a file listed as `converts` is refused or exceeds its resident-size or time bound;
- a file listed as `refused` (with its issue number) now converts, or ends in a crash instead of a refusal;
- the CSV output of a file marked `values` differs from the generated cell values, apart from the differences that the expectations file allows;
- a generated file is not listed in `scripts/corpus/producers.expected.json`.

A producer that is not installed prints `SKIPPED (not installed)` and fails only under `--require-all`. On a host that is not Unix, such as Windows, the command prints `SKIP producer-replay: <reason>` and checks nothing. See [Producer replay](../engineering/stability/status-and-replays.md#producer-replay).

## Inert contributor prose

`cargo xtask preflight --merged --affected`, which `merge-batch.mjs gate` runs, narrows the `test` step to the tests that the diff can affect ([test map](test-map.md)). It can also prove that the committed diff against its base is inert contributor prose (`xtask/src/preflight/inert_prose.rs`). It then skips the `test` step as `[diff-safe]` and runs `node-script-tests` as `node-suites.mjs --run prose`.

The proof needs all of the following:

- Every changed path is on the audited list. The list holds one guide, `docs/contributing/workflow/developer-commands.md`, modified as a regular file with no add, delete, rename or mode change.
- The worktree has no uncommitted or untracked file.
- No tracked non-Markdown file of the merged tree contains the guide's file name without its extension, so a reader that arrived on the base keeps the full selection. The exceptions are the rule's own two Rust files and the exact lines in `KNOWN_LINES`: a `Cargo.toml` comment, the list in `node-suites.mjs` and a workload of `scripts/bench-merge.mjs`.
- These parts are the same, in the same order, before and after: fenced and indented code, quotes, headings, and issue references. An issue reference is `#<number>` with any letters, digits or `_` that follow it, so a reference with a letter added is a different one.
- No version has frontmatter, an unclosed fence or a fence mark in the middle of a line, such as a fence that opens inside a list item.
- Outside fences and inline code, no version has anything that looks like an HTML tag or comment.

Anything else, including a diff that cannot be read or `--skip docs-lint`, keeps the selection described in [Diff-safe skips](#diff-safe-skips). Inline code is prose: these docs are not run.

`docs-lint`, `conflict-markers`, `test-hygiene`, the other static checks and the three integrity suites still run, as does any other selected suite that is not one of the three audited non-readers named below. `gate --full` (no `--affected`), `--all-steps` and `merge-batch.mjs sweep` do not use this rule and run every suite that it skips.

### Adding a guide

Trace the skipped suites to learn how they use the guide, search the tree for its name, and add it to `AUDITED_GUIDES` in `inert_prose.rs` and `PROSE_GUIDES` in `node-suites.mjs`. The name search cannot see a reader that walks every Markdown file. `--all-steps` is the check for that.

### What reads the guide

A trace of one edit of `workflow/developer-commands.md` shows that the three skipped Node suites (`pr-body-check`, `pr-body-sweep`, `pr-contract`) do open it:

- `path-claims.mjs` searches every committed doc for issue numbers, headings, paths and identifiers named by a PR body.
- `path-claims.mjs` also counts a file's lines for a `path:line` claim, and `pr-body-sweep.mjs` reads the files a mutation block names. A test doing either with this guide would have to name it, which the name search refuses.

The tests of these suites assert nothing about this guide's text. Headings and issue numbers must be unchanged here. An edit that adds or removes a word that such a test expects to be found, or not found, anywhere in the tree is not covered, and `--all-steps` is the check for it. No `xtask` test names the guide.

### Cost and rollback

On a Windows 11 laptop (Node 24.14, 2026-12-29) the six selected suites took 410 s, 409 s of it in `pr-body-check`. The integrity run takes 73 s. The time of the skipped `xtask` tests comes on top and was not measured.

For one run, `gate --full` turns the rule off. To remove the rule, revert the code that adds it: no saved state or configuration depends on it.

## The other-platform check

A merge that rests on one host's preflight does not check the other platform, so a Windows or Linux build, clippy or test break can go unnoticed until after the merge.

The full preflight therefore ends with an `other-platform` step: `cargo clippy --target <other OS> --workspace --all-targets --locked -- -D warnings`.

| Host | Checked target |
|---|---|
| Linux or macOS | `x86_64-pc-windows-gnu` |
| Windows | `x86_64-unknown-linux-gnu`, without the `iqleb` webview crate, which needs the GTK/WebKit system libraries |

The step follows the rule of [Diff-safe skips](#diff-safe-skips). It is skipped with `[diff-safe]` when no `.rs`, `Cargo.toml`, `Cargo.lock` or `rust-toolchain.toml` path differs from `origin/main`, and runs when the diff cannot be computed. For this step, deleted and untracked files do not count as changed paths. `--all-steps` always runs it.

### A missing target or compiler

When the rustup target or the C cross compiler is missing, the step prints `SKIP  other-platform — <reason>` without the `[diff-safe]` mark. The run still passes, but `cargo xtask pr-evidence` reads it as a skipped required step and prints `NO (steps skipped: other-platform)`, because the other platform was not checked. Name the skipped check in the pull request.

A missing target or cross compiler is a failure, not a skip, when the diff against `origin/main` changes `Cargo.toml`, a `*/Cargo.toml` or `Cargo.lock`. `core/fuzz/Cargo.lock` does not count, because the workspace does not build it. The step then prints `FAIL  other-platform — <reason>`, `cargo xtask preflight` exits non-zero and `cargo xtask pr-evidence` prints `NO (the saved preflight failed)`. A dependency bump is the change that breaks the other platform without touching a `.rs` file: a new version can change the signature of a function that only a test for the other platform calls.

`cargo xtask preflight --allow-skip other-platform` keeps the skip for an owner who cannot install the target or compiler. The line then ends `(allowed)`, and `pr-evidence` still prints `NO (steps skipped: other-platform)`, so the PR states the unchecked platform.

A target counts as missing when the probe finds no `rustc` (NotFound), when `rustc` exits non-zero, or when the library folder that `rustc` names for the target does not exist. For the `typecheck` step of the fast profile, pnpm counts as missing when the repository root has no `package.json`, when the probe finds no `pnpm` or when `pnpm` exits non-zero. Any other spawn error, such as permission denied, fails the step with `could not start <program>: <OS error>` instead of advising `rustup target add` or skipping typecheck.

### Setup on Linux and macOS

Install the target with `rustup target add x86_64-pc-windows-gnu` and the C compiler of `gcc-mingw-w64-x86-64`. On a Debian or Ubuntu host, `sudo apt-get install gcc-mingw-w64-x86-64` installs the compiler.

The remote session-start hook (`.claude/hooks/session-start.sh`) does both, probing first, and warns instead of printing `ready` when either fails.

### Setup on Windows

1. Run `rustup target add x86_64-unknown-linux-gnu`.
2. Download the Windows x86_64 zip of Zig from `https://ziglang.org/download/`.
3. Check its SHA-256 against `https://ziglang.org/download/index.json`.
4. Extract it to `%LOCALAPPDATA%\Programs\zig\<version>` and add that folder to the user `PATH`.

The step needs `zig` on `PATH` and runs clippy with these variables:

- `CC_x86_64_unknown_linux_gnu="zig cc -target x86_64-linux-gnu"`
- `AR_x86_64_unknown_linux_gnu="zig ar"`
- `CRATE_CC_NO_DEFAULTS=1`

`zig cc` bundles the glibc headers that `zstd-sys` and `libsqlite3-sys` compile against. It rejects the `--target=x86_64-unknown-linux-gnu` default flag of the `cc` crate, which `CRATE_CC_NO_DEFAULTS` turns off. Clippy links nothing, so the other default flags (`-O`, `-fPIC`) are not needed.

### What the check finds

The step compiles and lints every crate it covers, test targets and `cfg(windows)` code included. It catches most of the breaks counted above:

- a missing field in a `cfg(windows)` struct literal
- a Linux-only module imported from a shared test
- an unused import or `mut` that only one platform reaches

It cannot link or run anything. It does not find a failing Windows test, a path-separator, line-ending or locale assumption, or a behavior difference. Those still need a run on that platform.

The gnu target covers `cfg(windows)` and `cfg(target_os = "windows")`, but not `target_env = "msvc"` code. macOS has no check from another platform.

### Measurements on Linux

Measured on a 4-CPU Linux container (Rust 1.97, `x86_64-pc-windows-gnu`):

| Check | Result |
|---|---|
| `rustup target add` for `x86_64-pc-windows-gnu`, `x86_64-pc-windows-msvc`, `aarch64-apple-darwin` | works through the proxy |
| `x86_64-pc-windows-gnu` without mingw-w64 | fails: `zstd-sys` and `libsqlite3-sys` need `x86_64-w64-mingw32-gcc` |
| `x86_64-pc-windows-gnu` with `gcc-mingw-w64-x86-64` from apt | works, whole workspace including `iqleb` (Tauri) and `iqleb-shell-ext` |
| Cold run, workspace clippy `--all-targets` | about 8 min: 3 min 10 s for core, cli, image and xtask, then 4 min 46 s more for `iqleb` (Tauri) and the shell extension |
| Warm run after touching `core/src/lib.rs` | 20 s |
| Disk for `target/x86_64-pc-windows-gnu` | 2.4 GB |
| `x86_64-pc-windows-msvc` | fails: `lib.exe` not found by `zstd-sys`; needs `cargo-xwin` or an MSVC SDK |
| `aarch64-apple-darwin` | fails: the C compiler rejects `-arch`; needs an Apple SDK and `osxcross` |

`cargo-xwin` was not installed or tried.

### Measurements on Windows

Measured on a Windows 11 laptop (Rust 1.97, Zig 0.17.1, `x86_64-unknown-linux-gnu`, `CARGO_BUILD_JOBS=3`, 2026-11-22):

| Check | Result |
|---|---|
| `zig cc` with the default flags of `cc` 1.8.0 | fails: `unable to parse target query 'x86_64-unknown-linux-gnu': UnknownOperatingSystem` |
| `zig cc -target x86_64-linux-gnu` with `CRATE_CC_NO_DEFAULTS=1` | works: `zstd-sys` and `libsqlite3-sys` build `libzstd.a` and `libsqlite3.a` |
| Cold run of the step (clean tree) followed by a warm run on a break | 3 min 9 s for both |
| Warm run, clean tree | `pass  other-platform  (32.6s)` |
| Warm run, a `#[cfg(target_os = "linux")]` type error in `core/src/lib.rs` | `FAIL  other-platform  (16.3s)`: `error[E0308]: mismatched types`, clippy exit 101 |
| Disk for `target/x86_64-unknown-linux-gnu` | 2.6 GB |

Without a cross compiler, a diff that touches `Cargo.toml` fails with `FAIL  other-platform — zig not on PATH — install the C cross toolchain for x86_64-unknown-linux-gnu`.

## The network-crates check

The full preflight runs `cargo xtask network-crates` on every run that reaches it; it has no diff skip. `cargo deny check` judges one joined graph, so a network crate the desktop app may carry is also allowed in the CLI. This step judges each shipped package on its own.

It runs `cargo tree --locked --offline --all-features -e normal` for `iqleb-cli`, `iqleb-core`, `iqleb-shell-ext` and the desktop app `iqleb`, over the five desktop targets of `deny.toml`. It fails when a network crate is in a tree whose allow list does not name it.

- The network crates are the `deny.toml` `[bans]` entries whose reason starts with `network:` plus the entries with `wrappers`.
- The CLI, core and shell-extension allow lists are empty.
- The desktop allow list is the `wrappers` entries. The step prints each one the desktop tree links, with its `deny.toml` reason.

The desktop list is judged over the five targets together, so a Linux-only entry such as `zbus` would also pass on a Windows tree. An entry the tree no longer links is not reported.

Build dependencies and dev-dependencies are not linked into a shipped binary, so they are not judged. The step needs the cargo cache (`cargo fetch --locked`).

## The pe-imports check

On a Windows host the full preflight runs `pe-imports` after `mockdata`. It builds `iqleb-cli` and `iqleb-shell-ext` (debug) and runs `cargo xtask check-pe-imports` on `iqleb.exe` and `iqleb_shell_ext.dll`, failing on a refused networking library or on the Visual C++ runtime. Other hosts print `SKIP  pe-imports  — Windows host only ...`.

The refused list and the release-job step are in [Windows imports](../engineering/windows-imports.md#where-the-check-runs).

## The alloc-lint check

`cargo xtask alloc-lint` finds allocations in the readers whose size is not bounded. It reads every `.rs` file under `core/src` and `iqleb-image/src` and ignores comments and string contents. It takes about one second.

It is a step of both preflight profiles, so the pre-commit gate runs it too. Both profiles skip it unless a changed path is a `.rs` file under the two scanned trees, the allowlist or `xtask/src/alloc_lint*`:

| Profile | Skip |
|---|---|
| Fast | Judges the staged paths and prints `SKIP alloc-lint — … fast-profile staged-path rule`. An empty stage or a merge in progress runs the step |
| Full | Judges the paths changed against `origin/main` and marks the skip `[diff-safe]` |

### Sites

The step finds these calls:

| Call | Size that is checked |
|---|---|
| `with_capacity`, `try_with_capacity` | First argument |
| `vec![x; n]` | `n` |
| `reserve`, `reserve_exact`, `try_reserve`, `try_reserve_exact` | The one argument |
| `resize`, `resize_with` | First of two arguments |
| `.repeat(n)`, `repeat_n(x, n)`, `repeat(..).take(n)` | `n` |
| `read_exact(&mut buf)` | The buffer |
| `read_to_end`, `read_to_string` | The receiver chain |
| A collected range with a variable end: `(0..n).map(..).collect()`, `.collect_into(..)`, `.unzip()`, `Vec::from_iter(0..n)`, `.extend(0..n)` and `.extend((0..n).map(..))` | The end of the range |
| The constructors `X::zeroed(n)`, `X::new_uninit_slice(n)` and `X::new_zeroed_slice(n)` | `n` |

These are not sites:

- A zero-argument or two-argument `reserve`, which is a different method.
- A range that is only iterated (`for i in 0..n`, `.sum()`, `.for_each`).
- `zeroed` as a free function or a method. It counts only as a path call (`BytesMut::zeroed(n)`).
- `String::from_utf8`, which takes a buffer that an allocation site already sized.
- Anything in the two modules that define the charge helpers, `core/src/read/guard/budget.rs` and `iqleb-image/src/charge.rs` (`HELPER_MODULE` and `IMAGE_HELPER_MODULE` in `xtask/src/alloc_lint.rs`).

`repeat(..).take(n)` is recognized through the receiver chain, closure braces included, or through a local assigned from `repeat` or `repeat_with`. `&mut (0..n).collect()` and `it.by_ref().take(n)` through a local are seen too.

The step does not see a range stored in a variable and collected later (`let it = (0..n).map(f); let v: Vec<_> = it.collect();`), nor an iterator built by a helper function and collected elsewhere.

### Bounded sizes

A site passes when its size is bounded. These sizes are bounded:

- a literal
- a `const`: a path whose last segment is upper case, such as `MAX_ROWS` or `Self::CAP`
- `size_of`
- `CONST.len()`
- arithmetic over those
- `x.min(BOUND)`, `min(x, BOUND)` or `x.clamp(lo, BOUND)` where `BOUND` is itself bounded
- `x & MASK` or `x % BOUND`
- a call to a helper named in `HELPERS` in `xtask/src/alloc_lint.rs`: `charged_vec`, `charged_read_exact`, `charged_read_to_end`, `charged_repeat`

A `min` with a variable bound, a `.max(CONST)`, a field, a method call or a lower-case name is not bounded. The end of a collected range is judged by the same rules.

Two calls have their own rule:

- `read_exact` passes when its buffer is an array literal, or a local initialized from an array or a `vec![x; BOUNDED]` in the same function.
- `read_to_end` and `read_to_string` pass when the receiver chain has `.take(BOUNDED)`, whether the chain contains closures with braces or the reader is a local assigned from one.

### Test code

Test code is exempt:

- an item under `#[cfg(test)]`, `#[cfg(all(test, ..))]` or `#[test]`
- a file that a parent declares with `#[cfg(test)] mod x;`, and its directory
- a file with an inner `#![cfg(test)]`
- any path with a `tests` or `benches` component

`#[cfg(any(test, ..))]` and `#[cfg(not(test))]` are not exempt.

### The allowlist

Every other site must be listed in `.agents/policy/alloc-lint-allowlist.txt` as `path:snippet  # reason`. The snippet is the source from the start of the line to the closing parenthesis of the call, with comments removed and whitespace collapsed. An entry is a multiset member: two identical sites need two entries.

The step fails on:

- a site with no entry; the message names the `charged_*` helpers to use
- an entry with no site
- an entry without a reason
- a missing or wrong `# entries: <n>` header
- an allowlist that has more entries than its copy at the merge base, unless the change adds a `# growth: #<issue>` line that the copy lacks

The growth rule compares the allowlist with its copy at `git merge-base origin/main HEAD`. An `origin/main` that moved on since the branch point, or a checkout without `origin/main`, therefore never fails it. A `git` that cannot start there fails the step with its OS error instead of skipping the growth rule.

`cargo xtask alloc-lint --print` writes the current sites as entries, and `--summary` prints the count per crate and family. The recorded total and the counts per family are in [`engineering/alloc-lint.md`](../engineering/alloc-lint.md).

### Moved sites

A site that moves to another file or whose line text changes no longer matches its entry, so the move shows up as one new site and one stale entry. `cargo xtask alloc-lint --rewrite-moves` repairs the move case. It rewrites the path of an unmatched entry in place when both conditions hold:

- The snippet of the entry equals the snippet of exactly one unmatched site at a different path.
- No other unmatched entry has that snippet.

It prints `alloc-lint: moved <from> -> <to>: <snippet>` for each rewrite. It never adds, deletes or edits a snippet or a reason, so the entry count, the `# entries:` header and the `# growth:` rule are untouched. A snippet found in several unmatched sites or entries, an edited line and an entry with no site are left alone and still fail the normal run. The flag checks nothing else, so run `cargo xtask alloc-lint` after it.

When the diff touches `core/src` or `iqleb-image/src`, `cargo xtask merge-check` first runs `alloc-lint --rewrite-moves --fail-if-rewritten` in its throwaway worktree. When that rewrote anything, it reports the step as failed with the allowlist listed. Run the flag in the branch and commit the rewrite.
