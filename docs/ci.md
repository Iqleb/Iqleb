# CI architecture

This page covers what runs in GitHub Actions, where each step lives, and why it is arranged this way. Read it before you edit anything under `.github/`.

Detailed specifications, gate definitions, and environment guides live under [`docs/ci/`](ci/README.md):

| Guide | Description |
|---|---|
| [`ci/README.md`](ci/README.md) | Pipeline architecture, job topology, caching, concurrency, and permissions. |
| [`ci/gates.md`](ci/gates.md) | Specifications for CI jobs, PR body checks, and script gates. |
| [`ci/local-preflight.md`](ci/local-preflight.md) | Local preflight checks: `staged-guard`, `other-platform`, `network-crates`, `pe-imports`, and `alloc-lint`. |
| [`ci/host-resources.md`](ci/host-resources.md) | Disk budgets, sandbox resources, build job parallelism, test lanes, the merge benchmark, the Windows linker, and the builds that preflight steps share. |
| [`ci/solo-maintainer-policy.md`](ci/solo-maintainer-policy.md) | Solo-maintainer merge policy, `pr-evidence`, `--carry-test`, `merge-check`, and test timing output. |
| [`ci/environment.md`](ci/environment.md) | Runner environments, toolchains (`RUSTUP_TOOLCHAIN`), system dependencies, `actionlint`, and coverage boundaries. |
| [`ci/public-repository.md`](ci/public-repository.md) | What runs on pull requests, in the merge queue and on `main` once the repository is public, and how to switch it on. |

## Current Actions status

**Live checks: `CI`.** The jobs that pull requests, the merge queue, pushes to `main` and schedules start are skipped in a private repository and run in the public one. The [export](ci/public-repository.md) writes `CI` in this line for the public repository.

This section alone states the current status. Active agent instructions and skills link here instead of copying status dates, and they read the `Live checks` line:

- A pull request waits for a check that the line lists, and for no other.
- A failing check that the line lists blocks merging.

A run whose jobs fail before executing a step reflects runner unavailability, not a product or test failure.

### What starts each workflow

