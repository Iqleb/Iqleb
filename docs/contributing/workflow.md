# Contributor workflow

[GitHub Issues](https://github.com/Iqleb/Iqleb/issues) are the source of
truth for active work, backlog, ownership, dependencies, and blockers. The old
roadmap under [`docs/archive/`](../archive/) is only a historical record. Do not create a parallel Markdown or JSON
task registry.

## Topic guides

| Guide | Covers |
|---|---|
| [`workflow/issue-selection.md`](workflow/issue-selection.md) | Issue discovery, ownership, labels, issue forms, and `found-by` / `hunt:*` conventions. |
| [`workflow/branching-and-implementation.md`](workflow/branching-and-implementation.md) | Branch naming, batching, lock files, defect-class rules, audit/hunter runs, and cost hygiene. |
| [`workflow/testing-and-placement.md`](workflow/testing-and-placement.md) | Narrow Rust test runs, test placement rules, core test binaries, registries, fresh worktrees, Windows interpreters, and tests that cut a file. |
| [`workflow/evidence-and-sweeps.md`](workflow/evidence-and-sweeps.md) | Differential testing, public conformance corpus usage, move proofs, and mutation sweeps. |
| [`workflow/developer-commands.md`](workflow/developer-commands.md) | The `cargo xtask run` product runners, cleaning and low disk space, build profiles, sharing a target directory, and trying a merge. |
| [`workflow/verification-and-delivery.md`](workflow/verification-and-delivery.md) | PR verification, PR body, closing rules, merged-tree checks, and session completion. |

## Quick anchor index

Repository skills and scripts link to the headings below. Each one leads to the
section that holds the rules.

### Choose and scope an issue

See [Choosing and scoping issues](workflow/issue-selection.md#choose-and-scope-an-issue) (including [Labels](workflow/issue-selection.md#labels) and [Issue forms](workflow/issue-selection.md#issue-forms)).

### Branch and implement

See [Branching, implementation and defect classes](workflow/branching-and-implementation.md#branch-and-implement).

### Lock files

See [Lock files](workflow/branching-and-implementation.md#lock-files) and [Cost hygiene](workflow/branching-and-implementation.md#cost-hygiene).

### Defect classes

See [Defect classes](workflow/branching-and-implementation.md#defect-classes).

### Narrow Rust test runs

See [Narrow Rust test runs](workflow/testing-and-placement.md#narrow-rust-test-runs).

### Test placement

See [Test placement](workflow/testing-and-placement.md#test-placement).

### Proving a code move

See [Proving a code move](workflow/evidence-and-sweeps.md#proving-a-code-move) and [Mutation sweeps](workflow/evidence-and-sweeps.md#mutation-sweeps).

### Differential evidence

See [Differential evidence](workflow/evidence-and-sweeps.md#differential-evidence).

### Trying a merge

To check whether a branch merges cleanly without running hooks, run `git fetch origin main`, then `git merge-tree --write-tree HEAD origin/main` (git 2.38 or newer). To build or test the merged files, use `git merge --no-ff --no-commit origin/main` in a throwaway worktree, followed by `git merge --abort`. Full details: [Trying a merge](workflow/developer-commands.md#trying-a-merge).

### Closing rules

See [Closing rules](workflow/verification-and-delivery.md#closing-rules).

### Low disk

See [Low disk](workflow/developer-commands.md#low-disk).

### One check of the merged tree, run last

See [One check of the merged tree, run last](workflow/verification-and-delivery.md#one-check-of-the-merged-tree-run-last).

### PR body

See [PR body](workflow/verification-and-delivery.md#pr-body).

### Finishing a session

See [Finishing a session](workflow/verification-and-delivery.md#finishing-a-session).
