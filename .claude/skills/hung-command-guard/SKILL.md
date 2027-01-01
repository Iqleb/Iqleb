---
name: hung-command-guard
description: Use before a shell command that reads a script from stdin, hides stderr, or could run without a hard time limit.
allowed-tools:
  - Bash
---
<!-- AUTO-GENERATED — do not edit by hand. Run `cargo xtask gen-agent-skills`. -->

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
