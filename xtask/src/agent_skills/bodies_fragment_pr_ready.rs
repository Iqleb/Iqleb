pub(super) const BODY_FRAGMENT: &str = r#"
# Write a change fragment

Read the actual diff (`git diff origin/main...HEAD` or the working tree
changes) and `docs/changes/README.md`. If the change is genuinely
user-visible, use the GitHub Issue number to create
`docs/changes/issue-<num>.md` in this form:

```markdown
Category: Added|Changed|Deprecated|Removed|Fixed|Security

One or two sentences for an Iqleb user, not a commit log.
```

A change a Rust caller of the `iqleb-core` library preview sees (a public
path added, removed or renamed, a changed signature, a new enum variant)
starts with `Library: <category>` instead of `Category:` and is written for
that caller. Name it `issue-<num>-library.md` when the issue also has a
fragment for people who convert files.

Choose the category by observable user impact. Pure refactors, tests, CI,
agent setup, and internal tooling need no fragment; say so instead of
inventing one. Never edit `CHANGELOG.md` directly — it's assembled from these
fragments by `cargo xtask release-notes`.
"#;

pub(super) const BODY_HUNG_COMMAND_GUARD: &str = r#"
# Bound every shell command

A direct command that never returns costs hours:
`python - <<'EOF' 2>/dev/null || echo nopy` ran for 13 hours. Checked on
Windows 11, Git Bash, Python 3.14:
`python - < /dev/null`, `py -3 - < /dev/null`, an empty heredoc and
`python - 2>/dev/null || echo nopy` ran past a 15 second kill, while
`python -c pass` and a heredoc with a body returned at once. NUL reads as a
terminal, so Python starts its REPL, fails on the console and loops, writing
1.7 MB/s of stderr that `2>/dev/null` hid. The Bash tool `timeout` did not
stop it: at the deadline the command moves to the background, which has no
time limit in a local session.

## Rules

1. Never feed an interpreter a script on stdin: no `python -`, `py -3 -`,
   `node -`, `python <<EOF`. Write the script to a file and run it by path
   (`python -I scratch/probe.py`), or use `-c` or `-e` for one expression.
2. Put a real timeout on every command that could wait: `timeout -k 5 60 cmd`
   in Git Bash or Linux. It killed the whole process tree here;
   `--foreground` did not. Set the Bash tool `timeout` just above it.
3. Never use a bare `run_in_background`. Wrap the command, redirect its
   output and close stdin: `timeout -k 30 1800 cmd > log 2>&1 < /dev/null`,
   with the bound at about three times the usual duration. Commands that
   `AGENTS.md` routes through the launcher keep using it; it is its own timeout.
4. PowerShell has no GNU `timeout` (`timeout.exe` only sleeps). Use
   `$p = Start-Process -PassThru ...; if (-not $p.WaitForExit(15000)) { taskkill /T /F /PID $p.Id }`.
   `Stop-Process` leaves the children running.
5. Never wait with `until ...; do sleep` or `tail -f`: neither ends when the
   job dies. Follow the run as the `long-command-watch` skill describes.
6. Close stdin on anything that might read it: `< /dev/null` in sh,
   `$null | program` in PowerShell. This does not fix rule 1.
7. Keep stderr visible on probes. Ask `command -v tool` or `Get-Command tool`;
   do not write `2>/dev/null || echo ...`.

## When something is stuck

- A call past its bound is stuck. Stop its task (that ended the whole tree
  here), list processes with their command lines, and kill only PIDs your
  session started, with `taskkill /T /F /PID` or `kill`.
- Before finishing, stop every background task you started.
- Orchestrator: note each delegated agent's start time and expected duration.
  When one tool call runs past twice that with no new output, stop the agent
  and re-dispatch with the cause in the brief.
"#;

pub(super) const BODY_LONG_COMMAND_WATCH: &str = r#"
# Run a long command through the launcher

Run every command that may take more than about a minute — preflight,
`cargo test`, `pnpm gui-smoke`, a `git commit` that runs the gate — through
`scripts/watch-command.mjs`, and wait for its events. Do not write a wait loop,
poll the log, or pipe the command through `tee`.

```sh
node scripts/watch-command.mjs --heavy --name "preflight-$(git rev-parse --short HEAD)" -- cargo xtask preflight --merged
```

On the laptop add `--heavy` to every cargo-heavy command — preflight,
`merge-check`, a narrow `cargo test`, a mutation sweep — so it waits for the
one build slot. Do not add it to `git commit`; the pre-commit hook takes the
slot itself.

Give every run a name no other run in the worktree uses, such as the head's
short sha above or `preflight-<pr>-<short sha>` for a reviewer. `<name>` is
the stem of the log, done and events files, and every session in one worktree
shares `<dir>`, so a second run under the same name overwrites the first run's
files.

A merge does not need the full preflight, so an implementation session does not
run it for one
(`docs/contributing/workflow.md#one-check-of-the-merged-tree-run-last`).

