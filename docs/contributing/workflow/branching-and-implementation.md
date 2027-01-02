# Branching, implementation and defect classes

Part of [Contributor workflow](../workflow.md). This page covers branch naming, batches, worktrees, test placement, lock files, defect classes, audit and hunter runs, and how to keep the cost of a session low.

The rules on tests, generated files, dependencies and lock files apply to every pull request. The rest is for maintainers and their coding agents. In a fork, any branch name works.

## Branch and implement

One implementation issue = one branch = one PR. The exception is a
[batch](#batches).

Start from current `origin/main` with `feature/issue-<num>-<slug>`:

```sh
git fetch origin
git switch -c feature/issue-<num>-<slug> origin/main
```

Existing branches and historical task IDs need not be renamed.
Keep scope and hot-file ownership in the issue current as work proceeds.

### Batches

A batch is several issues in one branch and one PR. An owner `DECISION:` on the
issues or their parent names them as one batch and says why they are closely
related: one epic or parent, with changes that share files or a failing test, so
separate PRs would conflict or each fail the gate. Issues whose files merely
overlap are sequenced under the
[hot-file rules](../../architecture/concurrency-and-hot-files.md) instead.

A batch PR:

- names every issue in its title and takes its branch name from the first;
- keeps each issue's commits, tests and `docs/changes/issue-<num>.md` fragment
  apart;
- has one keyword line per issue under the
  [closing rules](verification-and-delivery.md#closing-rules).

`pr-body-check` refuses `Closes` beside a `Left undone` other than `none`, so when
any issue leaves something undone every line is `Refs`. The orchestrator, or else a
maintainer, closes the finished issues by hand once the PR is merged. A revert undoes the whole batch.

A withheld issue, or a report under the critical-patch runbook, is never batched
([Patch flow](../../engineering/critical-patch-runbook.md#patch-flow)).

### Hosted sessions

A hosted agent session whose environment assigns its branch, such as
`claude/<slug>`, keeps that branch and does not rename it. When a session has
several issues that each need their own PR, it may create one
`feature/issue-<num>-<slug>` branch for each, unless its environment forbids
pushing other branches.

The PR title of such a session names `#<num>`, the body has the closing keyword
the [closing rules](verification-and-delivery.md#closing-rules) allow, and the merge subject
`Merge <branch>: #<num> <description>` records the link. An orchestrator that
launches hosted sessions assigns them `feature/issue-<num>-<slug>` when its
tooling allows.

### Tool attribution

Commits and the PR text an author writes carry no tool attribution: no
generated-by notices, AI co-author trailers, or host-suggested session
trailers such as `Claude-Session:`. The `.githooks/commit-msg` hook refuses a
commit message that carries one of the common forms; the rule covers every form.

A footer the hosting platform appends to a PR after it is created is outside the
author's control; leave it.

### Worktrees

Preserve unrelated changes and use an isolated worktree when necessary. Agent
sessions create and remove theirs with these commands:

```sh
node scripts/agent-worktree.mjs start <num> <slug>
node scripts/agent-worktree.mjs finish <num>
```

`start` claims the issue and creates the worktree `<checkout>-issue-<num>` beside
the checkout, on `feature/issue-<num>-<slug>` from `origin/main`. It creates
nothing for an issue that is taken. `finish` removes the worktree, deletes a merged
branch locally and on `origin`, and releases the issue. When the claim or release
cannot reach GitHub, they print a `claim: warning` line and carry on; a failed
`git fetch` stops both. A session without `CLAUDE_CODE_SESSION_ID` or `CODEX_SESSION_ID`
adds `--owner <session-id>` to both.

A refusal exits 1 and changes no worktree. `finish` refuses:

- a run from inside the worktree;
- a worktree that this session did not create with `start`, that is locked with
  `git worktree lock`, or that is on another branch than the one `start` created;
- a worktree with another worktree inside it;
- uncommitted changes, untracked files included;
- commits that are not on `origin`;
- a branch that is not merged into `origin/main`, unless `--abandoned` is given.

#### Cleaning up worktrees and branches

`node scripts/agent-worktree.mjs clean` fetches `origin/main` and lists what a
cleanup of the primary checkout would repair, prune or delete without deleting
anything; `clean --apply` performs it. It does this:

1. It reattaches with `git worktree repair` a moved worktree in the scanned
   locations whose `.git` file still resolves directly inside this repository's
   `worktrees/` directory.
2. It runs `git worktree prune`. If a repair failed, the prune is skipped so it
   cannot drop that worktree.
3. It deletes local branches merged into `origin/main`, except `main` and any
   branch a registered worktree has checked out or is rebasing or bisecting.
4. It removes orphaned directories.

The scanned locations are `.claude/worktrees/` and the directories beside the
checkout named `<checkout>-issue-*`. An orphaned directory there is one of:

- a link;
- a folder without a `.git` that `finish` or an interrupted `clean` recorded as
  a leftover;
- a worktree whose git directory in this repository is gone.

Git can no longer tell whether such an orphan held uncommitted changes, so its
files are deleted whatever they are. Links inside it are unlinked first, so the
main `node_modules` stays.

`clean` never touches:

- a registered worktree, clean or not, or a copy of one;
- an unmerged branch;
- a separate clone;
- a worktree whose git directory lies outside this repository, even if that
  directory is missing;
- a folder that was not a worktree, such as `verify-<n>-out`.

### Tests

Add a failing ignored regression test before fixing a defect, then enable it.
Put tests where their scope says:

- A Rust test that needs private items is a unit test in the module's
  `tests.rs` or a sibling `<topic>_tests.rs`.
- A Rust test through a crate's public API goes in that crate's `tests/`
  folder, registered by `cargo xtask gen-test-registry` in its
  `tests/integration.rs` (`core` has eight registries, see
  [Core test binaries](testing-and-placement.md#core-test-binaries)).
- A frontend test sits next to its module as `*.test.ts(x)`, unless it
  belongs to a feature that spans components, hooks and logic.

Some features get a test folder of their own:

- A Rust feature with several concerns gets a folder in the crate's `tests/`,
  split by concern, with shared helpers in `support/`. For example,
  `core/tests/image_pdf/` holds `pages`, `pixels`, `frames`, `combine` and
  `publishing`, among others, and `cli/tests/image_to_pdf/` holds `pages`,
  `frames`, `combine` and `refusals`, among others. Unit tests may reuse a
  crate-agnostic support file through `#[path]`, as
  `core/src/image_pdf/tests.rs` reuses the PDF reader.
- A frontend feature that spans components, hooks and logic keeps its suite in
  `src/tests/<feature>/`, split into `components/`, `hooks/` and `logic/` with a
  shared `fixtures.ts`. For example, `src/tests/image-to-pdf/`.

### Documentation, generated files and dependencies

Keep documentation changes in the same PR as the behavior or commands they
describe, and index new documents in [`docs/README.md`](../../README.md).

Respect generated-file instructions in `AGENTS.md`; never hand-edit generated
contracts or skills.

Change `Cargo.lock` only with a dependency that meets the
[dependency rule](../../engineering/dependency-policy.md#choosing-a-dependency).

### Test-writer handoff

For an issue that changes reader or engine code, or `src-tauri/` code other than
packaging and install identity, two sessions share the branch. Every other issue
keeps one session.

1. A test-writer session starts first and writes the failing tests from the
   issue's acceptance criteria alone. It commits them with `IQLEB_TEST_WRITER=1`
   set and one `Locked-tests: <path>, <path>` line in the message, then pushes.
2. The builder session starts from that pushed branch and makes the tests pass
   without changing those files. The pre-commit gate refuses a staged change to a
   locked path, and `preflight --merged` refuses a later builder commit that
   changed one.
3. A test that is wrong goes back to the test writer, whose new commit names the
   path in its own `Locked-tests:` line.

Only the test writer writes that line. The guard catches an accidental edit, and
a builder that names a locked path or rewrites the writer's commit breaks the
handoff.

## Lock files

- The [protected-paths guard](../../ci/local-preflight.md#protected-paths) runs in the pre-commit gate and in `cargo xtask preflight --merged`, and refuses a `Cargo.lock` changed on its own.
- A change to `Cargo.lock` needs an explicit dependency edit in a `Cargo.toml` in the same commit, or, for a lock-only advisory fix in a transitive crate, a line per bumped package added to `.agents/policy/advisory-lock-updates.txt` ([lock-only advisory fixes](../../engineering/dependency-policy.md#checks-that-enforce-the-rule)).
- A dependency edge added to `iqleb-core` needs the same edge in `core/fuzz/Cargo.lock`; otherwise `fuzzing-build` fails.
- Supported procedure: make ONE commit on a scratch branch holding the dependency edit and both lock files, then merge it with an ordinary merge commit.
- Never bypass the guard and never set `IQLEB_RELEASE_COMMIT`. If the guard still refuses, stop and report its exact message.

## Defect classes

A defect class is the same defect in another reader, command, surface or
platform. When a class comes back a second time, after a fix or closure for a
first site, stop filing single issues:

1. Open one class issue titled `Class: <defect>`, with a checklist of every
   known site, `- [ ] #<num> <site>` for a site with an issue and
   `- [ ] <site>` for one without, and the labels of the first site's issue.
   There is no separate class label.
2. Link it both ways: each site issue gets a comment `Part of #<class>`, and
   the class issue names every site issue in its checklist. When the family
   already has a tracking issue, the class issue is its sub-issue.
3. Later sites join the checklist; a closed class issue that recurs is
   reopened, not replaced. A fix PR for one site says `Refs #<class>` and
   ticks its box; only the PR that ticks the last box says `Closes #<class>`.

Every defect-fix PR also answers the question under `## Behavior and scope`
(`## Where else` in an [older body](verification-and-delivery.md#older-bodies)) before it leaves draft.

## Audit and hunter runs

An audit or hunter run searches for defects and files what it finds. Intake
that outruns careful fixing takes time from the release work, so release blockers
come first and the number of new issues is capped.

### Release blockers first

Before filing anything, list the open `release-blocker` issues and take their
work ahead of new findings. An issue waiting on an owner decision is skipped
until that decision is recorded on it.

### Cap and grouping

An audit or hunter run files at most 5 new issues total, across all new issues
and not only `Class:` issues. It groups findings of one defect class into one
class issue, and lists remaining findings in its run report.

File one class issue per defect class, not one issue per site:

- Findings of the same class, such as the same missing check in several
  readers, commands or platforms, go into one issue with a checklist of
  sites, and each site that already has an issue is linked from it.
- A class that comes back after a closure reopens or extends its class issue
  instead of starting another (see [Defect classes](#defect-classes)).
- Count the class issue, not its sites, against the cap.

Run the two searches in
[Before filing an issue](issue-selection.md#before-filing-an-issue) before each issue.

### Run report

The run ends with one report in this shape:

```text
Run: <audit or hunter name>, <date>, cap 5
Filed: <n> of 5
- #<num> <class>: <sites covered>
Not filed: <m>
- <finding>: <file or path>, <class>, <why not filed: over the cap, duplicate of #<num>, or needs a decision>
Release-blockers checked: <open count>, <numbers worked or skipped and why>
```

Every finding a run made appears under `Filed` or `Not filed`; a finding
absent from both is lost.

### Found-by line and hunt labels

Yield per theme is only countable if the issue says how it was found.
Every issue an agent files while not resolving a numbered issue starts its
body with one line:

```text
Found by: wave <n>; theme <t>; method <one line>
```

`<t>` is one of the themes below, and the issue carries the one label that
matches its theme. Counts then come from the label, with no body parsing.

| Theme | Label |
| --- | --- |
| `mutation` | `hunt:mutation` |
| `docs-vs-binary` | `hunt:docs` |
| `fuzz` | `hunt:fuzz` |
| `corpus` | `hunt:corpus` |
| `limits` | `hunt:limits` |
| `verifier` | `hunt:verifier` |
| `audit` | `hunt:audit` |
| `resolver` | `hunt:resolver` |

An issue found while resolving or verifying a numbered issue keeps
`Found while resolving #N` as its line and uses theme `resolver` or `verifier`.

`agent-issue.mjs file` writes the line from `--found-by <text>` and adds the
label from `--hunt <t>`.

#### Counting the yield of a theme

Query per theme, for example fuzz:
`repos/Iqleb/Iqleb/issues?labels=hunt:fuzz&state=all`. An issue counts
as fixed when its number is in the title of a merged PR. For tallies per
label, priority and week, feed the list to
[`scripts/ci/issue-yield.mjs`](../../ci/gates/pr-and-script-gates.md#issue-yield).

#### When to stop a theme

Stop launching a theme when its last 10 sessions produced fewer than 3 distinct
P2 or P3 issues that are not duplicates, or when open P2 plus P3 issues exceed
8 hours of merges.

## Cost hygiene

- Run one long command at a time through `node scripts/watch-command.mjs`.
- Run one cargo-heavy command at a time: start preflight, `merge-check`, a
  narrow `cargo test` and a mutation sweep with
  `node scripts/watch-command.mjs --heavy`, which waits for the host-wide
  build slot `~/.iqleb-heavy-lock`, prints its owner while waiting, and takes
  over a slot whose owner process is gone. A preflight started without it
  takes the slot itself; any other bare `cargo` call bypasses the slot.
- Keep an idle container awake while a background run needs it (foreground waits of at most 590 seconds), or run one mutant per foreground command.
- Push after every step.
- Do not re-run a passing whole-binary check without a code change.
- Check `df -h /` before big builds and build with `CARGO_INCREMENTAL=0`.
- Print the exit code and the failing lines, not whole logs.
