# Watching long commands

This page explains why [`scripts/watch-command.mjs`](../../scripts/watch-command.mjs) is the one launcher for long commands, how its timing policy is derived, how its build slot, file names and run ledger work, and what it does not do. The agent-facing procedure, including which commands take `--heavy`, is the [`long-command-watch`](../../.agents/skills/long-command-watch/SKILL.md) skill; this page holds the reasoning.

```sh
node scripts/watch-command.mjs --name <label> -- <command>
```

`node scripts/watch-command.mjs --help` lists every option.

The launcher exists because a session cannot see into a command it started. These failures were observed without it:

- A pre-commit gate sat for about three hours with its `cargo test` step idle at 0.7 seconds of CPU.
- A preflight finished 2 hours and 20 minutes before the waiting session noticed.
- Programs that read stdin hung.
- Orphaned grandchildren held a pipe open.

## What an agent can be woken by

Only the facts below were established for this comparison. The Claude Code facts come from its tools reference and headless-mode documentation. The Codex facts could not be verified and are treated as unknown.

### Background Bash calls

A Bash call with `run_in_background` returns at once, and the session is notified when the process exits. The documentation does not say what the notice contains or whether an orphaned grandchild that holds the output pipe delays it; in this repository it has done so.

A local interactive session puts no time limit on the call. Unattended runs (`-p`, the Agent SDK, CI, cloud) default to 30 minutes and cap at 2 hours.

### The Monitor tool

- `Monitor` turns each stdout line of a script into a notification and batches lines that arrive within 200 ms. Only stdout notifies; stderr goes to a file.
- A monitor expires after its `timeout_ms`, 5 minutes by default and 30 minutes at most, and is killed at expiry.
- A monitor that emits too many events is stopped automatically.
- It needs Git Bash on Windows and is unavailable on Bedrock, Vertex and Foundry or with telemetry disabled.

### Hooks and timers

Hooks can run asynchronously, and `asyncRewake` wakes Claude when a hook exits with code 2. It is a hook mechanism, not a process watcher, and wakeup of a fully idle session was not verified.

`ScheduleWakeup` and `/loop` wake the agent on a timer. That is polling with a different clock, so it is not a candidate.

### Codex

No push mechanism was verified. Its background terminal sessions are assumed to be read by asking the session again, which is polling. Any mechanism that must work there has to put its verdict on disk and on stdout, so that a single read answers every question.

## The options compared

Token costs are reasoned from the call pattern, not measured. A poll is one model turn: a tool call, its result and a re-read of the whole conversation from cache. That is a few hundred tokens of fresh text and the full context at cache-read price. A two-hour preflight polled every 30 seconds is about 240 such turns. A finish event is one line of roughly 300 to 700 characters.

### Wait loops over a redirect and a sentinel

The agent writes `cmd > log 2>&1 < /dev/null; echo EXIT=$? > done` under GNU `timeout`, then polls the sentinel or the log.

- Token cost is the highest. Every poll is a turn, and the agent derives the loop again each time, which invites a `pgrep -f` that matches itself and unbounded `until` loops.
- False-kill risk is high, because `timeout` is a bare wall-clock limit. Set near the normal duration, it cuts a healthy command off in its last minutes; set far above it, a stuck command wastes hours.
- False-stall risk is nil, since nothing judges stalls. For the same reason nothing reports one, so a silent hang looks like slow work until a human asks.
- The stdin and pipe traps are avoided only if the agent remembers the redirects every time.
- It has no idea about cargo lock waits or silent cold builds.

