# Stopping hung commands

This page records the measurements behind the [`hung-command-guard`](../../.agents/skills/hung-command-guard/SKILL.md) skill: why an interpreter that reads its script from stdin can hang on Windows, what stops such a process tree, and why the skill is built on plain timeouts. The agent-facing rules are in that skill. The reasoning for the launcher is in [`long-command-watch.md`](long-command-watch.md).

The reference case is `python - <<'EOF' 2>/dev/null || echo nopy` with an empty heredoc body. Without a time limit, one run of it lasted more than 13 hours.

## Cause, measured

Conditions: Windows 11, Git Bash, Python 3.14.3, every probe under a hard kill.

| Command | Result |
| :- | :- |
| `python - < /dev/null`, `py -3 - < /dev/null`, `python -I - < /dev/null` | Ran past a 15 second kill |
| `python -` with an empty heredoc | Ran past a 15 second kill |
| `python - 2>/dev/null \|\| echo nopy` | Ran past a 15 second kill |
| `python -c pass`, a heredoc with a body | Returned in 0.1 s |
| `true \| python -`, `$null \| python -`, `node - < /dev/null` | Returned at once |
| `python - < /dev/null` and the empty heredoc, with `PYTHON_BASIC_REPL=1` | Exited in 0.2 s |

The cause is the NUL device, not stdin in general:

1. `sys.stdin.isatty()` is `True` when stdin is NUL. Windows has no terminal devices, so the C runtime reports any character device as a terminal (eryksun, <https://bugs.python.org/msg280498>).
2. Python 3.13 and later then start the `_pyrepl` REPL, which fails on the missing console (`WinError 6`, `WinError 123`) and starts again, forever.
3. The loop wrote 21 to 26 MB of stderr in 15 s, about 1.7 MB/s, which `2>/dev/null` discarded.

### The Bash tool timeout is not a kill

A Bash tool call that passed `timeout` was reported as `moved to the background` and kept running. The Claude Code tools reference says that a foreground command that reaches its timeout is moved to the background, and that a local interactive session puts no time limit on a background command. Stopping the task ended the whole tree.

`CLAUDE_CODE_DISABLE_BACKGROUND_TASKS=1` makes the command stop at the timeout instead, but also turns off `run_in_background` and `Monitor`. That was not run here.

### A stall watcher cannot see this hang

The REPL loop grows the log and burns CPU, which the launcher counts as progress. Under `scripts/watch-command.mjs --hard-cap 10 --grace 3` it was killed at the cap, with 34 MB of log in 14 s. With the defaults the kill comes after the 7200 s cap plus 300 s grace, about 2 h 5 min, with 13 GB or more of log by extrapolation.

## What stops a hung tree on Windows

Each row ran `bash -c "python - MARK < /dev/null"` or a variant, and counted the processes with the marker that were still alive 1.5 s after the stop.

| Mechanism | Result |
| :- | :- |
| `taskkill /T /F /PID` after `WaitForExit(ms)` | whole tree gone |
| Job object, `TerminateJobObject` at the deadline | whole tree gone |
| GNU `timeout 6`, `timeout -k 2 6`, nested `bash -c` | whole tree gone in 6.2 s |
| GNU `timeout --foreground 6 bash -c ...` | python and bash survived |
| PowerShell `Stop-Process -Id` (what `Wait-Process -Timeout` leaves you with) | python and three bash survived |
| Claude Code `TaskStop` on a backgrounded command | whole tree gone |
| `timeout 6 cmd` with `run_in_background` | exited at 6 s with status 124 |

PowerShell's `timeout` is `C:\windows\system32\timeout.exe`, which only sleeps.

The simplest wrapper for foreground and background commands on Windows and Linux is GNU `timeout -k 5 <seconds>`, available in Git Bash and on Linux. On Linux it signals the whole process group; that was not run here.

## Design choices

- The skill is built on `timeout -k`, without the launcher and without polling. The launcher costs about three times the tokens and would let the reference case run for about two hours.
- `PYTHON_BASIC_REPL=1` is in the `env` block of `.claude/settings.json`. It removes this cause for Python 3.13 and later at the source.
- No `PreToolUse` hook on `Bash` denies an interpreter that reads its script from stdin, or a `run_in_background` command that does not start with `timeout`. Such a hook would deny the background `node scripts/watch-command.mjs` launches that `AGENTS.md` requires for a command that may take over a minute.
- `CLAUDE_CODE_DISABLE_BACKGROUND_TASKS=1` is not set. It would make the tool timeout a real bound, but it removes `run_in_background` and `Monitor`, which the launcher relies on. It is worth choosing only together with retiring the launcher.

## Not verified

- The Linux behavior of every row above, since only Windows 11 was run.
- That `CLAUDE_CODE_DISABLE_BACKGROUND_TASKS=1` stops the whole tree.
