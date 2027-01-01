# Solo-maintainer PR policy and local merge evidence

This page describes the local evidence for a merge: `pr-evidence`, `--carry-test`, `merge-check`, batch checks, and the test lines of the preflight summary. It is part of the [CI architecture](../ci.md) documentation.

The finishing workflow gets an independent review and opens its own PR with the applicable manual evidence. While no [live check](../ci.md#current-actions-status) is listed, it merges the PR through GitHub ([merging](../contributing/merging.md#what-a-merge-needs)); otherwise it turns on auto-merge. It never dispatches a workflow.

## The saved preflight and `pr-evidence`

Every full `cargo xtask preflight` run saves its summary under the git common directory, one file per worktree. The file also holds `HEAD`, the tree, the base commit of the run (`BASE`), the `rustc` version and a dirty flag. A `--merged` run that ends at the [comment-only classifier](local-preflight.md#comment-only-branches) has no summary and saves nothing.

`cargo xtask pr-evidence` prints that summary with the current facts and a `PREFLIGHT ON THE FINAL HEAD: yes|NO (<reason>)` line, so the recorded evidence is checked against the final head instead of retyped. [Integrating `origin/main`](../ci.md#integrating-originmain) describes its `Base lag` line.

The required steps are `fmt`, `clippy`, `test`, `ipc-contract`, `api-surface`, `typecheck`, `frontend`, `gui-smoke` and `other-platform`. Each must be in the summary as `PASS` or as a `[diff-safe]` `SKIP`:

| Summary | Answer |
|---|---|
| A required step has a `SKIP` that is not `[diff-safe]` | `NO (steps skipped: <step>)` |
| Any step but `deny` and the opt-in `msrv` has an explicit `--skip <step>` | `NO (steps skipped: <step>)` |
| A required step is not in the summary | `NO (steps missing: <step>)` |
| Any step has a `FAIL` line | `NO (the saved preflight failed)` |

These states also answer `NO`:

| State | Answer |
|---|---|
| No preflight is saved for this worktree | `NO (no saved preflight)` |
| The worktree had uncommitted changes when the run saved its summary | `NO (the saved preflight ran on a dirty tree)` |
| The worktree has uncommitted changes now | `NO (the working tree is dirty)` |

[Base lag](../ci.md#base-lag) lists the answers for a moved base and for another `HEAD`. A `NO` does not change the exit code: read the line.

## Carrying a test result over with `--carry-test`

`cargo xtask preflight --carry-test` carries the `PASS` of the `test` step over from the saved summary instead of running the step again. It is meant for a repeat after a flaky test. Every other step runs as usual.

It applies only when all of these hold:

- The saved run has the same `HEAD`, tree, `BASE`, `rustc` version, thread count and test scope (`test-workspace` skipped or not).
- The tree of the saved run and the current one are clean.
- The step passed in that run itself.

Any difference prints `--carry-test not used, running the test step: <reason>` and runs the step. `--moved-only` and `--skip test` turn the option off, and a selection run by `--affected` takes the place of the `test` step, so nothing is carried.

The summary line is the earlier one followed by `[carried over]`.

### The kept earlier run

The earlier summary is kept under the git common directory as `iqleb-carried-test-<worktree>.txt`, where `<worktree>` is a key made from the worktree path.

- A third run carries from that file, never from a carried summary.
- A full run that carries nothing deletes it.
- Reading it does not consume it.

### What `pr-evidence` accepts

`pr-evidence` accepts the mark only for `test`, and only when the kept file has the same `HEAD`, tree, `BASE` and `rustc` version, a clean tree and the identical line.

| Carried line | Answer |
|---|---|
| Accepted | `yes (test result carried over from an earlier run of this head)` |
| Not accepted | `NO (no earlier run proves the carried line: <line>)` |

## Checking the merged tree with `merge-check`

`cargo xtask merge-check [<pr-ref>]` lints the tree a merge will produce: `origin/main` merged with the PR head in a throwaway worktree. Without `<pr-ref>` the head is `HEAD`. The command is optional; [merging](../contributing/merging.md#what-a-merge-needs) says what a merge needs. It runs these steps:

- `alloc-lint`, only when the merge changes a file under `core/src` or `iqleb-image/src`
- `fmt`
- `clippy` and `clippy-features`
- `ipc-contract`, `frontend-formats`, `site-data` and `agent-skills`

Each failure is marked `introduced` or `inherited`. Generated-file drift that the base has too is `inherited`. The [exit code](#output-of-a-batch) is 0 when nothing is introduced, 1 for an introduced failure, 2 for a merge conflict and 3 when the check could not run.

A run for one head whose tree checks exit with 0 is recorded for `pr-evidence` in the same worktree, which then prints `merge-check passed: yes` for the same `HEAD` and `origin/main`. A `--batch` run is not recorded.

The step list is built from the same constants as the full preflight, plus `--keep-going` on `clippy`, `clippy-features` and `ipc-contract`. It runs no tests unless `--tests` is passed, which runs only the test modules either side changed; the full preflight is not replaced. See [Check the merged tree](../contributing/workflow/verification-and-delivery.md#check-the-merged-tree-and-what-to-do-while-main-is-red).

## Checking the PR body with `--pr-body`

`cargo xtask merge-check [<pr-ref>] --pr-body <file>` also checks the PR body. After the tree is built, it runs:

```sh
node scripts/ci/pr-body-check.mjs --body <file> --head <PR head sha> --base <origin/main sha at start> --files - --root <worktree>
```

- Standard input holds the output of `git diff --name-only -z <base sha>...<head sha>`, split at NUL, so `--rust`, `--runs` and `--readers` are derived from the PR's paths. A path containing a newline is refused by name.
- `--root` is a throwaway worktree at the PR head, so a `Where else` path the PR adds exists and a missing one is a defect.
- The body file must exist, be non-empty UTF-8 and is resolved against the caller's directory. Otherwise the run stops with one sentence naming the file.
- When the merge conflicts, the body is not checked and the exit code is 2.

Without `--pr-body` the output and exit code are unchanged. `--expect-tree` does not accept it.

### Output and exit code

The run prints `PR BODY` and the script's defect and `REVIEW` lines, and then one of these lines:

| Result | Last line | Exit code |
|---|---|---|
| No defect | `pr-body-check: ok` | That of the tree checks |
| Any defect | `NOT MERGEABLE: PR body` | 1 when the run otherwise passes; a nonzero code from the tree checks is kept |

Every line of a failed script run is a defect, a missing `Where else` path included, with two exceptions:

- A `REVIEW ` line is a hint. It is printed indented, whether the script passed or failed, and never blocks by itself.
- An `Evidence Base ... is not` line is not a defect when it is [tolerated](#a-tolerated-evidence-base).

A run whose only other line is a tolerated `Evidence Base` mismatch therefore still ends with `pr-body-check: ok`. A failed run with neither a defect line nor a tolerated `Evidence Base` line, `REVIEW` lines only or no output, adds the defect `pr-body-check failed without a defect line`.

### A tolerated Evidence Base

An `Evidence Base ... is not` line is tolerated only when the PR head descends from that evidence base and one of these holds:

- `git diff --name-only <evidence base>..<base sha>` shares no path with the PR diff.
- The body has exactly one well-formed `Base lag` line with `k` 0 or `merge-check passed: yes`. `pr-evidence` prints the line ([Base lag](../ci.md#base-lag)):

  ```text
  - Base lag: <n> commits, <k> overlapping files (.rs or manifest overlap: yes|no; merge-check passed: yes|no)
  ```

Otherwise the line is a defect:

- A head that does not descend from the evidence base is always a defect.
- When the paths overlap, so is a `Base lag` line with a non-zero overlap and no passing merge-check, and a missing, malformed or repeated `Base lag` line.

The `Base lag` line vouches for the evidence base; the tree this run just built is at the current base.

`pr-body-check` applies the same rule and prints the line with `: tolerated (...)` or `: not tolerated (...)` ([pr-body-check](gates/pr-and-script-gates.md#pr-body-check)).

### The worktree at the PR head

The `--root` checkout is a `merge-check-<pid>-<n>` worktree like that of the tree check. It is removed when the check ends. After Ctrl-C or a kill, the next `merge-check` removes it once its pid is gone.

### Bodies of a batch

With `--batch`, pass one `--pr-body <file>` per head, in head order, or none. Each body is checked against its own head, and a head already in `origin/<base>` is skipped.

## Checking several heads with `--batch`

```sh
cargo xtask merge-check --batch <pr-head-sha>... [--tests | --full] [--bisect]
```

The command runs the same step list as `merge-check`, plus `test-hygiene` (`node scripts/ci/test-hygiene.mjs --base origin/<base>` on the merged commit), once on `origin/main` with several heads merged in the order given. One test run therefore covers a batch. The heads are merged with `git merge --no-ff` in the throwaway worktree, under a fixed neutral identity and without hooks.

| Option | Effect |
|---|---|
| `--tests` | The selection is the union of every head's changed paths, and the `SOURCE_TARGETS` rule applies to that union |
| `--full` | Adds the [whole test set of four crates](#the---full-option). It cannot be combined with `--tests` |
| `--bisect` | Names the head that introduced a failure, see [Check the merged tree](../contributing/workflow/verification-and-delivery.md#check-the-merged-tree-and-what-to-do-while-main-is-red) |

### Output of a batch

At the start the command fetches `origin/<base>` and every head not present locally. It then prints:

1. `base <sha8>`, and `<head sha8> behind origin/<base>: <n> commits` per head
2. `PASS|FAIL <step> (<n>s)` for every step
3. `BATCH <base8>+<n>: merged tree <tree sha>, heads <sha>..., PASS|FAIL <step>`

The `BATCH` line is left out when the selected tests could not run and no step introduced a failure. A failure the base has too stays `inherited` and is not attributed to a head.

The exit codes are the same as for a single head:

| Code | Meaning |
|---|---|
| 0 | Nothing introduced |
| 1 | A failure introduced |
| 2 | Conflict; a batch prints `batch conflict: <sha> with <earlier sha or origin/main> in <files>` |
| 3 | The check could not run, or the selected tests could not run and nothing was introduced |

### The `--full` option

`--full` appends these test runs, all with `--no-fail-fast` and none with `--lib`, and prints `skipped by --full: fuzz_smoke_real`:

- `cargo test -p iqleb-core --tests`
- `cargo test -p iqleb-image`
- `cargo test -p iqleb-cli`
- the tests of `xtask`, through `cargo test --workspace --features iqleb/ts-export --bin xtask --test integration_xtask`

It takes about 20 minutes, so run it through `scripts/watch-command.mjs`.

It does not run fuzz smoke (needs cargo-fuzz and ASan), the frontend or GUI smoke, or anything on Windows: the full preflight and the manual Windows records still cover those.

### After the batch is merged

After the maintainer merges the same heads in the same order with `--no-ff`, run `cargo xtask merge-check --expect-tree <tree sha>`. It fetches `origin/main` and compares its tree with the printed one:

| Exit code | Meaning |
|---|---|
| 0 | The trees are equal |
| 1 | The trees differ: another merge landed, so rerun the batch |
| 3 | The comparison could not run |

## The `test` step in the preflight summary

### A failed `test` step

The summary lists the failing tests under `FAIL  test`:

- One `failed: <test binary>::<test name>` line each, where `<test binary>` is the target as cargo's `Running` line names it, such as `tests/integration.rs`.
- At most 20 per binary, followed by `failed: +N more in <binary>; T total`.
- `failed: no failing test names found; see the log` for a compile error or a killed run that printed no `... FAILED` line.

Preflight reads the names from cargo's output as it streams. Standard output and standard error share one pipe, so the live log is unchanged apart from that merge. Collecting the names never runs a test again. Only a binary that fails in a [test lane](host-resources.md#test-lanes) is run again alone; it adds a `rerun alone:` line, and the step still fails.

Compare the list with a clean `origin/main` before calling a failure pre-existing.

### A passed `test` step

The line splits the total into build and run seconds: `PASS  test  (1104.0s: build 312.4s, run 791.6s)`.

- Build is the time from the start of the step to the first `Finished` line of the test invocation. The heavy-target build passes before the test invocation count as build.
- Run is the total minus build, so the two always add up to the total. A later `Finished` line falls in the run part.
- A log with no `Finished` line prints the plain total.

Under the line, up to five `slowest: <binary> X s` lines name the test binaries with the longest `test result: ... finished in X s`. A failed step prints neither seconds nor `slowest:` lines.

The lines are in the saved summary, so `cargo xtask pr-evidence` and PR bodies carry them. They do not affect `pr-body-check`, which reads the `HEAD` line and the `FAIL` lines of the summary.

### How a slow binary is named

Each result is matched to the `Running ... (target/.../deps/<binary>)` line before it:

- The hash suffix and `.exe` are dropped, and `\` and `/` both split the path.
- `Doc-tests <crate>` has no path and is named `doc-tests <crate>`.
- A binary whose output holds several result lines gets the seconds of its last result line before the next `Running` or `Doc-tests` line.
- When output is interleaved, results belong to the latest `Running` line, and a result before any `Running` line is not listed.

When two of the step's binaries share a name, as the `tests/integration.rs` of `core` and `cli` do, each `Running tests/...` binary of that name is prefixed with its package: `iqleb_core/integration` and `iqleb_cli/integration`.

In test lanes the package comes from cargo's build messages. Otherwise it is inferred from the order of the output, because cargo prints a package's `unittests` binaries before its `tests/` binaries:

| Package | Named by |
|---|---|
| Has a library | Its `unittests src/lib.rs` binary (`/` or `\`) |
| Has no library | Its first `unittests` binary after the previous package's `tests/` binaries |
| Has no library, and its `unittests` binaries follow a package with no `tests/` binaries | The previous package's name |
| Has no `unittests` binary | The previous package's name |