On Windows, GNU `timeout` and `timeout -k` from Git Bash ended a `bash -c` tree with a native Python child in 6.2 s, and `--foreground` did not ([measured](hung-command-options.md#what-stops-a-hung-tree-on-windows)). A deeper native tree, such as cargo and its rustc children, was not measured.

### A Node launcher with one line per event

The launcher closes the child's stdin and writes its output to a file, so that no grandchild can hold a pipe the launcher waits on. It watches the log and the process tree, and prints one JSON line when something happens. Inherited stdin and orphaned pipe holders are closed off by construction, because the child gets no stdin and only a file for output.

#### Cost and delivery

Run under Bash `run_in_background`, the whole run costs one launch call and one completion notice that carries every event in order. The cost is a single wake of a few hundred tokens regardless of duration.

The same events are appended to an `.events` file, which the launcher creates empty at start. `--follow` replays and tails that file, so a `Monitor` on `--follow` adds a push for stall, cap and first-error events during the run without owning the process. That separation matters: a launcher started inside `Monitor` would be killed, with its whole tree, when the 30-minute monitor deadline passes, which is shorter than a full preflight can take.

[Following a run](#following-a-run) describes how `--follow` waits and ends.

#### False kills and false stalls

False-kill risk is controlled by the [timing policy](#timing-policy) and is the lowest of the options. A kill needs one of these:

- a long period with no output and no CPU
- an exhausted grace period past a very generous cap
- an interrupt of the launcher itself

False-stall risk is the launcher's main weakness. Counting the CPU time of the tree as progress addresses it: a cold build is silent for minutes, but its rustc processes burn CPU the whole time.

The residual false stall is a command that is silent, nearly idle and legitimate, such as a build waiting on cargo's build-directory lock or a long download with no output. It is reported at the idle limit and killed only after the grace period on top. The agent therefore has the stall event, with the process tree and its CPU times, well before any kill, and the limits are options.

#### Process trees

The launcher remembers every process ever seen in the tree by `pid` and start time (`key`). After the command exits it sweeps the survivors, along with any newly spawned children of those known survivors. That is what removes an orphaned headless browser.

On Linux the launcher reads `/proc` and adds process-group membership to parent links.

On Windows:

- Node cannot create a job object itself, so the launcher walks parent links from a process snapshot each sample and kills every member, checking creation time to avoid reused identifiers.
- Parent links miss a process whose parent exited between two samples. Git for Windows starts a hook through `env`, and the hook's `bash.exe` has a parent outside the tree. With parent links alone, a killed `git commit` leaves the hook running, which can later run a preflight that no commit waits for.
- On x64 the compiled sampler therefore also puts the command in a Windows job object, and every member of the job is part of the tree.
- The job is skipped with `--keep-orphans`, which leaves processes that outlive the command running. Node's own job ends its members when the launcher exits, and a nested job would pass that on to the kept processes.
- Once Node reports the command's exit, its former `pid` is never matched or walked as a parent during the sweep (`includeRoot: false` in `treeOf` and `selectMembers`). The `killTreeOrRoot` fallback (`taskkill` and `process.kill`) targets the root `pid` only while it is still running.
- On x64 the compiled helper (`IqlebWinProc`) verifies the exact 64-bit FILETIME creation time returned by `GetProcessTimes` against the raw decimal string from the snapshot before it calls `TerminateProcess`. This closes the reuse window between snapshot and kill. `process.kill` is used only when no compiled helper is available, never after a creation-time mismatch or helper error.

### Harness-only options

- Bash `run_in_background` alone gives the single completion wake for free, but no timeout, no stall detection and no process-tree kill, and an orphan that holds the pipe can delay the notice. Its false-kill risk is zero. Its false-stall risk is not applicable, because it detects nothing.
- `Monitor` over `tail -f` of a log makes lines into events, but costs a notice for every line that survives the filter and expires after at most 30 minutes. It says nothing when the log goes quiet, which is the exact failure to catch.
- Hooks do not watch processes.
- Timer wakeups are polling.
- For Codex there is nothing verified to rely on.

The harness options are worth using as delivery channels for the launcher's events. None of them replaces it.

### Conclusion

The launcher is the best option on every axis that matters here:

- one wake per run in the common case
- optional push for stall and error events
- a bounded and explained kill
- a whole-tree kill on both platforms
- no dependence on which harness started it

It is a Node script with no dependencies, tested under the `node-script-tests` suites.

## Timing policy

A bare wall-clock limit has to guess one number for a command whose duration ranges from 95 seconds to over an hour depending on caches. The launcher uses these four settings instead, and checks the log and the process tree every `--sample` seconds (5 by default):

| Setting | Default | Meaning |
| --- | --- | --- |
| `--cpu-step` | 1 second | CPU time of the tree that counts as progress |
| `--idle` | 600 seconds | Time without progress that is a stall |
| `--hard-cap` | 7200 seconds | Total runtime after which the command is on borrowed time |
| `--grace` | 300 seconds | Time added before any kill |

With the defaults, a silent, idle command is reported as stalled at 10 minutes and killed at 15 minutes, with a wake that explains it.

Raise `--idle` for a step known to be silent and cheap, and `--hard-cap` to about three times the usual duration of a step that is slow on a cold cache. The cap is an upper bound on waste, not a prediction, so it can be generous.

### Progress

Progress is any growth of the log file, or at least `--cpu-step` seconds of tree CPU time since CPU time last counted as progress. CPU time is summed over the processes in the tree and counted per process, so an exiting child does not hide the CPU of the rest. A noisy idle process burns far less than a second of CPU per idle window; a compiling build burns that every second.

Each check reads the log size after it has sampled the processes, so output written while a slow sample runs counts as progress at that check and not at the next one. CPU time is as old as the sample. Set `--idle` well above the time a sample takes on a loaded machine, which can be seconds.

### Stall

A stall is no progress for `--idle` seconds. It emits one `stall` event that names the tree with CPU times and the last log lines. If progress resumes, a `resumed` event follows and nothing is lost.

A check whose process sample was still running when the command ended judges nothing, neither a stall nor the cap: the tree is empty because the command is finished, not because it is idle. Otherwise a 22 second sample on a loaded machine could report a 9 second command as stalled.

### Hard cap and grace

At the cap a healthy command gets one `cap` event and is left running.

A stalled command is killed only when it has made no progress for the idle limit plus the grace. A command past the cap is killed only at the cap plus the grace. A command that is still working when the cap passes therefore has the grace period to finish, so a run whose last minutes arrive just past the cap is not cut off.

### Kill

A kill always takes the whole tree. It writes `EXIT=124`, `STATUS=killed` and one of these reasons to the [done file](#exit-codes-and-the-done-file), and reports the same in the `finish` event:

- `REASON=stalled`
- `REASON=hard-cap`
- `REASON=signal:<name>`, when the launcher itself is interrupted

The kill is immediate (`SIGKILL` or termination), because only a command that is stuck, far past a generous cap, or still running when the launcher itself is interrupted gets one.

### Host sleep

A recognized host sleep counts toward no timer. When two checks are at least 120 seconds plus `--sample` apart, the launcher takes the gap as host sleep, moves the idle, cap and grace clocks forward by it and emits one `suspended` event with `gapSec`. The `finish` event carries the sum as `suspendedSec`; its `durationSec` and the run ledger stay wall time.

A check delayed by load stays below that limit, since a process sample gives up after 45 seconds and the one-time build of the Windows sampler after 30.

Without this rule a laptop sleep gets a healthy preflight killed at the cap. That was observed on 2026-12-15 with a sleep of 56 minutes, which another launcher that printed once a minute showed as one gap of 3383 seconds.

## Commands that never use the launcher

The launcher bounds a command that is started through it. A direct shell call that reads a program from stdin is not bounded by anything the launcher does. For example, `python - <<'EOF' 2>/dev/null || echo nopy`, started by a delegated agent, ran for over 13 hours.

Checked on Windows 11 with Git Bash and Python 3.14, under a 15 second kill:

- `python - < /dev/null`, `py -3 - < /dev/null`, `python - <<'EOF'` with an empty body and `python - 2>/dev/null || echo nopy` all kept waiting.
- `python -c pass` and a heredoc with a real body returned at once.

Stdin on NUL reads as a terminal, so Python starts a REPL that fails and restarts without end, writing about 1.7 MB/s of stderr.

The launcher would not catch it early either. That loop grows the log and burns CPU, which counts as progress, so only the hard cap ends it, after about 2 h 5 min at the defaults. The Bash tool `timeout` does not bound a direct call, since a foreground command that reaches it moves to the background, which has no time limit in a local session.

The `hung-command-guard` skill therefore carries these rules, built on plain `timeout -k` instead of the launcher:

- Scripts go in files.
- Every command that could wait, background ones included, runs under a real timeout. A command that `AGENTS.md` routes through the launcher keeps using it, because the launcher is its own timeout.
- Probes keep stderr visible.
- An orchestrator stops a delegated agent whose one tool call has outlived its task.

The measurements and the design choices are in [`hung-command-options.md`](hung-command-options.md).

## Heavy slot

`--heavy` takes the host-wide slot `~/.iqleb-heavy-lock` (`IQLEB_HEAVY_LOCK` overrides it) with one `mkdir` before the command starts. `--hold` does the same for the pre-commit hook's foreground cargo; it writes no log or done file, and the [timing policy](#timing-policy) does not apply to it.

- A `--heavy` run inside another (`IQLEB_HEAVY_HELD`) reuses the outer hold.
- `cargo xtask preflight` runs itself again under `--hold` when that variable is not set.
- The launcher frees the slot on every exit except a forced kill, which the next waiter takes over.

### Using the slot

The slot is one queue for every worktree of the host, so hold it for one cargo step at a time. Do not wrap a script of your own that also runs `git` or `gh`, waits for something or runs several unrelated builds: every other session waits for all of it. The repository commands that are printed with `--heavy`, such as the preflight and `diff-fixtures`, stay as printed.

Start a `--heavy` command in the background, because the wait alone can exceed the time limit of a foreground tool call.

### Waiting and the timers

The wait counts toward neither `--idle` nor `--hard-cap`, also when the waiter runs inside a watched command, such as the hook under a watched `git commit`.

A launcher gives its command `IQLEB_WATCH_WAITS`, a list of `<dir>/<name>.waits` folders, its own after any it inherited. A waiter keeps a file named by its pid in each. A launcher moves its idle, cap and grace clocks past every check at which such a process is running. While any process in the tree waits, the run therefore has no time bound, also when another process in that tree holds the slot. A waiter that finds no live owner still raises its `heavy-slot` alert.

### The owner record

`owner.txt` in the lock folder holds one JSON line:

| Field | Content |
| --- | --- |
| `pid` | The launcher's process id |
| `key` | The launcher's pid and process start time |
| `child` | The command's key |
| `host`, `cwd`, `name`, `command`, `start` | Where, under which name, what and when |

Each key comes from a process snapshot, which can fail or time out while a full preflight loads the machine. The launcher therefore retries a second apart: up to five snapshots for its own key, before it takes the slot, and for the command's key until it is found or the command exits.

A waiter judges the owner at each poll:

| State | Condition | Effect |
| --- | --- | --- |
| Alive | Either key is running | The waiter waits |
| Dead | Neither key is running. A reused pid reads as dead, because its start time differs | The slot is taken over at the next poll |
| Unknown | An `owner.txt` written by hand, an empty `owner.txt`, a record from another host, or a poll whose process list does not include the waiter itself | The slot is never taken over, and the `wait` event prints the text of the record |

Remove an unknown lock only once you know its session is idle.

### Wait events

A waiter prints `wait` again only when the text of `owner.txt` changes: when it names a new owner, or when the same owner's record gains the command's key.

A missing `owner.txt` after the first `wait` is not reported and leaves the reported owner as it was. That gap is not a new owner: removing a lock folder deletes `owner.txt` before the folder, and a launcher creates the folder before it writes `owner.txt`. Reporting it would give a second `wait` with `{ "text": null }` whenever a poll lands in the gap.

A waiter that has reported no owner yet and has no live ticket ahead still reports a folder that has no `owner.txt`, with `{ "text": null }`. An owner that appears in the folder later gets its own `wait`.

A waiter that is first in the queue and sees no live owner for five minutes (`IQLEB_HEAVY_ALERT_MS` overrides the bound) prints an `alert` event of kind `heavy-slot` with the lock and its owner, once per bound, and keeps waiting.

### A folder without an owner record

A folder that still has no `owner.txt` 30 seconds after its last change (its mtime) is taken over by the first waiter in the queue, with `takeover` `{ "text": null }`. A launcher that is killed or runs out of disk between its `mkdir` and the rename of its `owner-<pid>.tmp` leaves such a folder, and every later `--heavy` command and commit gate would otherwise queue behind it.

Only a missing `owner.txt` counts. A read that fails otherwise, such as with `EACCES` or `EIO`, keeps the waiter waiting.

The folder is also kept while it holds an `owner-<pid>.tmp` that meets one of these conditions, because that can be a live owner whose rename was refused:

- Its name holds the pid of a running process.
- Its record is alive or unknown by the test for `owner.txt`.
- It cannot be read.

The takeover checks under `<lock>/reap` that the folder is still the one it judged old, so a folder another launcher has just created is kept.

A launcher that stalls between its `mkdir` and its record, for example while the machine sleeps, may lose its folder that way. It compares the folder's identity (device, file id and creation time) before and after it writes, and queues again instead of running when the folder is no longer its own or its record is gone.

A launcher whose owner record cannot be written removes the folder it created and fails.

### Takeover and release

A takeover holds `<lock>/reap`, re-reads `owner.txt` and renames the folder away, so two waiters never both take the slot. If a waiter reports a dead owner but never acquires, a takeover was interrupted: delete `<lock>/reap`.

A release renames the folder away too. On Windows that rename is refused while any process holds a file in the folder open, such as a waiter reading `owner.txt` or a virus scan. The launcher then deletes `owner.txt` and renames again, because on NTFS a delete frees the name even while the file is open. Without that, the folder would stay and the next waiter would take it over as dead.

If the second rename also fails, the launcher writes the record it removed back into `owner.txt`, so the folder does not become an unknown lock that no waiter takes over.

A takeover of a folder without `owner.txt` deletes nothing when the rename is refused. It tries again once the folder has been untouched for 30 seconds, because the attempt itself changes the folder's modification time. A record found there by then belongs to a launcher that has just woken up.

### Queue order

Waiters take the slot in arrival order. A launcher that cannot claim the slot at once writes a ticket, `<lock>.queue/<ms since epoch>-<pid>.json`, that holds its owner record. It claims the slot only when no live ticket is older than its own, and deletes its ticket once it holds the slot or stops waiting.

- A ticket whose launcher is dead is deleted by the next waiter that reads it. Dead is judged by the same key test as for `owner.txt` or, when that test cannot tell, by its pid not running.
- A ticket that cannot be read or parsed counts as live while it is under a minute old, since a virus scan can hold a fresh file open, and is deleted after that.
- A waiter whose own ticket was deleted writes a new one, at the back.
- Only a waiter with no live ticket ahead takes over a dead owner, so the `takeover` on an `acquire` line is its own.

A waiter prints a `queue` event (`ahead`, `waitedSec`) when the number of live tickets ahead of it changes, and at least once a minute, so an outer watcher of a waiting command sees output instead of a stall.

### Variables for the tests

| Variable | Effect |
| --- | --- |
| `IQLEB_WATCH_KEY_FAILURES=<n>` | The first `n` key lookups fail |
| `IQLEB_WATCH_KEY_HOLD=<file>` | Key lookups fail while that file exists, so a test decides when the key is written |
| `IQLEB_WATCH_CLAIM_HOLD=<file>` | The launcher stalls between its `mkdir` and its record while the file exists |
| `IQLEB_WATCH_OWNER_FAILURES=<n>` | The first `n` writes of the owner record fail with `ENOSPC` |
| `IQLEB_WATCH_WAIT_BEAT_MS` | Overrides the one-minute interval of the `queue` event |

## Exit codes and the done file

The launcher exits with the code in this table. Except after a usage error or a failure of the launcher itself, it also writes the code to `<dir>/<name>.done`, as the lines `EXIT=`, `STATUS=`, `REASON=` and `DURATION=`.

| Exit code | `STATUS` | Meaning |
| --- | --- | --- |
| The command's own | `exited` | The command ended by itself. A command ended by a signal gives 128 plus the signal number |
| 124 | `killed` | The launcher killed the tree; `REASON` says why ([kill](#kill)) |
| 127 | `failed` | The command could not start |
| 130 | `failed` | The launcher was interrupted while it waited for the heavy slot, so the command never ran |
| 2 | None | Usage error, such as a missing `-- <command>`; nothing ran |

A command can itself exit with 124, 127, 130 or 2, so read `STATUS` to tell the cases apart.

## Following a run

`node scripts/watch-command.mjs --follow <dir>/<name>.events` follows a run that another session started.

`--follow` ends when the run ends, however it ends, or when no events file appears:

| Situation | Last event | Exit code |
| --- | --- | --- |
| The run finished | `finish` | The launcher's [exit code](#exit-codes-and-the-done-file) |
| The launcher itself was killed, so it wrote neither a `finish` event nor a done file | `died` | 1 |
| The events file did not appear within `--follow-wait` seconds (60 by default) | `missing` | 1 |

`--follow <file> && <next>` therefore runs the next step only after a success.

An empty `--follow` value exits 2 and never runs a command given after `--`, so an allow rule for `--follow` cannot start one.

### How a dead launcher is detected

The signal comes from the operating system. The launcher listens on a named pipe (a Unix socket in the temporary folder elsewhere) for as long as it lives and writes the address to `<dir>/<name>.live`. `--follow` connects to it, and the system closes the connection when the launcher ends. A process ID would not do: Windows reuses them, so a dead launcher could look alive.

When the connection closes, or when no launcher listens at the address any more, `--follow` reads the events file once more, so a run that finished normally is never reported as `died`.

`--follow` does not watch its own parent. Under Git Bash the parent of a Node process is a stub that outlives the shell, so such a check does not fire. A follower whose session is gone ends with the run it follows.

### Why not a wait loop

A wait loop has no end condition of its own when the job dies or words its output differently. Observed on 2026-12-15, all on jobs that had ended:

- Four `until ...; do sleep 5; done` shells ran for 18 to 25 hours. One waited for `# fail` from a Node test run, whose default reporter prints `ℹ fail`. Three waited for the done file of a launcher that had died.
- Two `tail -F` watchers ran for 28 and 54 hours. `tail -F` has no end condition.

A time limit on such a wait would only bound the waste and could not say what happened.

## Naming a run

`--name` is the stem of the log, done, events and live files. The default directory is `<tmp>/iqleb-watch/<folder>-<hash>`, one per worktree: the folder name and a hash of the path of the Git worktree that holds `--cwd`, or else the current directory (that directory itself outside a repository). Sessions in different worktrees can therefore use the same name, and sessions in one worktree still share it.

A launcher removes the done file, replaces the live file and truncates the log and events files of its name when it starts. Two runs under one name in one folder therefore share one set of files: the later run erases the earlier run's verdict, and a session waiting on the earlier run can read the other head's result as its own.

A run whose result is evidence therefore takes a name no other session uses: `preflight-<pr>-<short sha>` for a reviewer and `preflight-<short sha>` for an author's own head. Without `--name` the stem is the command's name and the launcher's process id, which is unique but says nothing in the run ledger.

`--cwd <dir>` runs the command in `<dir>`, for a session whose permissions refuse `cd`. A relative `--dir` still resolves against the launcher's own directory, and a relative `IQLEB_HEAVY_LOCK` against `<dir>`.

## Run ledger

Every command the launcher finishes, and every run of the pre-commit gate, appends one JSON line to `iqleb-runs.jsonl` in the Git common directory (`git rev-parse --git-common-dir`), so worktrees of one clone share a single file. A command under `--hold` appends only the [heavy-slot lines](#heavy-slot-lines).

`.log` files are overwritten and a gate run leaves no log, so they give only lower bounds for run counts. The ledger gives the run counts and cargo minutes of the [three numbers to track](../engineering/workflow-throughput-design/decisions-and-metrics.md#three-numbers-to-track), and [`throughput-numbers.mjs cargo-minutes`](../ci/gates/pr-and-script-gates.md#throughput-numbers) reads it.

| Field | Meaning |
| --- | --- |
| `start`, `end` | ISO 8601 UTC times the command started and finished |
| `host` | `os.hostname()` |
| `cwd` | Directory the command ran in: `--cwd`, or else the launcher's own directory |
| `branch`, `head` | `git rev-parse --abbrev-ref HEAD` and `HEAD` in that directory when the run started; `null` outside a repository or before the first commit |
| `name` | The `--name` label; `pre-commit` for the gate |
| `command` | The command and its arguments joined by spaces |
| `status` | `exited`, `killed` or `failed`, as in the `finish` event |
| `exit` | Exit code, 124 when the launcher killed the tree |
| `seconds` | Wall time, to a tenth of a second |
| `lock` | `wait`, `acquire` or `release` on a heavy-slot line, which has no `status` or `exit`; `queue` events are not written to the ledger |
| `pid` | The launcher's process id on a heavy-slot line |
| `key` | The launcher's pid and process start time on an `acquire` or `release` line |
| `owner` | On a `wait` line, the owner record waited on, or `{ "text" }` for a folder without one or with a record that has no `key` |
| `takeover` | On an `acquire` line, the dead owner record it replaced, or `{ "text": null }` for a folder without one |

Summing `seconds` over-counts wall time when commands overlap: a preflight in one worktree and a fast gate in another each count their full minutes. Read a sum as machine-busy minutes, not elapsed minutes.

`IQLEB_RUN_LEDGER` set to a path writes there instead; set to an empty string it writes nothing. The launcher's own tests set it empty so they never touch the real ledger, and the hook tests run in throwaway repositories. A failed append is ignored and never changes the command's exit code.

### Heavy-slot lines

The launcher also writes `lock` lines:

- `wait`, with the `seconds` waited and the `owner`
- `acquire`, with the `key` and a `takeover` that names a dead owner it replaced
- `release`, with the `seconds` held

They carry no `status`, so sum run seconds over lines with `status`. Two `acquire` lines with no `release` between them mean the lock failed, unless the second names the first in `takeover`.

### Lines of the pre-commit hook

The pre-commit hook records itself through `node scripts/watch-command.mjs --record --name pre-commit --start <epoch-ms> --exit <code> -- <command>`, which appends the line and runs nothing. Its `command` is `cargo xtask preflight --profile fast` once the fast gate starts and `git hook pre-commit` for an exit before it, such as a refused stage or a comment-only commit. The exits up to the hook's `node` check write no line.

## Limits

### Judging a command

- The launcher judges a command by output and CPU. A command that waits on the network or on another process for longer than the idle limit, silently, is reported as stalled; raise `--idle` for it.
- A `stall`, `cap` or `resumed` event that falls due while a process sample runs is not emitted when the command ends before that sample returns; the `finish` event follows alone. This holds for a `stall` even when the idle limit had passed before the sample began. No event is owed: the sample no longer sees the ended tree, so the launcher cannot tell a command that sat idle from one that used CPU since the previous sample, and a `stall` exists to warn before a kill that can no longer happen.
- A command whose only idle time is the sample itself is never reported stalled.
- A sample takes about 0.3 seconds on an idle Windows machine and took up to 10.9 seconds with 114 launchers running at once. On Linux it reads `/proc` and rarely overlaps the command's end. A test of the launcher therefore keeps its command running until the event it expects is in the events file, and never relies on a check landing inside a fixed number of seconds.
- Error and warning alerts match lines, not meaning. The default warning pattern is `^\s*warning:`. Lines carrying Git's `LF will be replaced by CRLF` or `CRLF will be replaced by LF` line-ending notice are ignored for both alerts and counts, because they are constant noise on Windows. A `--warn-pattern` still sees every other line.
- Output not yet read when the command ends is read before the `finish` event, so a command that ends between two checks still raises its first alerts.

### Host sleep limits

- A host sleep shorter than the suspend limit still counts toward the timers.
- A sleep during which the command ends is not reported.
- A launcher blocked for longer than the limit by anything else is read as a sleep too, which delays a kill by that gap.
- A sleep during a process sample can add one `sampler` alert.
- The tests move the clock through `IQLEB_WATCH_CLOCK_SKEW_FILE`, a file of millisecond steps, one per line.

### Followers and killed launchers

- `--follow` cannot tell that a launcher died when there is no `.live` file, because the launcher's version does not write one or a sandbox refused it the socket. It then waits for the `finish` event alone.
- A `--follow` started before a rerun of the same name has replaced the old files reports how the previous run ended, `finish` or `died`. Give every run its own name.
- Outside Windows a killed launcher leaves its small `iqleb-watch-*.sock` file in the temporary folder.
- When a launcher is killed, its command also ends on Windows but may keep running on Linux. Check for it before a rerun after a `died` event.
- The slot binds only `--heavy`, `--hold` and the pre-commit hook. A launcher killed before its command's key is recorded (one process query after start) can lose the slot while cargo runs.

### Process sampling

- On Windows x64 the sampler is the compiled helper. Where that helper cannot be built, and on other Windows architectures, it is a `powershell.exe` CIM query. On Linux it reads `/proc`, and on other POSIX systems, such as macOS, the output of `ps`.
- Linux CPU time assumes the common 100 Hz clock tick.
- When a sample fails, the launcher reports one `sampler` alert per run and is in report-only mode until a later sample succeeds: output alone defines progress, a stall is reported but never killed, and the hard cap still applies. Without a sampler, a kill on POSIX takes the command's process group, so a descendant that left the group keeps running.
- On Windows without the compiled sampler there is no job object, and a descendant whose parent exited before a sample saw it escapes. The same holds after the sampler is restarted, which loses the job handle, and for a process started before the command joined the job. Every other descendant ends with the run, a background server it started included.
- Without the compiled sampler there is also no creation-time-verified `TerminateProcess` call, so termination falls back to `process.kill` (still excluding the exited root `pid` and matching `known` entries by `pid:created`).
- A process that starts and exits between two samples contributes no CPU and is never seen. On POSIX a descendant that left the process group, as a headless browser started detached does, is found through its parent link, so it must be sampled once before its parent exits to be swept afterward.

### Commands and platforms

- The launcher runs a program, not a shell line. Pass `sh -c '...'` or `bash -c '...'` for pipelines. On Windows a `.cmd` or `.bat` shim such as `pnpm` is run through `cmd.exe`.
- Only Windows 11 was exercised for this page. The Linux paths (`/proc` sampling and process groups) are written to be covered by the same tests; where CI runs them is stated in [Current Actions status](../ci.md#current-actions-status).
