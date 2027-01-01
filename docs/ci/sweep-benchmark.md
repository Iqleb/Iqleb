# Sweep benchmark

`scripts/bench-sweep.mjs` measures a full sweep and compares two of them offline.
It shows whether a speed change kept every named test and its outcome, and what it
did to the time. It changes no gate, records no sweep
ref and waives nothing: the merge rule stays [`merging.md`](../contributing/merging.md).

## Capture one run

Capture in a clean checkout of the commit to measure, not in the pooled merge
worktree. The command is the one `merge-batch.mjs sweep` runs, started directly,
so that no `refs/verify/*` ref is written and an already recorded pass cannot
skip the run. Keep the output folder outside the checkout; it must not exist yet.

PowerShell, from the checkout:

```powershell
$out = "$env:USERPROFILE\iqleb-bench"
New-Item -ItemType Directory -Force $out | Out-Null
$null | node scripts/watch-command.mjs --heavy --name bench-base-1 --dir $out\watch -- node scripts/bench-sweep.mjs capture --out $out\base-1 --condition warm --events $out\watch\bench-base-1.events -- cargo xtask preflight --profile full --all-steps
```

It ends with `EVIDENCE <file>@<digest> commit <sha> exit <code> wall <s>s`. Copy
`<file>@<digest>` and the commit into the report at once: the digest is what
pins the run. The folder then holds:

| File | Content |
| --- | --- |
| `evidence.json` | Commit, clean state, command, host, toolchain, environment digests, condition, wall time, heavy-slot wait, host pressure, file digests |
| `sweep.log` | Output of the sweep |
| `pytest.xml` | Named mockdata results of the same run; the capture adds `--junit-xml` to `PYTEST_ADDOPTS`, which changes no selection |
| `vitest.json`, `vitest.log` | Named frontend results from a **second** `vitest run` after a green sweep |

Vitest prints totals only, so its names come from that second run on the same
checkout. It counts only when its numbers of files, tests and outcomes equal the
totals in the sweep log, and its time is not part of the sweep's wall time. Totals that match
do not prove that each name had that outcome inside the sweep itself. With
`--no-vitest-names` the run is incomplete and `compare` rejects it.

The exit code of `capture` covers the sweep only, not the second `vitest run`:

| Exit | Meaning |
| --- | --- |
| 0 | The sweep passed |
| 2 | Usage error, such as an output folder that exists or lies inside the checkout |
| 4 | The sweep failed; the `EVIDENCE` line names its exit code |

The evidence stores digests of environment values, not the values, and drops
variables with secret-like names before the sweep starts. The logs are not
filtered. They hold local paths and test output, so read them before sharing.

### Conditions

`--condition` is a free label that both sides must share. State what it means in
the report, and prepare each run the same way:

- `warm`: the same commit was built in this checkout just before.
- `cold`: an empty `target` folder. Do not share a `target` folder between
  checkouts.

Run nothing else heavy. `--heavy` serializes builds that use the slot, not other
programs. Measure baseline and candidate on one host, and alternate them when
taking more than one run of each. The candidate checkout must not set a knob
that the baseline lacks unless `compare` is told about it.

## Compare

```powershell
node scripts/bench-sweep.mjs compare --baseline <file>@<digest> --baseline-commit <sha> --candidate <file>@<digest> --candidate-commit <sha>
```

Repeat `--baseline` and `--candidate` for several runs; the report then shows
medians. `--knob <ENV NAME>` accepts a difference in one environment variable
that the candidate changes on purpose. `--allow-added` accepts tests that only
the candidate has, after they are read in the `ADDED` lines.

| Exit | Meaning |
| --- | --- |
| 0 | `RESULT EQUIVALENT`: same named tests and outcomes |
| 1 | `RESULT DIFFERENT`: a test was removed or changed outcome, or was added without `--allow-added` |
| 2 | Usage error |
| 4 | `REJECT`: the evidence cannot be compared |

`compare` rejects evidence for any of these reasons:

- Files and identity: missing or invalid evidence fields (only the heavy-slot wait
  may be null), a missing or altered file, a wrong digest or commit, the same run
  twice, or a dirty or moved checkout.
- Outcome: a nonzero sweep or vitest exit, or a failed step.
- Preflight summary: more than one summary, a summary step or `HEAD` listed twice,
  a passing step without a duration, a missing or unknown step, or a skip of a
  step other than `docs-lint`, `closure-copies`, `msrv`, `independent-readers` or
  `pe-imports`.
