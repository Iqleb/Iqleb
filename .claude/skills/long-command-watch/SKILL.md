---
name: long-command-watch
description: Use when running a command that may take over a minute, such as preflight, or when one hangs or stalls.
allowed-tools:
  - Bash
  - Monitor
---
<!-- AUTO-GENERATED — do not edit by hand. Run `cargo xtask gen-agent-skills`. -->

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
