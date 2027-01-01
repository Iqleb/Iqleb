# Merging into main in the private repository

This page says what a merge into `main` needs in the private repository, where no workflow runs, and describes the optional batch tool.

When the `Live checks` line of [Current Actions status](../ci.md#current-actions-status) names `CI`, turn on auto-merge instead; the merge queue does the rest ([public repository](../ci/public-repository.md)).

## What a merge needs

These conditions are enough. No batch gate and no sweep is needed.

1. An agent that did not write the code has reviewed the change, and its findings are fixed. Note the commit that was reviewed.
2. The tests that the change can affect pass on the merged result: the reviewed commit merged with the current `origin/main`.
3. The reviewed head is unchanged.

While another session holds the [merge lock](merge-lock.md), wait for it. Before a long check, [take it yourself](merge-lock.md#taking-and-releasing-it).

### Test the merged result

In a clean worktree of the branch:

```sh
git fetch origin main
tree=$(git merge-tree --write-tree origin/main <reviewed sha>) &&
  merged=$(git commit-tree "$tree" -p origin/main -p <reviewed sha> -m "for tests only" < /dev/null) &&
  git switch --detach "$merged" || echo "NOT MERGED: do not run the tests"
# run the tests
git switch <branch>
```

The commit is for the tests only: never push it. It is made this way because `git merge` would first run the commit gate.

On `NOT MERGED`, print `$tree`: it names the conflicts. Merge `main` into the branch and have the result reviewed.

What to run:

- `cargo xtask test-map run` builds and runs the affected Rust tests ([test map](../ci/test-map.md)).
- Add the Node suites (`node scripts/ci/node-suites.mjs --base origin/main --run selected`) and the frontend tests of the changed files, and `docs-lint` for a page.
- When `test-map run` stops because it cannot judge the change, such as a new dependency, run `cargo xtask preflight --merged`.
- A comment-only diff needs only [its classifier](../ci/gates/ci-jobs.md#comment-only-source-diffs).
- Run more for a risky or unclear change, such as one that writes or overwrites a user's files in a new way: `cargo xtask preflight --merged` runs every test.

Write the reviewed commit, its base and the commands with their results in a comment on the pull request. When `main` moved after the tests, repeat them on the new merged result first.

### Merge the reviewed head

`--match-head-commit` makes GitHub refuse any other commit:

```sh
gh pr merge <n> --merge --match-head-commit <reviewed sha>
```

Without `gh pr`, send `sha` and `merge_method=merge` to `PUT repos/Iqleb/Iqleb/pulls/<n>/merge`.

### What these conditions can miss

Affected tests can miss a failure, and Windows and Linux do not check each other's code. Such a failure is found later: by the full `CI` run after the [launch](../ci/public-repository.md#launch), or by an optional [sweep](#sweep). Then fix it forward or [revert](#revert) it.

## The optional batch tool

`scripts/merge-batch.mjs` checks several pull requests together and merges exactly the commits it checked. Nothing requires it.

```sh
node scripts/merge-batch.mjs gate 101@<reviewed sha> 102@<reviewed sha>
node scripts/merge-batch.mjs merge
```

| Command | What runs |
| --- | --- |
| `gate` | `cargo xtask preflight --merged --affected` on `origin/main` with every head of the batch merged: all builds and lints, the Node, frontend and other steps the diff can affect, and the Rust tests that the [test map](../ci/test-map.md) selects. `gate --full` runs every test |
| `sweep` | `cargo xtask preflight --profile full --all-steps` on the tip of `main`: every step and every test |

`gate`, `merge` and `revert` need `gh` and git 2.41 or newer. `merge` and `revert` also need `CLAUDE_CODE_SESSION_ID` or `CODEX_SESSION_ID`, because they take the [merge lock](merge-lock.md).

| Exit | Meaning |
| --- | --- |
| 0 | Done |
| 1 | A check failed, or the command stopped for any reason not listed below. `SWEEP INCOMPLETE` and a `blame` command that also fails on `main` exit 1 too |
| 2 | Usage error, or `blame` without a finished gate |
| 3 | Run `gate` again |
| 4 | Another session holds the merge lock |

## Gate

Each argument is `<pull request>@<reviewed commit>`. The commit must still be the head of the pull request, so that only reviewed commits are merged: get the review of an agent that did not write the code first. Only a pull request that is open and targets `main` can be gated.

The check runs in a [pooled worktree](#sessions-and-worktrees). A pull request that conflicts with `main` or with an earlier one of the batch is reported and left out.

A gate of an hour or less runs through `node scripts/watch-command.mjs --heavy --name merge-gate -- node scripts/merge-batch.mjs gate ...`. For a longer one, also raise `--hard-cap`, which is two hours by default ([timing policy](long-command-watch.md#timing-policy)).

## Sessions and worktrees

A gate belongs to one session and checkout: the Claude Code or Codex session id where there is one, together with the path of the checkout the script is run from. Its record is `iqleb-batch-<session>-<hash>.json` in the common git directory, so another session neither overwrites it nor has to wait for it. One `gate`, `merge` or `blame` of a session and checkout uses the record at a time; a second one is refused.

### The worktree pool

`gate`, `sweep` and `blame` each take one worktree of a pool.

| Slot | Worktree | When it is used |
| --- | --- | --- |
| 0 | `.claude/worktrees/merge-batch` in the main checkout, or `IQLEB_BATCH_DIR` | Whenever it is free |
| 1 and up | The same path with `-1`, `-2`, and so on; `IQLEB_BATCH_SLOTS` sets the number of slots, 2 by default | Only with measured headroom |

Each worktree has its own `target` folder, which stays for the next run. No two runs write to one build folder.

A slot above 0 is checked before every use:

| Needed | Default | Variable |
| --- | --- | --- |
| Free disk on the volume of the worktree | 30 GiB | `IQLEB_BATCH_MIN_FREE_GIB` |
| Available memory | 12 GiB | `IQLEB_BATCH_MIN_MEMORY_GIB` |
| Idle logical processors, sampled for one second, only after the two checks above pass | 8 | `IQLEB_BATCH_MIN_IDLE_CPUS` |

When a value is too low or cannot be measured, the pool stays serial. The check is not a reservation.

More slots do not add heavy builds: preflight, the `blame` command and its bisect run inside the single [heavy slot](long-command-watch.md#heavy-slot), including the build of `xtask` itself, and that slot serves them in order.

`merge` and `revert` need no worktree, so a running gate does not block them.

### Waiting and timing

With no free worktree, a command prints `QUEUE` lines and waits for up to an hour. It fails at once instead when its caller already holds the heavy slot (`IQLEB_HEAVY_HELD`), because the owner of the worktree may be waiting for that slot.

At the end it prints `TIMING <command> queued <s>s, ran <s>s`. `merge` and `revert` print `TIMING merge-lock queued <s>s`. Waiting for the heavy slot counts as run time here; the watch events report it.

### Ownership and recovery

A worktree in use has `<worktree>.busy` beside it, holding the process id, and `<worktree>.busy.state`. Slot 0 and the default worktree also have `iqleb-batch.busy` in the common git directory, which older copies of the script read.

The script resets only a detached worktree of this repository that it made itself, or the default one.

The lock of a worktree is taken over without help only when its process has ended and its state file says that no command was running. Otherwise the refusal names the lock: a command of the ended process, or a child of it, may still write there. Then:

1. Check that no `git`, `cargo`, `node` or compiler process still works in that worktree.
2. Delete the named `.busy` file and its `.state` file.

Do the same for a `.busy.reap` folder that a killed process left. The script never deletes `index.lock`; when git reports one, delete it after the same check.

### Going back to an older copy of the script

An older copy of the script knows only the default worktree and `iqleb-batch.busy`, takes that file over as soon as its process has ended, and does not look at the other slots or the state files. To go back to one:

1. Let all runs finish before you go back.
2. Then run `gate` again, because the gate records have different names.
3. Remove the extra worktrees with `git worktree remove <path>`.

## What branch code can reach

Gate only reviewed pull requests from this private repository. `gate`, `sweep` and `blame` run their code, and their dependencies' code, under your account. This is not a sandbox.

- The commands that run that code start without the GitHub and model-service credential variables (`SERVICE_SECRET` in the script names them). The git and `gh` calls of the script keep them, and run no git hook; the hooks that `blame` runs while it bisects start without them.
- That code can still read the stored logins of your account, such as those of `gh`, git and the model tools, and whatever else the account can read.
- It can still write the shared git directory, whose configuration and state later git calls and merges rely on, and anything else the account can write.

Closing these needs a separate account or a disposable environment.

## Merge

`merge` pushes only the batch that the same session gated from the same checkout. It runs no sweep and looks at none. It works in this order:

1. It takes the [merge lock](merge-lock.md) and waits for it for up to 15 minutes (exit 4 after that).
2. It merges the stored heads onto the stored base again, and exits 3 unless that gives the checked commit. Merge commits take their date from their parents, so the same input gives the same commit.
3. It pushes exactly the checked commits to `main`. The push is never forced, so GitHub refuses it when another session merged first. `merge` then starts again from step 2, and exits 3 after three refused pushes.
4. It comments on each pull request with the checked commit and its base, and releases the lock. GitHub marks the pull requests as merged.

When `main` moved since the gate, the batch is merged onto it again without a new gate if none of the new commits touches a file of the batch. Otherwise `merge` exits 3 and the gate runs again.

It also exits 3 when a head moved, and when there is no passing gate to merge. It refuses a pull request that is no longer open into `main` (exit 1).

## Finding the pull request that breaks a batch

When the gate fails, name the failing command and let `blame` bisect the batch, one pull request per step:

```sh
node scripts/merge-batch.mjs blame -- cargo test -p iqleb-core --test integration -- the_failing_test
```

On Windows, name a `pnpm` command as `cmd /c pnpm ...`.

Gate the others again without the culprit. When the command also fails on `main` without the batch, no pull request is blamed. For a failure on `main`, use `git bisect start --first-parent <red commit> <last green commit>` with the failing command.

## Sweep

A sweep is optional: no merge waits for one. `sweep` checks the tip of `main`, and a second run for a commit that passed does nothing. It covers its own platform only: the tests of code that only Windows compiles run on Windows.

### Results

| Result | When | Recorded on the remote |
| --- | --- | --- |
| `SWEEP PASS` | Every step passed, apart from the skips named below | `refs/verify/sweep-<platform>/<commit>-pass` |
| `SWEEP FAIL` | Any other problem, such as a failed step | `refs/verify/sweep-<platform>/<commit>-fail` |
| `SWEEP INCOMPLETE` | The only problems are skipped steps or a failed `node-modules` or `disk` step: the host lacks a tool, such as Chromium or `uv`, or space | Nothing; the sweep counts as none |

Skips of `msrv`, `docs-lint`, `closure-copies`, `pe-imports` and `independent-readers` do not count, because a full preflight on that host skips them too.

`node scripts/merge-batch.mjs status` prints this session's gate record, if there is one, and the newest recorded sweep of each platform.

### A red result

A red stays until a sweep of that commit that started after it passes. A passing sweep that ran while another recorded a red reports `SWEEP FAIL`, and a commit with both refs counts as red.

### A result that is not recorded

A sweep that cannot record its result prints `SWEEP PASS` or `SWEEP FAIL` with `not recorded`, then git's error. The git proxy of a Claude Code cloud session answers such a push with HTTP 403, so nothing a cloud session sweeps is recorded, and running it again does not help.

## Revert

```sh
node scripts/merge-batch.mjs revert 101
```

It reverts the merge of that pull request on the tip of `main` and pushes it under the merge lock, without a gate. When later work depends on it, the revert conflicts: revert the later pull request first, or fix forward. A pull request that lands again must first revert its revert.

## Limits

- The check that no file is shared cannot see two changes that break each other through different files.
- Sessions share the refs of the repository. Each gate fetches its heads into refs of its own, and a fetch of `main` that loses a race is tried again.
- A conflict while GitHub is unreachable, or a killed process, can leave the merge lock held until it expires.