Start it as a background command (Claude Code: Bash with `run_in_background`;
Codex: a background terminal session) and then do other work or end the turn.
The launcher closes the command's stdin, writes its output to
`<dir>/<name>.log`, owns its whole process tree, and prints one JSON line per
event. The completion notice carries every event in order. `<dir>` defaults to a
folder per worktree under `<tmp>/iqleb-watch`; each event names its log.

That notice is the only wait a run needs: it comes once, however the run ends,
so start no second command that waits for it. To wait for a run that another
session or agent started, run this as a background command:

```sh
node scripts/watch-command.mjs --follow <dir>/<name>.events
```

It waits up to 60 seconds for the events file, replays it and ends with the
run. After `finish` it exits with the command's exit code. It exits 1 after
`missing` (the file never appeared) or `died` (the launcher was killed, so no
`finish` event or done file will come; rerun the command). For a follow-up
step append `&& <next>` to run it only after success, or `; <next>` to run it
however the run ended. Never wait with `until ...; do sleep`, `tail -f` or a
grep for expected output: when the job dies or words its output differently,
such a wait never ends.

For a push in the middle of a run (Claude Code), start `Monitor` with the same
`--follow` command. Never run the launcher
itself inside `Monitor`: its 30-minute deadline would kill the command. Re-arm
the monitor when it expires.

## Events

- `finish`: `exit` mirrors the command's exit code, or is 124 when the
  launcher killed the tree. `status` is `exited`, `killed` or `failed`
  (could not start, exit 127); `reason` says why. It carries the last log
  lines and the error and warning counts, and `<dir>/<name>.done` holds
  `EXIT=`, `STATUS=` and `REASON=`. Judge the run from these and the log,
  never from the notice alone. Read the log for output you must quote, such as
  the preflight summary block.
- `alert`: the first error line or warning line seen. The run continues; act
  only if the line shows it is pointless.
- `stall`: no output and no process-tree CPU progress for `--idle`. It lists
  the tree with CPU times. The launcher kills the tree after `--grace` more
  seconds unless progress resumes (`resumed`). Find what the tree waits on —
  a prompt, a lock, the network — and fix it, or stop the background task to
  end it sooner.
- `cap`: the run passed `--hard-cap` but is still making progress. It is
  killed at the cap plus `--grace`; a command that finishes inside that grace
  period is not cut off.
- `suspended`: the host slept for `gapSec`; that time counts toward no timer,
  and `durationSec` still includes it.
- `wait`: another process holds the build slot; it names the owner and its
  `state`, and the wait counts toward neither `--idle` nor `--hard-cap`.
  `unknown` is an `owner.txt` written by hand or on another host and is never
  taken over. A lock folder without `owner.txt` for 30 seconds is taken over.
- `acquire`: the slot is yours; `waitedSec` is the wait and `takeover` names a
  dead owner it replaced, or `{ "text": null }` for a folder without an owner.
- `alert` of kind `heavy-slot`: you are first in the queue and have seen no
  live owner for five minutes; the launcher keeps waiting. Look at the lock it
  names.

## Timing

Defaults are `--idle 600 --hard-cap 7200 --grace 300` seconds. Progress is log
growth or tree CPU time, so a silent cold build is not a stall. A kill needs
no progress for idle plus grace, or the cap plus grace, and it takes the whole
tree and writes the reason to the sentinel. Raise `--idle` for a step that is
silent and cheap, such as waiting on cargo's build-directory lock, and set
`--hard-cap` to about three times the usual duration. Do not wrap the launcher
in GNU `timeout`; it is the timeout. The derivation and limits are in
[`docs/contributing/long-command-watch.md`](../../../docs/contributing/long-command-watch.md).

## Processes that outlive the command

The launcher sweeps whatever the command left running, such as the headless
browser tree from `pnpm gui-smoke`, and reports the count as
`killedProcesses`. `--keep-orphans` leaves them alone. A pipe held open by an
orphan cannot delay the launcher's completion, since the child writes to a
file, not to the launcher's pipes.

## Commands run directly

A short command run without the launcher still needs stdin closed. A program
that reads stdin to EOF — Node's `for await (const chunk of process.stdin)`,
Python's `sys.stdin.read()`, PowerShell's `[Console]::In.ReadToEnd()` — hangs
silently under a runner that holds a pipe open, including the hook scripts
under `.claude/hooks` and `.codex/hooks`. In sh, append `< /dev/null`. In
PowerShell, which rejects `<`, pipe `$null` into a native program
(`$null | node script.mjs`), never into a cmdlet. Give a command that needs
input a source that ends, such as a file or a producer that exits.

On Windows, `python3` can resolve to the Microsoft Store alias under
`WindowsApps`, which shadows the real interpreter and stalls or fails to
launch when stdin is not a console. Run `py -3`, or the interpreter's full
path, with stdin closed. Check a named WSL distro with
`$null | wsl.exe -d <name> -- true` before relying on it.

## State the launcher cannot see

