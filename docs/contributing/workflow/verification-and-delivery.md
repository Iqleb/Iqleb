# Verification, delivery and finishing a session

Part of [Contributor workflow](../workflow.md). This page covers how a change is verified, what a PR body holds, when a PR closes its issue, how the merged tree is checked, and how a session ends.

[PR body](#pr-body) and [Closing rules](#closing-rules) apply to every pull request. The rest is for maintainers and their coding agents; a maintainer merges the pull request of anyone else.

## Verify and deliver

Make one or two commits per issue: one for the change, and one for the
review's fixes if it has any. Iterate with narrow tests between them, not with
commits. Each commit pays the pre-commit gate (about 3.5 minutes), and the
value of the gate is per change, not per commit.

An implementation session runs narrow tests, commits through the pre-commit
gate, gets an independent review and fixes it, pushes, opens the PR, then turns
on auto-merge with
`gh pr merge <n> --auto --merge --match-head-commit <reviewed sha>`. The
[merge queue](../../ci/public-repository.md#what-runs-when) tests and merges it.
[CONTRIBUTING.md](../../../CONTRIBUTING.md#before-opening-a-pr) explains the
checks and the pre-commit gate.

The review before the merge is by an agent that did not write the code. A push
after it, such as the repair of a failed check, needs another review. A
verifier, when one is used, is always a fresh session, never a message into a
finished one.

What the agent writes in the PR body is under [PR body](#pr-body). Link the
issue from it using `Closes #<num>` or `Refs #<num>` as the
[closing rules](#closing-rules) decide. Link parent epics and
prerequisites without closing them prematurely.

When the PR needs a [mutation sweep](evidence-and-sweeps.md#mutation-sweeps),
the body holds the `mutation-sweep-v1` block of its mutants with the verdict
`not run` (`--dry-run` prints one). The session runs those mutants with
`--fail-on-survivor` before it turns on auto-merge and replaces the block with the result; a
survivor needs a test or a written reason.

Merging follows the canonical
[current Actions status](../../ci.md#current-actions-status) and
[solo-maintainer policy](../../ci.md#solo-maintainer-pr-policy): auto-merge waits
for each check the status's `Live checks` line lists; wait for no other, never dispatch a
workflow, and do not merge over a failing listed check.

### What the full preflight skips and adds

The full profile of the preflight skips the steps a diff cannot reach (for
example `gui-smoke` on a Rust-only diff) and prints `[diff-safe]` for each. An
accepted prose-comment diff (`node scripts/ci/comment-only.mjs --base
origin/main --merged`) takes the preflight's comment-only shortcut.

The full preflight also runs `other-platform`, a clippy pass for the platform
you are not on (Windows from Linux, Linux from Windows) whenever the diff
touches Rust or Cargo files. The step compiles and lints but runs no test, so
Windows-only test failures still need a Windows run.

A `SKIP  other-platform` line without `[diff-safe]` means the target or the C
cross compiler is missing. `cargo xtask pr-evidence` then gives the verdict `NO`, and
the work stops until the owner installs it (see
[the other-platform check](../../ci/local-preflight.md#the-other-platform-check)).

### Evidence of a full preflight

This section applies when a session runs a full preflight. Most merges need none:
see [One check of the merged tree](#one-check-of-the-merged-tree-run-last).

`cargo xtask pr-evidence` prints the evidence of a full preflight run; nobody
retypes it. It needs no network unless you pass `--fetch`. It prints:

1. the base: `origin/main` when `HEAD` contains it, otherwise the saved
   preflight's `BASE` when `HEAD` contains that;
2. `HEAD`, its tree, the branch, whether the working tree is clean, and the host;
3. `Base lag`, when the saved preflight ran on the current `HEAD`;
4. the summary saved by the last full `cargo xtask preflight` run in this
   worktree;
5. the verdict, as its last line.

When `HEAD` contains neither base it prints no block, exits 1 and names the fix
(merge `origin/main` into the branch, rerun the preflight), because
`merge-check --pr-body` refuses a Base the head lacks.

The verdict is `PREFLIGHT ON THE FINAL HEAD: yes` only when all of these hold:

- the saved run covered the current `HEAD` on a clean tree;
- no required step was skipped. A `[diff-safe]` skip from the
  [full preflight diff skips](../../ci/gates/ci-jobs.md#full-preflight-diff-skips)
  is accepted and named as `yes (diff-safe skips: ...)`;
- the moved `origin/main` overlaps none of the PR's files or `merge-check`
  passed ([Integrating `origin/main`](../../ci.md#integrating-originmain)).

Otherwise it reads `NO (<reason>)` and the preflight must be rerun. The exit code
is 0 for both verdicts, so read the last line.

After a full preflight, merging `origin/main` again needs no new full preflight
only when all of these hold:

- every first-parent commit in `<saved HEAD>..HEAD` is a merge of `origin/main`;
- no such merge conflicted or was edited;
- the PR's diff against `origin/main` touches no product path or hot file (the
  list is `PRODUCT_PATHS` in `xtask/src/pr_evidence.rs`, from
  [concurrent work](../../architecture/concurrency-and-hot-files.md));
- the commits `main` brought in change none of the PR's files.

`pr-evidence` then prints `PREFLIGHT ON THE FINAL HEAD: yes (tooling-only PR;
<n> merge(s) of origin/main since the full run touch no file of this PR)`. Run
these and paste their results:

- `cargo xtask preflight --profile fast`;
- `cargo test -p xtask` if the PR touches `xtask/`;
- `node --test` of the suites it touches.

Every other PR repeats the full preflight.

### PR body

The author writes what a program cannot know, and programs write the rest. The
[template](../../../.github/pull_request_template.md) starts with the
closing keyword ([closing rules](#closing-rules)) and has three sections that
every body fills:

| Section | Holds |
| --- | --- |
| `## Behavior and scope` | What now behaves differently, for whom, and what stays as it was. For a defect: its cause, and the sibling readers, commands, surfaces and platforms, each fixed here or filed with its number |
| `## Falsifying scenario` | The input, command or steps that would show the change is wrong, the result that would show it, and the test that covers it |
| `## Risks and coverage gaps` | What could break and what was not run. `none, because <reason>` is accepted, a bare `none` is not |

The changed paths decide what else is needed. `pr-body-check --files` asks for
it, and the patterns are in
[`scripts/ci/pr-contract.mjs`](../../../scripts/ci/pr-contract.mjs):

| Change | Also needed |
| --- | --- |
| `src-tauri/**`, a `windows` module, `scripts/windows/`, the sparse manifest; by hand, any other `#[cfg(windows)]` code | `## Native manual evidence`: what was run on which system, or `not run: <reason>` |
| A reader (`core/src/read`, `iqleb-image/src`) | `## Independent fixtures`: the file and the program other than Iqleb that wrote it, or `none, because <reason>` |
| Rust, or a [high-risk path](../../ci/gates/pr-and-script-gates.md#risk) in any language | A negative control: the `mutation-sweep-v1` block, or `Mutation sweep: not applicable - <reason>` |
| `core/src` outside the readers | The `diff-fixtures.mjs` command, run before the merge, or `Differential: not applicable - <reason>` |
| An existing test expects something else | `## Tests changed`: which and why |
| An acceptance criterion stays open | `Refs` and `## Left undone` with the issue numbers |

A long list of siblings may go under its own `## Where else` heading, whose
paths, names and issue numbers `pr-body-check` then checks against the tree.
`Behavior and scope` is not checked that way, because it also names deleted
files and sample inputs.

Do not write a sha, a job result, a `Run on`, `Files since` or `Digest` line or
an `## Evidence` section. The session runs the sweep, and for a reader also the
differential and the corpus, before the merge; `git` gives a
reviewer the revisions and the edited test files
([review packet](../../ci/gates/pr-and-script-gates.md#review-packet-and-verdict)).

#### Older bodies

A body with none of the three headings is an older body and keeps the rules it
was written for: `## Left undone` beside `Closes`, `## Not exercised`, and for
Rust `## Where else`, `## Tests changed` and the run lines. An open PR with an
older body needs no rewrite. One of the three headings moves the whole body to
the current contract.

### One check of the merged tree, run last

A session does not run a full preflight for a merge: `CI` runs the tests that the
change can affect on the pull request, and the
[merge queue](../../ci/public-repository.md#what-runs-when) runs them on the merged result.
The order is:

1. The agent implements, with narrow tests only
   ([narrow Rust test runs](testing-and-placement.md#narrow-rust-test-runs), `node --test <suite>`).
2. The agent gets an independent review and fixes it.
3. The agent pushes, opens the PR and runs the
   [mutation sweep](evidence-and-sweeps.md#mutation-sweeps) when the body lists
   `not run` mutants, and for a reader the differential and the corpus replay.
4. The agent turns on auto-merge.

Every step that can change the branch comes before step 4, so an agent does not
turn on auto-merge while a review is pending. A full `cargo xtask preflight --merged` of its
own is for a change that can plausibly break tests the narrow filters do not
reach, and the PR states the reason.

### Check the merged tree, and what to do while `main` is red

`cargo xtask merge-check [<pr-ref>] [--base <branch>]` checks the tree a merge
will produce without touching your worktree. It is optional: the merge queue
tests that tree itself. The rest of this section is for a session that uses it.

`preflight --merged` proves only that the PR head contained `origin/main` as of
the last fetch. `main` usually moves during the run, so the tree a merge produces
is not the tree that was tested. A full preflight took a median of 57.1 minutes
on one laptop (35 runs, 18 to 24 November 2026).

The command merges the PR head into `origin/<base>` without committing, in a
throwaway worktree under the git common directory, and runs these steps there:

- `fmt`, `clippy` and `clippy-features`;
- `ipc-contract`, `frontend-formats`, `site-data` and `agent-skills`, the
  generated-file freshness checks of the fast gate;
- `alloc-lint`, when the merge changes a file under `core/src` or
  `iqleb-image/src`.

It prints each failure as `introduced` (the PR adds it) or `inherited` (the base
fails the same way). It never touches your worktree, index or branch and never
commits or pushes. It prints the base sha, the head sha and the merged tree id,
so the merge can be tied to what was checked.

| Exit code | Meaning |
| --- | --- |
| 0 | Nothing introduced |
| 1 | Something introduced, a defect in a body passed with `--pr-body`, or a tree that differs from `--expect-tree` |
| 2 | Merge conflict (paths listed) |
| 3 | The check could not run, or nothing was introduced but the [selected tests were not run](#results-of-the-selected-tests) |

Refs that start with `-` or contain `..` are refused before any git call.

#### While `main` is red

A resolver does not wait for `main` to go green and does not hold the draft PR
back:

- If every failure `merge-check` prints is `inherited`, record its output on the
  PR, link the fix PR or issue (the first resolver to see the failure opens that
  fix), open the draft PR, and merge the base fix when it lands. The output goes
  in the Evidence block of an [older body](#older-bodies), otherwise in a PR
  comment, because a current body has no Evidence section.
- Any `introduced` failure blocks the PR as usual.
- The orchestrator does not merge a PR whose `merge-check` reports an
  introduced failure, and re-runs it when `origin/main` moved after the printed
  base sha.

#### Check an older body at merge time

For an [older body](#older-bodies) with an Evidence block, pass `--pr-body
<file>` (the body saved to a file), with `--batch` one per head in head order.
`merge-check` then runs `pr-body-check` against the head, the `origin/<base>` sha
it fetched and a worktree at the head (`--root`), and prints its defects under
`PR BODY`. A defect prints `NOT MERGEABLE: PR body` and turns exit code 0 into 1, so a body
whose Evidence Head is not the head, or whose preflight summary is stale or
missing a mutation block, is caught at merge time. See
[a tolerated Evidence Base](../../ci/solo-maintainer-policy.md#a-tolerated-evidence-base) for the exemptions.

#### How a failure is judged

A failing step is run again on the pristine base. It is `inherited` only when
every diagnostic it prints also occurs on the base, at least as many times:

| Diagnostic | Counts as the same when |
| --- | --- |
| clippy | The message, the file and the source line are the same |
| rustfmt | The file and the changed line are the same |
| An error that has no source span (a failing build script, a toolchain error) | The message is the same |
| `ipc-contract`, `frontend-formats`, `site-data` and `agent-skills`, whose drift message has no span | The step name and the first line the generator prints, with the worktree path removed, are the same |

A different message, or a diagnostic that only the merged tree has, is
`introduced`. These two failures are always `introduced`, including when the base
fails the same step:

- a failure with no parsable diagnostic;
- a test run with a failure that no `FAILED` line names, such as a crashed test
  binary beside a shared failure
  ([introduced and inherited failures](../../ci/gates/ci-jobs.md#introduced-and-inherited-failures)).

A moved line number does not matter; a changed source line does, so a head that
fixes one warning and adds the same lint on a different line of the same file is
`introduced`. The limit is that two identical source lines in one file are
indistinguishable, so fixing one and adding an identical one elsewhere reads as
`inherited`.

The `clippy`, `clippy-features` and `ipc-contract` steps run with `--keep-going`
on both the merged tree and the base, so a unit that fails to compile does not
hide the diagnostics of the others and the lists compared are complete.

#### Run the changed tests with `--tests`

Without `--tests`, `merge-check` does not run `cargo test`, so a pass is not full
evidence. The exception is a batch run with
[`--full`](#run-the-tests-of-four-crates-with---full).

Before merging two PRs that touch related areas, and whenever the base moved
test files since the PR branched, the orchestrator also runs
`cargo xtask merge-check <pr-ref> --tests` against a target directory that
already holds a workspace test build (`CARGO_TARGET_DIR`).

`--tests` selects the tests whose files either side changed since the merge base
(`git diff -M --diff-filter=AM` against the PR head and against the base tip).
The arguments are `FULL_TEST_ARGS` of the preflight followed by the selectors;
never `-p`. Module filters run over the `integration` binary of every crate, the
seven other registry binaries of `core` and `integration_xtask`.

When two rows match a file, the more specific one applies, not the general
`<name>::` row. In this table, `<crate>` is `core`, `cli`, `core-formats`, `iqleb-image`,
`addons`, `addon-runner`, `addon-author` or `xtask`:

| Changed file | Selects |
| --- | --- |
| `core/tests/<name>.rs` or `iqleb-image/tests/<name>.rs` that is a `[[test]]` target of its `Cargo.toml`; for `core` also a `.rs` file under `core/tests/<name>/` of such a target | `--test <name>` |
| `<crate>/tests/program_starts.rs` | `--test program_starts` |
| Any other `<crate>/tests/<name>.rs`, or a `.rs` file under `<crate>/tests/<name>/` | The `<name>::` filter |
| An `integration*.rs` registry | Nothing |
| A `.rs` file under a subfolder of `iqleb-image/tests/`, such as a helper | Every `iqleb-image` target and module |
| A file under `<crate>/tests/common/`, or a non-Rust file under `<crate>/tests/` (a fixture or snapshot) | Every test of that crate |
| A `.rs` file in a folder of `<crate>/tests/`, `iqleb-image` excepted, that holds only helpers (no `<name>.rs` beside it and no test inside it) | Every test of that crate |
| A `.rs` file directly under `src-tauri/tests/` or `src-tauri/shell-ext/tests/` | `--test <name>` |
| Any other file under those two folders (`common/`, a fixture) | Every `tests/*.rs` target of that crate |
| A `tests.rs` or `tests/*.rs` file under any `src/` | The filter of its module path, such as `<module>::tests::`, with `--lib --bins` |
| `Cargo.lock`, a `Cargo.toml`, `rust-toolchain.toml` or `.cargo/config*` | The whole workspace, as `tests-deps` (`tests: whole workspace (dependency change)`), because a dependency refresh changes behavior without touching a test file |

"Every test of that crate" is each `[[test]]` target of its `Cargo.toml` except
the `integration*` registries, and each module those registries declare. This
usually exceeds the limit of 60 modules, so the tests are not run
([results](#results-of-the-selected-tests)).

##### Tests selected by a source change

A changed path under `core/src/write/` or `core/src/read/` also selects the
standalone `core` targets and the module filters that `SOURCE_TARGETS` in
`xtask/src/merge_check/select.rs` lists for that prefix (`core/src/write/ods.rs`
selects `roundtrip_props`, for example). They count toward the limit of 60 modules.

A path that belongs to one reader of `READER_TARGETS` in the same file selects
less. The readers are `parquet`, `excel` (xlsx, xls, xlsb and ods), `avro`,
`sqlite`, `arrow_ipc`, `orc`, `json` (with jsonl) and `csv` under
`core/src/read/`, and `core/src/rich_content/pdf`. Such a path selects:

- that reader's standalone targets and its module name filters (`parquet_`,
  `sqlite_`, `pdf_`, ...);
- the cross-format floor: the targets `roundtrip_props` and `claim_sweep` and the
  `cross_format::`, `malformed_inputs::`, `cancellation::` and
  `declared_size_preflight::` filters. Their names do not start with a reader,
  but they cover the readers.

A `core/src/read/` path that no `READER_TARGETS` entry covers selects the whole
`SOURCE_TARGETS` list for `core/src/read/`, beside the entries of the other
changed readers.

The selection has these limits:

- The module filters are substrings of the test path, so `xls` also selects
  `xlsx_` and `xlsb_` tests.
- A one-reader selection leaves out the targets of the other readers. A Parquet
  change does not run `csv_column_types`, `excel_streaming_memory`,
  `sqlite_tables`, `json_duplicate_keys` or `text_parallel_e2e_delimited`.
- `binary_columns`, `blank_header_collision`, `count_wording` and
  `csv_column_types` cover readers that their names do not show, and no entry
  selects them for a non-CSV reader. A PR whose diff changes what they assert
  runs them by name or the full preflight.

##### Results of the selected tests

A failing id is re-run once on the merged tree. A flaky test that passes the
second time is not reported as a failure, and the rerun prints `flaky:` on
standard error followed by the first run's `---- <id> stdout ----` failure
sections, so the cause can be read from the log. Otherwise the step is re-run on
the pristine base. Ids that also fail there print `inherited: <id>`, the others
`introduced: <id>`. Record the `inherited:` lines on the PR as described under
[While `main` is red](#while-main-is-red).

| Case | Output | Exit code when nothing is introduced |
| --- | --- | --- |
| Nothing selected | `tests: 0 selected` | 0 |
| Nothing selected, with a `.rs` change under `core/src/` | `tests: 0 selected (source change under core/src/ without a mapped target)`, which is not a pass of the tests | 0 |
| More than 60 modules | `tests: not run (N modules; run the full preflight)` | 3 |
| A target directory without a workspace test build | `tests: not run (no workspace test build in <dir>)`, instead of building for 20 minutes | 3 |

The output ends with `selected tests only; the full preflight is not replaced`.

A pass of `--tests` does not prove any of these; only the full preflight covers
them:

- a test nobody wrote;
- a behavior of the untouched modules that a changed source file broke;
- another operating system;
- that the full `cargo test --workspace` is green.

No post-merge sentinel runs.

#### After an interrupted run

A run uses its own worktree `<git common dir>/merge-check-<pid>-<n>` and a
`CARGO_TARGET_DIR` resolved against your current directory. Ctrl-C or a kill
cannot run the cleanup and can leave cargo children running. Stop them by pid,
then run `git worktree remove --force <git common dir>/merge-check-<pid>-<n>` or
simply run `merge-check` again, which removes the worktrees of runs whose pid
is gone (`/proc` on Linux, `tasklist` on Windows, `ps` elsewhere). It never
removes a live run's.

#### Test several PR heads in one merged tree

The merged-tree test run is the longest step of the queue, and most PRs in it
touch disjoint test targets. `cargo xtask merge-check --batch <pr-head-sha>...
[--tests | --full] [--bisect]` tests several heads once:

1. It fetches `origin/<base>` and each head not yet present (`git fetch origin
   <sha>`), so a stale `origin/<branch>` cannot give a false conflict. A
   duplicate head is refused, and a head already in `origin/<base>` is skipped
   with a `skipped <sha>` line.
2. It merges the heads into `origin/<base>` in the order given with `git merge
   --no-ff` (fixed identity `iqleb-merge-check`, no hooks, no attribution
   trailer).
3. It runs the step list and, with `--tests`, the selection once. The selection
   is the union of every head's changed paths, with `SOURCE_TARGETS` and
   `READER_TARGETS` applied to the union.

The batch step list is the steps of a single head plus `test-hygiene` (`node
scripts/ci/test-hygiene.mjs --base origin/<base>` on the merged commit). A
host-dependent test added by any head therefore fails the batch with `introduced
test-hygiene` and the `path:line: <rule>` lines. The single-head run does not
include it.

##### Batch output and exit codes

A batch prints `base <sha8>`, `<head sha8> behind origin/<base>: <n> commits` per
head, `PASS|FAIL <step> (<n>s)` for every step, and the result line
`BATCH <base8>+<n>: merged tree <tree sha>, heads <sha>..., PASS` or
`FAIL <first introduced step>`. The result line is missing when nothing was
introduced but the selected tests were not run (exit code 3). A failure the base
has too is `inherited` and
does not fail the batch or point at a head.

The [exit codes](#check-the-merged-tree-and-what-to-do-while-main-is-red) are the
single-head ones. Bad arguments, a head that cannot be fetched and a cold target
with `--tests` give 3. The first conflict prints
`batch conflict: <sha> with <earlier sha> in <files>`; the second name is
`origin/<base>` when no earlier head touched the files.

##### Run the tests of four crates with `--full`

`--full` and `--tests` cannot be combined. After the step list it runs these on the merged
tree, each with `--no-fail-fast`, and prints `skipped by --full:
fuzz_smoke_real (needs cargo-fuzz and ASan)`:

- `cargo test -p iqleb-core --tests`;
- `cargo test -p iqleb-image` and `cargo test -p iqleb-cli`;
- the tests of `xtask` (`cargo test --workspace --features
  iqleb/ts-export --bin xtask --test integration_xtask`).

It takes about 20 minutes, so run it through `scripts/watch-command.mjs`. It does
not run fuzz smoke (needs cargo-fuzz and ASan), the GUI or anything on Windows.

##### Find the failing head with `--bisect`

`--bisect` runs only after an introduced failure. It bisects the order by
prefixes, first half first: it merges `heads[..mid]` in a fresh worktree and
keeps the half that fails, until one head is left, then prints
`bisect: <sha> introduced the failure (<k> extra runs)`. It never makes more than
ceil(log2(n)) extra runs (none for one head, one for two, at most three for
five) and stops when the failing prefix ends in a single head.

The head it names is the first whose merge makes the tree fail, which can be an
interaction with an earlier head. The last line names the other heads to rerun
together as their own batch, since they were never tested without the culprit.

A failure is attributed by `--bisect`, never assumed.

##### Merge a tested batch

Each PR goes through the merge queue. Once the same heads are merged in the same
order, run `cargo xtask merge-check --expect-tree <tree sha>`. It fetches `origin/main`,
prints one line, and exits 0 when `git rev-parse origin/main^{tree}` starts with
the given tree and 1 when it differs. Any other merge to `main` in between makes the tree differ and the
batch must be rerun, not trusted.

The tested tree is byte-identical to the tree that lands, so a passing batch is
the same evidence a per-PR `merge-check --tests` would give for that tree. Each
PR is still gated by its own review; only the merged-tree test run is shared.

### Check the PR body before it leaves draft

Before leaving draft, and again after any later push or body edit, run these on
the body as published (fetch it and the head sha with your GitHub tooling; the
script makes no network call):

```sh
git diff --name-only origin/main...HEAD > <paths>
node scripts/ci/pr-body-check.mjs --body <file|-> --head <PR head sha> --base <origin/main sha> --files <paths>
```

Add `--pending` for a body under the [current contract](#pr-body). Such a body has
no Evidence section, and without the flag the check reports the missing Evidence
block as defects. `--pending` also accepts mutants that are still `not run`.

`--files` derives the flags from the changed paths:

| Flag | Derived for |
| --- | --- |
| `--rust` | Any `.rs` file |
| `--runs` | A path under `core/src` or `iqleb-image/src` |
| `--readers` | A path under `core/src/read` or `iqleb-image/src` |

A body with a `MOVE PROOF: IDENTICAL` line derives none of them. A flag you pass
is never turned off.

For a body under the [current contract](#pr-body) the flags ask for the parts
of its table. For an older body they ask for this:

- `--runs`: each of the differential, the mutation sweep and the corpus replay has
  a `Run on (<kind>): <sha>` line (8 to 40 hex digits) or a
  `<Kind>: not applicable` line. A corpus replay that was run also needs a
  `Digest (corpus replay)` line. When the sha is not the head, the run also needs a line
  `Files since (<kind>): none` (text may follow) or
  `Files since (<kind>): <n> files, <reason>`.
- `--rust` and `--readers`: each a non-empty `## Where else` section. It names the
  other readers, commands, surfaces and platforms the same defect could reach,
  each fixed in the PR or filed with its number, or says `none, because ...`.

The check prints one line per defect and exits 1; a usage error exits 2. Its
defects include:

- without `--pending`, a stale Evidence head, a missing tree or base, or a failed
  or missing preflight summary;
- `PREFLIGHT ON THE FINAL HEAD: NO`;
- a missing mutation table;
- in an older body, a missing "Not exercised" section and, with `--rust` or
  `--readers`, a missing or empty "Where else" section;
- a [closing-rules](#closing-rules) violation.

Fix the body or rerun the preflight and rerun the check until it prints
`pr-body-check: ok`. See [gates](../../ci/gates/pr-and-script-gates.md#pr-body-check).

Before the review, run `node scripts/ci/resolver-selfcheck.mjs --body <file>
--no-evidence` on the pushed head. It runs `pr-body-check` with the flags derived
from the diff, plus the head, withheld-policy, alloc-lint, claims, differential
and survivor checks ([gates](../../ci/gates/pr-and-script-gates.md#resolver-selfcheck), rule 20 of the
[resolver brief](../resolver-brief.md#rule-20-run-the-selfcheck-before-review_ready)). It exits 0 on a pass, 1 on a failure and
2 on a usage error, and it fails when `HEAD` is not the upstream tip or the work
tree is not clean.

### Closing rules

1. `Closes #<num>` only when the PR satisfies every acceptance criterion
   checkbox of the issue; otherwise `Refs #<num>`. The merge commit body
   copies the PR body's keyword (`Refs #<num>` stays `Refs #<num>`).
2. Every criterion the PR leaves unmet, re-scoped or deferred, and every
   adjacent finding, gets its own numbered GitHub issue, searched for
   duplicates first, before the PR leaves draft. A PR body with `Refs` has a
   `## Left undone` section that lists those issue numbers; beside `Closes` it
   says `none` or, under the [current contract](#pr-body), is left out.
   A closing comment on an issue closed without a PR that leaves part undone
   names the new issue the same way. The issue filed for a criterion that an
   orchestrator or resolver cannot meet, or that was deferred, gets the
   `status:needs-owner` label.
3. Only the owner drops or rewrites an acceptance criterion. An orchestrator
   or resolver may split one into a new numbered `status:needs-owner` issue for the
   owner's decision, never delete it, and says so under `## Left undone`. The
   owner's answer on that issue settles the criterion.
4. Do not merge on a worker report of PARTIAL or FAILED until a later report
   on the final head says otherwise, on a test whose expected values were
   changed so that it passes, or over a regression the PR's own verification
   found. Send the PR back, or give the regression a numbered issue and an
   owner-visible note. A PR that changes an existing test's expected values
   names which and why under `## Tests changed`.

`pr-body-check` reports:

- an older body with `Closes` and no `## Left undone` section, and a body under
  the current contract with `Refs` and none;
- a `Left undone` that is empty or names no issue number;
- `Closes` beside a `Left undone` other than `none`;
- a line that calls a criterion unmet, deferred or re-scoped without an issue
  number;
- with `--rust`, an older body's missing `## Tests changed` section.

Keep completion and remaining blockers in GitHub. Historical archives provide
context; they must not be consulted as current task status or edited into a
new backlog.

## Finishing a session

An implementation session ends when auto-merge is on and does not wait for the
merge. It then posts `SESSION-DONE: auto-merge #<pr>`, and claims its next issue
(`agent-issue.mjs next`) or stops.

An orchestrator that launches resolver and hunter sessions needs a cheap signal
that the work ended, without opening a transcript or PR body. The signal is one
comment whose first line is exactly one of these, together with the label
`agent:done` on the issue:

| First line | Posted on | Posted by |
| --- | --- | --- |
| `SESSION-DONE: auto-merge #<pr>` | The implementation issue | The session, after it turns on auto-merge |
| `SESSION-DONE: partial #<pr> (<what remains>)`, `SESSION-DONE: blocked (<reason>)` or `SESSION-DONE: abandoned (<reason>)` | The implementation issue | A session that ends without auto-merge on a PR |
| `SESSION-DONE: hunt complete (<n> issues: #a, #b)` | The last issue the hunter filed | A hunter |

This comment does not say that the PR is merged: read its state on GitHub. When a
PR fails `CI` or leaves the merge queue, auto-merge can still be on and would merge
an unreviewed repair. So a session first runs `gh pr merge <n> --disable-auto`, then
fixes it on the same branch, pushes, gets a review and turns on auto-merge again
with `--match-head-commit`.

The orchestrator polls with one query that returns titles only, for example
`list_issues` with `labels=agent:done` and `since=<last poll>`, or
`repos/Iqleb/Iqleb/issues?labels=agent:done&since=<last poll>`.

The signal is positive-only: a session that crashes posts nothing, so absence
means unknown and the orchestrator keeps its own timeout. The comment carries
the PR number so a label on the wrong issue can be told apart. The label is
in the [label schema](issue-selection.md#labels).