- Named results: a test without its binary header, file or name, totals or
  declared test counts that differ from the named results, or a suite without
  names.
- Runs that do not match: runs of one side that differ from each other, or runs
  that differ in host, toolchain, Cargo configuration, condition, command,
  environment or step outcomes. `docs-lint` is left out of the step outcomes,
  because a full sweep still skips it when no page differs from `origin/main`.

The report lines before the result are:

| Line | Content |
| --- | --- |
| `REMOVED`, `ADDED`, `CHANGED` | One line for each test that differs, with its outcomes on both sides |
| `INVENTORY <suite> <baseline> -> <candidate>` | Number of named results |
| `WALL_S`, `WAIT_S`, `STEP_S <step>` | Seconds of the sweep, of the heavy-slot wait and of each step |
| `HOST meanCpu`, `HOST minFreeMemoryGiB`, `HOST minFreeDiskGiB` | Host pressure; the CPU figure is a percentage |
| `RUNS` | Number of runs on each side |

## What is named

| Suite | Identity | Source |
| --- | --- | --- |
| `rust` | package, test binary, test path; `ok` or `ignored` | `test` step |
| `node` | suite path and test name, counted when a name repeats | `node-script-tests` step |
| `gui` | check name | `gui-smoke` output |
| `vitest` | file and full name | second run |
| `pytest` | class name and test name | `pytest.xml` |

Every other step except `docs-lint` is compared by its `PASS` or `SKIP` status only. The script
holds its own list of the full sweep steps, so two equally shortened summaries do
not compare. A step added to or renamed in preflight is rejected until the list
`STEPS` in the script names it. With repeated names, `--allow-added` accepts only
additions that keep every earlier outcome.

## Read an existing log

```sh
node scripts/bench-sweep.mjs inspect --log <sweep or merge-batch log> < /dev/null
```

`inspect` reports what a log alone proves and exits 4 when that is incomplete. A
log alone always is, because it holds only totals for `vitest` and `pytest`. Add
their named results with `--vitest <vitest.json>` and `--pytest <pytest.xml>`; it
then exits 0 when nothing is missing and no problem is found. Exit 2 is a usage
error or an unreadable file. A log is not evidence for `compare`: it has no pinned host or environment.

As a reference, a merge and sweep measured on Windows on 2026-12-29 reads as
follows:

| Measure | Value |
| --- | --- |
| Heavy-slot wait | 205.5 s |
| Watched merge and sweep execution, after the wait | 3058.7 s |
| Combined elapsed time | 3264.2 s |
| `test` | 1854.8 s (build 29.1 s) |
| `gui-smoke` | 772.6 s |
| `node-script-tests` | 188.2 s |
| `mockdata` | 131.4 s |
| `frontend` (beside `test`) | 104.7 s |
| Named `rust` | 19913: 19829 ok, 84 ignored |
| Named `node` | 1956 entries with suites: 1829 ok, 127 skipped |
| Named `gui` | 1758 ok |
| `vitest`, `pytest` | Totals only: 13168 passed; 384 passed, 11 skipped |

The host pressure of that run was not recorded.

## Limits

- Host pressure is the whole machine, sampled every `--sample-ms` milliseconds
  (default 10000), so it includes other programs and can miss a short peak. Disk is the volume of the
  checkout.
- `WAIT_S` counts only the heavy-slot `acquire` events of the file given with
  `--events`, and reads `not measured` without one. That wait ends before the
  capture starts, so it is not part of `WALL_S`.
- Waits for Cargo's file lock inside the sweep are part of the step times.
- The parsers read the current output formats. A changed format gives a rejected
  run, not a shorter inventory, because totals are checked.
- Test names that a run generates from random or temporary values would show as
  removed and added.

## Rollback

The tool only reads a sweep's output. No gate, ref or stored record depends on
it. To remove it, delete `scripts/bench-sweep.mjs`, `scripts/bench-sweep.test.mjs`
and this page, then remove:

- the test from `NODE_SCRIPT_TESTS` in `xtask/src/preflight/steps.rs`;
- the test from the `node-script-tests` job in `.github/workflows/ci.yml`;
- the test from the `node-script-tests` list in [`gates.md`](gates.md);
- the row for this page in [`ci/README.md`](README.md);
- the mention of the sweep benchmark in the CI row of [`docs/README.md`](../README.md).