For a CI run, a deploy or a queue drained elsewhere, poll only with a
deadline-bounded loop and intervals of 30 seconds or more, and read
[`docs/ci.md`](../../../docs/ci.md#current-actions-status) first. Wait on a
file or a run ID, never `pgrep -f`, which matches the shell asking the
question. Anchor log greps (`^error`, not `error`, which matches `thiserror`).
Before finishing, stop every background job you started that is not meant to
outlive the task.
"#;

pub(super) const BODY_PARQUET_FUZZ: &str = r#"
# Validate Parquet fuzzing changes

Use a nightly Rust toolchain. The suite builds every target with ASan and
overflow checks. No workflow runs the targets, because its log would publish crash inputs; use
the local commands below. Manual campaigns run
600+ seconds. See
`docs/engineering/fuzz-runs.md` for the full budget-tier table and per-run
results.

```sh
cd core
rustup run nightly cargo fuzz run parquet_read -- -max_total_time=60
rustup run nightly cargo fuzz run parquet_walk_diff -- -max_total_time=60
rustup run nightly cargo fuzz run parquet_page_header -- -max_total_time=60
```

Never commit a seed that panics or OOMs with current guards. Every committed
seed must replay cleanly through `core/tests/malformed_inputs.rs`, covered by
`cargo test --workspace --locked`.

`parquet_read` preserves footer structure with its custom mutator.
`parquet_walk_diff` compares the IDL walk to the bare decoder in an ASan
RSS-capped child; a dead child is a finding and its corpus is deliberately
empty. Consult `core/fuzz/README.md` and `docs/engineering/fuzz-runs.md`
before classifying a result. Distinguish a new guard gap from a known
near-miss, arithmetic overflow in Iqleb, missing nightly tooling, and a
platform that cannot apply the Linux memory cap. Report the exact target,
duration, result, and corpus.
"#;

pub(super) const BODY_PR_READY: &str = r#"
# Check PR readiness

Do this after the commit through the gate and the independent review with
its fixes, before the tests on the merged result and the merge
(`docs/contributing/merging.md`).

1. Do not merge `origin/main` for the evidence; merge it only to resolve a
   conflict GitHub reports, never rebase a pushed branch, and never
   force-push without explicit user authorization.
   Only checking whether it merges: see `docs/contributing/workflow.md#trying-a-merge`.
2. Run `node scripts/ci/comment-only.mjs --base origin/main --merged`. If it
   accepts, paste its output. Otherwise
   the narrow tests of the change pass and their commands are in the body.
   A change that moves code (a split) also runs `node scripts/move-proof.mjs`
   and pastes its block (`docs/contributing/workflow.md#proving-a-code-move`).
   A PR that changes `Cargo.lock` or a `Cargo.toml` runs
   `cargo xtask merge-check --tests` (or `cargo test --workspace --lib`) on a
   Linux host and quotes the result; a Windows preflight alone is not
   evidence for it.
3. Read the canonical current Actions status in
   [`docs/ci.md`](../../../docs/ci.md#current-actions-status): its
   `Live checks` line alone says which checks, if any, run on a PR. Never
   dispatch a workflow or claim a check. Wait for each listed check, and no
   other, before the merge.
4. Confirm scope and acceptance criteria against the issue, and check open
   issues and PRs for overlap (`gh issue view <num>`, `gh issue list`, or your
   GitHub tooling). Follow `docs/architecture/concurrency-and-hot-files.md`
   and `docs/contributing/workflow.md` for ownership and coordination.
5. Confirm every user-visible change has the correct
   `docs/changes/issue-<num>.md` fragment, and that implementation changes did
   not leave stale docs.
6. For classifier-rejected `src-tauri`, `#[cfg(windows)]`, or sparse-package
   changes, record the exact manual or build evidence and do not imply unrun
   CI coverage.
7. Confirm the PR body uses `Closes #<num>` only if every acceptance criterion is met and `Refs #<num>` otherwise, with a `## Left undone` section naming a numbered issue per unmet criterion (`docs/contributing/workflow.md#closing-rules`), and the branch
   is `feature/issue-<num>-<slug>`. A hosted session on a branch its
   environment assigned keeps that branch and names `#<num>` in the PR title
   instead; never rename an assigned branch or push elsewhere.
8. Confirm the commits and the PR text you wrote carry no tool attribution
   (`AGENTS.md`).
9. Fill the three sections of the PR template and the parts the changed paths
   need (`docs/contributing/workflow.md#pr-body`), with a `mutation-sweep-v1`
   block listing the mutants when the PR needs a sweep, with the verdicts of
   the run made before the merge. Write no sha, job result or Evidence section.
10. After the last push, run `node scripts/ci/resolver-selfcheck.mjs --body <file>
    --no-evidence` and fix every `FAIL` (`docs/ci/gates.md#resolver-selfcheck`).

A PR is ready to merge when the review findings are fixed, the narrow
tests or the classifier pass, and all platform gaps, scope exceptions, and
documentation effects are explicit.
"#;