| Workflow | Started by | Where its jobs run |
|---|---|---|
| `ci.yml` | Pull requests, the merge queue, pushes to `main`, manual dispatch | In the [public repository](ci/public-repository.md), or on a manual dispatch |
| `links.yml` | A weekly schedule, manual dispatch | In the public repository, or on a manual dispatch |
| `pages.yml` | Pushes to `main` that change `website/**` or the workflow itself, manual dispatch | In the public repository only, also on a manual dispatch |
| `benchmark-hosted.yml` ([hosted benchmark](ci/README.md#hosted-benchmark)) | Manual dispatch only | In either repository; the `public` suite in a public one only |
| `benchmark-rust.yml` | `workflow_call` only | Where its caller runs |
| `release.yml` | Manual dispatch or a `v*` tag push | In either repository; the job that rebuilds the website in a public one only |

`Dependabot Updates` runs shown by `gh run list` are GitHub's own update jobs (`dynamic`) and run no repository workflow file.

### While the line reads `none`

A pull request is merged on local evidence: an independent review, its affected tests on the merged result and an unchanged reviewed head ([merging](contributing/merging.md)).

- Never wait for a workflow run or cite one as PR evidence.
- Record the applicable manual platform checks and honest unexercised-platform notes.
- For a change under `src-tauri/**`, include a Windows run of the real-app harness (`pnpm e2e --exe <built exe> --cli <built cli>`; see [Real-app tests](engineering/real-app-tests.md)).
- Only the local MSRV check finds a break below the declared `rust-version`, and it runs only with `cargo xtask preflight --msrv`.

Only the unavailable Actions signal is waived. Scope, issue ownership, merge conflicts, local verification failures, required manual testing, and every other repository rule still block delivery. Local Windows evidence must not be described as Linux or macOS coverage.

### Owner decisions

Only the project owner enables Actions or a workflow, starts a workflow by hand, pushes a `v*` tag and makes a release. Agents never do these things.

### Integrating `origin/main`

For a preflight run by hand, merge `origin/main` into the branch once, at the start of the final `cargo xtask preflight --merged`. Do not chase a moving base: `main` moves during the run, so a head that contains the current `origin/main` cannot be required at merge time.

The last 60 first-parent merges of `origin/main`, measured on 2026-10-18, show the cost of a moving base:

| Measured | Result |
|---|---|
| Merges of `origin/main` in the PR branches | 165, or 2.75 per PR, each through a gate measured at 15 to 25 minutes |
| Heads merged onto a first parent they did not contain | 55 of 60 |
| Files shared with the incoming range | None in 27 PRs, one in 20, two in 8 |
| Conflicts reported by git | 6 PRs |

#### The base commit of a run

Preflight resolves `origin/main` (or `main` when there is no remote) to a commit once, when the run starts. These steps of that run use that commit:

- the `--merged` ancestor check
- `staged-guard`
- the comment-only shortcut
- the changed-path lists behind each skip decision
- `conflict-markers`
- `test-hygiene`
- the saved preflight's `BASE`

A fetch during a long run changes only the current `origin/main`, so none of these diffs against files `HEAD` does not contain.

The `--moved-only` decision, `lock-packages` and `alloc-lint` read the current ref instead: each compares with `git merge-base origin/main HEAD`. A fast-forward fetch does not move that merge base while `HEAD` contains the run-start commit.

A `git` that is there but cannot start is reported with its OS error, not as a missing `origin/main`. In the `--moved-only` decision it is likewise reported with its OS error, not as no merge base or no `HEAD`.

#### A fixed base with `--base`

`cargo xtask preflight --merged --base <commit>` uses that commit instead of the current `origin/main`. `merge-batch.mjs gate` passes the commit it merged, because its preflight can wait an hour for the build slot and a fetch in any worktree moves `origin/main` for all of them. Without the option, a preflight whose `HEAD` does not contain the moved `origin/main` refuses to start.

The option accepts only a commit that `git merge-base --all origin/main HEAD` prints: one in both, and not older than the last merge of `origin/main`. An older one could hide a change, because a PR that reverts a newer `main` commit has no diff against the commit before it.

#### Base lag

`main` can move after the preflight, so `cargo xtask pr-evidence` prints a `Base lag` line when the saved preflight is for the current `HEAD`. The line gives:

- the number of commits between the saved preflight's `BASE` and the current `origin/main`;
- the number of files that the PR diff and that incoming range both changed;
- whether any of those files is a `.rs` or manifest file;
- whether `cargo xtask merge-check` passed for this exact `HEAD` and `origin/main`.

A moved base changes the verdict as follows:

| State | Verdict |
|---|---|
| The overlap is empty, or `cargo xtask merge-check` passed for this exact `HEAD` and `origin/main` | The verdict stays `yes` |
| Any other overlap | `NO (overlap in <path>; run cargo xtask merge-check)`. That run needs no new merge of `origin/main` |
| The saved preflight is for another `HEAD` | `NO (saved HEAD ..., current HEAD ...)`, unless the PR meets the [tooling-only conditions](contributing/workflow/verification-and-delivery.md#verify-and-deliver) |

When `HEAD` does not contain the current `origin/main`, the Evidence `Base` is the saved `BASE`, which `HEAD` contains. `merge-check --pr-body` therefore still accepts the body after `main` moves again. When `HEAD` contains neither commit, `pr-evidence` prints no Evidence block and fails: merge `origin/main`, rerun `cargo xtask preflight --merged`, then `pr-evidence`.

Merge `origin/main` into the branch again only when the overlap is non-empty. After that merge, run `merge-check` and the fast gate (`cargo xtask preflight --profile fast`). Rerun the full preflight only after resolving a conflict in a `.rs` file.

Zero overlap does not rule out a semantic interaction, such as a new test calling a renamed helper. `merge-check` compiles and lints the merged tree but runs no tests unless `--tests` is passed.

#### A pin of the `orc-rust` fork

A pin of the `orc-rust` fork also needs `node scripts/fork-merge-check.mjs --fork <clone>` to print `FORK MERGE CHECK: pass` for the pinned head (see [`engineering/dependency-policy.md`](engineering/dependency-policy.md#orc-fixes-may-move-the-fork-pin)).

### Local preflight and host checks

Detailed specifications for local pre-commit and preflight checks live in [`ci/local-preflight.md`](ci/local-preflight.md):

- [The other-platform check](ci/local-preflight.md#the-other-platform-check)
- [The network-crates check](ci/local-preflight.md#the-network-crates-check)
- [The pe-imports check](ci/local-preflight.md#the-pe-imports-check)
- [Low disk](ci/host-resources.md#low-disk)
- [Sandbox resources](ci/host-resources.md#sandbox-resources)
- [Build jobs and memory](ci/host-resources.md#build-jobs-and-memory)
- [The Windows linker](ci/host-resources.md#the-windows-linker)

## The alloc-lint check

`cargo xtask alloc-lint` scans `core/src` and `iqleb-image/src` for unbounded raw allocation sites against `.agents/policy/alloc-lint-allowlist.txt`. Full rules, exemptions, and `--rewrite-moves` behavior: [The alloc-lint check](ci/local-preflight.md#the-alloc-lint-check) and [`engineering/alloc-lint.md`](engineering/alloc-lint.md).

## Solo-maintainer PR policy

An implementation session gets an independent review and opens its PR with applicable manual evidence. When the [`Live checks` line](#current-actions-status) names no check, it then merges the PR through GitHub as [merging](contributing/merging.md#what-a-merge-needs) describes. When the line names `CI`, it turns on auto-merge and ends, and the [merge queue](ci/public-repository.md#what-runs-when) merges.

Full specifications for `pr-evidence`, `--carry-test`, `merge-check`, `--batch`, and test timing summaries live in [`ci/solo-maintainer-policy.md`](ci/solo-maintainer-policy.md).

## Pipeline architecture and gates

- Pipeline shape, caching, concurrency, permissions, and third-party actions: see [`ci/README.md`](ci/README.md).
- CI gates (`changes`, `ci-ok`, `msrv`, `supply-chain`, `python-mockdata`, `docs-lint`, comment-only source diffs, `node-script-tests`): see [`ci/gates.md`](ci/gates.md).
- Runner environments (`RUSTUP_TOOLCHAIN`, Linux system dependencies, workflow lint, adding a check, coverage limits): see [`ci/environment.md`](ci/environment.md).

## Test hygiene

`node scripts/ci/test-hygiene.mjs` refuses tests that depend on the host. It reads the lines a branch adds to Rust test code and prints `path:line: <rule>: <line>` for each finding, with exit code 1. Exit code 2 means that the check could not run, for example because the base ref is missing. It is the step `test-hygiene` of `cargo xtask preflight` and of `cargo xtask merge-check --batch` ([gates](ci/gates/ci-jobs.md#test-hygiene--no-host-dependent-test-added)).

By default the script compares `HEAD` with its merge base with `origin/main`; `--base <ref>` names another ref. `--staged` reads the staged lines instead and cannot be combined with `--base`.

Test code is one of:

- a `.rs` file under a `tests/` directory;
- a file named `tests.rs` or `*_tests.rs`;
- a line inside a `#[cfg(test)]` or `#[test]` item of another file.

| Rule | Refuses |
|---|---|
| [`wall-clock`](#wall-clock) | A clock read in or near an assertion |
| [`platform`](#platform) | Platform-specific code with no `cfg` for it |
| [`host-memory`](#host-memory) | A live read of the host's memory, or a large size in a test that builds files or runs a process |

### `wall-clock`

The rule refuses `.elapsed()`, `Instant::now()` or `SystemTime::now()` inside an `assert*!` or within three lines of one. A bound of any size is refused: assert the budget error or a counter instead, see [elapsed-time bounds](#elapsed-time-bounds-in-tests). A `Duration` constant with no clock read is not an assertion.

### `platform`

The rule refuses these when no guard covers the line:

- `sh -c`, and `Command::new` with `"sh"`, `"/bin/sh"`, `"bash"` or `"/bin/bash"`
- `ulimit -<flag> <value>` as a command; the word in a message is not refused
- `/proc/` and `/dev/full`
- `RLIMIT*`, `libc::` and `mkfifo`
- `std::os::unix` and `std::os::windows`

A guard is a `#[cfg(...)]` or `#[cfg_attr(...)]` that names `unix`, `windows`, `target_os` or `target_family`. It can stand in any of these places:

- on the line, or in the attribute lines directly above it
- on an enclosing block or module
- in the file, as `#![cfg(...)]`; a `cfg_attr` does not count here
- on the `mod` declaration of the file in its parent, including a sibling `tests/*.rs` aggregator
- in the parent file or on the parent's own `mod` declaration, and so on upward

### `host-memory`

The rule refuses a live read and a large size.

A live read is `memory_share()`, `available_memory()` or `process_resources()` with no argument, or `/proc/meminfo`. A call with arguments and an import are not reads.

A size is refused only in a function that creates files or runs a process: one that contains `tempdir`, `TempDir`, `NamedTempFile`, `File::create`, `fs::write`, `set_len`, `Command::new` or `cargo_bin`. In a function that touches no file, a size is arithmetic.

| Form of the size | Refused range | Examples |
|---|---|---|
| A chain of integer literals (decimal, hex, underscores, `u64`-style suffixes), `KIB`, `MIB` and `GIB` joined by `*` and `<<` | 256 MiB to 16 GiB | `1u64 << 31`, `16 * 1024 * 1024 * 1024`, `3 * (1 << 30)`, `MIB * 4096`; a factor that is a variable is not evaluated, so `MIB * N` is not seen |
| A bare literal | A power of two from 1 GiB to 16 GiB | `8_589_934_592`, `0x2_0000_0000` |

A larger size is a hostile declaration, not a build.

The place of the size matters too:

- A size passed directly as a call argument, such as `check(&path, 1 << 30)`, is an explicit parameter and is not flagged.
- A binding, a cast or an array element is flagged. An array or tuple element between a comma and a comma or `)`, or alone on its line, looks like an argument and is not flagged.

#### What makes a function accepted

Either of these accepts the whole function, for live reads and sizes:

- It sets `IQLEB_MEMORY_BUDGET_MB`. The script looks for the variable name outside comments; the name may sit in a string.
- It carries `#[ignore]`, outside comments and strings.

An explicit budget accepts the sizes of the function, but not a live read. It is a size of at least 1 MiB in one of these positions:

| Position | Examples |
|---|---|
| The argument of a call whose callee path has a `budget` word | `with_budget(64 * MIB)`, `Budget::new(..)`, `MemoryBudget::new(..)`, `set_memory_budget(..)`, `.check_with_budget(&path, 64 * MIB)` |
| The value of a field or named argument whose name has a `budget` word | `memory_budget: 1 << 30` |

Words are split at `_`, `::` and a lower-to-upper case change, and compared in any letter case. The call is the innermost unclosed `(` before the size, looked for up to 4000 characters back.

A budget word accepts nothing in these places:

- a comment or a string
- an earlier statement
- another argument of the call: `run(budget_note, 1 << 30)`, `run(BUDGET, ..)`
- a variable: `let budget = 3;`
- a longer word: `budgetary`
- a different call: `foo(budget_check(n), 1 << 30)`, or a size inside an array or struct literal that is itself an argument

A size argument of an unrelated call, such as `read(&mut buf, 1 << 30)` or `set_len(..)`, is not a budget and does not accept the test, though that argument itself is never flagged.

The script does not see a function or constant named `budget` that does something else, or a budget callee whose argument is never used. Whether the budget is enforced is the review's job.

### Accepted exceptions

An accepted exception is one line of `.agents/policy/test-hygiene-allowlist.txt`: `path:snippet  # reason`. The snippet is the added line with whitespace collapsed. The first line of the file is `# entries: <n>`, where `<n>` is the number of entries; a wrong number fails the check.

- A listed line silences every rule on it.
- An entry covers one line, so two identical lines need two entries.
- An entry fails as `stale-allowlist` when its snippet is on no line of its file at the head, or when the snippet has more entries than the file has such lines.

### Known limits of `test-hygiene.mjs`

The script is three textual rules over added lines, so it has limits that are documented rather than closed. Each is the review's job, with [elapsed-time bounds](#elapsed-time-bounds-in-tests).

#### Limits of `wall-clock`

The window is the three lines either side of the clock read, plus any `assert*!(..)` that spans it. A textual rule cannot follow the value of `let started = Instant::now();` to a later assertion, and three lines is what a replay of 40 merged PRs supported. These are not flagged:

- a clock read more than three lines from an `assert*!`
- a variant outside the pattern: `Instant :: now ()`, `use Instant as Clock`, a `report.elapsed` field, `tokio::time::timeout`, `prop_assert!` and `ensure!`
- a timing guard that is not an assertion: `if elapsed > limit { panic!(..) }`, or a helper that returns a `Duration` asserted elsewhere

#### Limits of `host-memory`

The size rule is deliberately narrow. A size passed as a call argument is never flagged, and a size argument of a budget-named callee makes the function an explicit-budget test.

The consequence is a false alarm for a test that passes a size to the code under test through a parameter the call does not name. Two cases are known:

- `declare_sizes(&path, None, (3000 * MIB) as u32)` in `core/src/read/dimensions/tests/ods_ceiling.rs`
- the synthetic `GIB` fixtures of `core/src/read/cgroup.rs`

They get an [allowlist](#accepted-exceptions) line when the file is next touched, not before.

Sizes that do not fit the rule are not seen: `set_len(1 << 30)`, `Vec::with_capacity(1 << 30)`, `3_000_000_000u64`, `2 * GB`, `mb * 1024 * 1024`, a cgroup `memory.max` read, `sys.total_memory()`.

#### Existing lines

The script never reads lines a branch does not add, so existing hits are not blocking. Replaying the whole tree of 2026-11-06 as added lines gives these findings:

| Rule | With the allowlist | Without the allowlist |
|---|---|---|
| `host-memory` | 37 in 9 files | 90 in 30 files |
| `platform` | 3 in 2 files | 38 in 9 files |
| `wall-clock` | None | 3 in 2 files |
| All | 40 | 131 |

#### Block comments

A flagged line inside a block comment is still flagged, and an `assert*!` inside a block comment still counts for the window of `wall-clock`. The lexer decides which item encloses a line; only a line that starts with `//` is skipped.

## Elapsed-time bounds in tests

`cargo xtask preflight --merged` runs the whole workspace test suite in parallel, so a test that passes or fails by elapsed wall-clock time fails on a busy 4-CPU host for changes that do not touch the code under test. A bound below 10 seconds is not accepted in a test.

Prove a guard against quadratic work from what the code did instead:

- Assert the budget error. A refusal such as `footnote_label_scan_error()` is returned before the work it protects runs, so the error alone shows the guard tripped; add no `elapsed()` assertion beside it.
- Count the work. A `#[cfg(test)]` counter next to the guarded code (pages decoded, frames composited) is exact on any host. A `#[cfg(test)]` static that counts or records work, or lowers a limit for a test, and the lines that use it may stay in the implementation file ([test placement](contributing/workflow/testing-and-placement.md#test-placement)); the test that reads or sets it goes in a sibling `tests.rs`, because `tests/` integration files cannot see it.
- To prove scaling, read a counter at N and 8N: `steps(8N) <= 8 * steps(N) + c` is the accepted test ([rule 19](contributing/resolver-brief.md#rule-19-bound-the-loops-before-a-decode)).
- Mark an external process by what it did, not how long it took. A stub opener that blocks until the test releases it shows that the caller returned without waiting for it.
- Only when none of these is cheap, keep a time bound of at least 10 seconds, list the line in the [test-hygiene allowlist](#test-hygiene) with the reason, build the input before starting the clock, and size the input so that a quadratic regression exceeds the bound by orders of magnitude. Do not compare two sub-second timings with a ratio.

## Adding a check

See [Adding a check](ci/environment.md#adding-a-check) for where to place a new verification step, based on blast radius and execution cost.

## What CI does not cover

See [What CI does not cover](ci/environment.md#what-ci-does-not-cover) for the verification limits: native OS surfaces, unexercised release workflows, unsafe Windows code, and fuzz memory limits.
