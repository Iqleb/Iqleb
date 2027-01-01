# Workflow throughput metrics

This page is part of [Workflow throughput](../workflow-throughput-design.md). It defines the three tracked numbers, gives the measured costs, and lists ideas that are not adopted, with the reasons.

## Three numbers to track

| Number | Subcommand | Source |
| --- | --- | --- |
| Cargo minutes per merged pull request | `cargo-minutes` | Run ledger and GitHub |
| Hours from first commit to merge | `first-commit-to-merge` | GitHub |
| Regressions per 100 merged pull requests | `regressions` | GitHub |

Run one subcommand, or none to print all three:

```sh
node scripts/ci/throughput-numbers.mjs [cargo-minutes | first-commit-to-merge | regressions]
```

To see a change, compare two windows of the same number, measured with the same options. The options and exit codes are in [Throughput numbers](../../ci/gates/pr-and-script-gates.md#throughput-numbers).

### Cargo minutes per merged pull request

The script adds up the [run ledger](../../contributing/long-command-watch.md#run-ledger) seconds of commands that start with `cargo `, by branch. It assigns them to the merged pull request of that branch and prints the median, the mean and the total.

- The denominator is pull requests with at least one such ledger line, not all merged pull requests.
- The number covers only the clone whose ledger is read.
- Commands that overlap each count their full time, so the sum is machine-busy time, not elapsed time.

### Hours from first commit to merge

The script prints the median and quartiles of the time from the earlier of the pull request's opening and its first commit to the merge. The sample is the product-code pull requests under 300 changed lines among the 200 merged last. A pull request that also changes workflow tooling is not in the sample.

- Always quote the range of merge dates with the number.
- The 300-line limit defines the sample. It is not evidence that small pull requests merge faster: among 200 pull requests merged from 7 to 24 November 2026, the median was 6.20 hours under the limit (n=68) and 6.07 hours at or above it (n=22).

### Regressions per 100 merged pull requests

The script counts the issues labeled `regression` that were created in a date range, per 100 pull requests merged in that range. The default range is the 30 days that end today.

- A missing label lowers the number.
- The number counts issues, not pull requests that fix a regression.

## Measured costs

The figures in this table come from one Windows laptop with 32 logical CPUs, measured from 18 to 25 November 2026 with a workflow that ran a full `cargo xtask preflight` for each pull request. They show why the [test map](../../ci/test-map.md) selects the affected tests and why the full run uses a limited number of [test lanes](../../ci/host-resources.md#build-jobs-and-memory).

| Measured | Result |
| --- | --- |
| Full preflights per pull request | Mean 2.3 (n=24 pull requests) |
| Minutes of gate commands per pull request | Median 67.6, mean 92.3 (n=24 pull requests, lower bounds because some logs were overwritten) |
| Minutes of full preflights alone per pull request | Median 65.4, mean 83.4 (the same 24 pull requests, lower bounds) |
| Cause of 69 failed steps in 71 full preflights | The change: 1. Flaky or load-dependent: 17. Environment: 22. Inherited from `main`: 29 |
| 183 test binaries, one at a time | 1,696 s (one run) |
| 183 test binaries, four at a time | 750 s (one run), 2.26 times faster |
| The four slowest test binaries, started together | Each took 1.7 to 3.2 times as long as alone (one run) |

In the run with four binaries at a time, the lowest sample of free memory was 8.1 GiB. No test failed under load. One run does not show that load-dependent tests are safe.

Of the 200 most recently created pull requests that were merged from 7 to 24 November 2026, 6 fixed a test, gate or behavior that a named earlier merge had broken. That is 3.0 per 100, a lower bound. It counts pull requests, so it is not comparable with the `regressions` number, which counts issues.

### Seconds per step

The table gives the seconds of each passing preflight step from 18 to 24 November 2026, as the median with the quartiles in parentheses. Some steps run side by side, so the values do not add up to the elapsed time.

| Step | Windows laptop, 32 logical CPUs | Hosted Linux, 4 CPUs |
| --- | --- | --- |
| `test`, whole workspace | 3,387 (2,509 to 3,730), n=24 | 2,965 (2,536 to 3,715), n=30 |
| `test`, `xtask` only | 184 (137 to 197), n=19 | 64 (49 to 110), n=27 |
| `node-script-tests` | 290 (232 to 462), n=48 | 128 (115 to 136), n=63 |
| `gui-smoke` | 226 (225 to 230), n=31 | 225 (224 to 226), n=24 |
| `clippy` | 68 (19 to 105), n=55 | 12 (2 to 138), n=46 |
| `clippy-features` | 58 (9 to 69), n=47 | 40 (4 to 109), n=35 |
| `fuzzing-build` | 43 (6 to 89), n=47 | 79 (2 to 244), n=35 |
| `other-platform` | 50 (34 to 79), n=17 | 135 (20 to 414), n=41 |
| `frontend` | 34 (27 to 40), n=33 | 57 (50 to 65), n=24 |
| `ipc-contract` | 18 (12 to 32), n=56 | 59 (19 to 89), n=46 |
| `fmt` | 18 (12 to 25), n=56 | 9 (8 to 10), n=46 |

## Ideas not adopted

| Idea | Reason |
| --- | --- |
| A list of known failing tests, or resuming a preflight at the failed step | Both make a red result easy to step past. The cure for a failure inherited from `main` is to fix `main`. |
| Passing a full preflight when a failed test passes on a second run | Of 6 runs classed as flaky, 3 were real defects. The dates of these runs are not recorded, nor whether they overlap the 17 flaky steps in [Measured costs](#measured-costs). The preflight runs a test binary that failed in a lane again on its own, for information, and the step still fails. `cargo xtask merge-check --tests` is different: it reports a test that passes the second time as `flaky:` only. |
| Passing `cargo xtask deny` when `main` fails in the same way | It makes a security gate block less often. When a new advisory affects `main`, fix `main` first. |
| Refusing the evidence of a preflight that ran with `--skip deny` | While a new advisory affects `main`, a pull request that changes a manifest would have no way to produce evidence. |
| Storing test results by source tree and reusing them | Almost nothing repeats: 1 of 71 full preflights ran on a tree that had already passed, and repeated steps were 4.7% of the seconds of passing steps. A wrong match would report a result for code that was not tested. |
| Holding pull requests for a time window to test them together | At the measured merge times, a window of 60 minutes saves 8 of 49 test runs and delays every pull request by 47 minutes on average. |
| Running tests only after the merge | A defect reaches `main` before a test finds it. In [CI](../../ci/public-repository.md) the full run on `main` is an addition to the affected tests that run before the merge. |
| `cargo xtask merge-check --batch --full` as the only gate | Its test steps cover `iqleb-core`, `iqleb-image`, `iqleb-cli` and `xtask`. They omit the other workspace crates, such as `iqleb-formats` and the desktop app. A failed test is not run a second time, so one intermittent failure can make `--bisect` name the wrong head. |
| Splitting `iqleb-core` into crates | The crate held 76.3% of the test seconds in one run, but its readers share types such as `IqlebError`, which 268 files under `core/src/read` name. Nothing measures the gain. Run `cargo build --timings` before any design. |
| Leaving the commit gate out of the build slot | The [build slot](../../contributing/long-command-watch.md#heavy-slot) is a lock that lets one heavy command run at a time on a computer. The gate compiles, and its memory use was not measured. |
| Skipping the doc tests | The saving is at most 11 to 80 s per run. |

These build profile settings are also not adopted. The figures are for the `integration` test binary of `iqleb-core` on Windows 11 with 32 logical CPUs and 32 GB of memory, in November 2026.

| Setting | Reason |
| --- | --- |
| `incremental = false` | It raises the peak memory of `rustc` from 11.0 GB to 13.7 GB with 3 jobs, and a rebuild after a change in one file takes 321 s instead of 108 s. It saves 23 GB of disk. |
| `debug = 0` | With 16 jobs, 256 codegen units and no incremental builds, it lowers the peak memory from 20.5 GB to 16.9 GB, but backtraces of failing tests lose `file:line`. |
| `codegen-units = 256` without incremental builds | It gives no useful reduction of the peak memory against the default incremental build: 18.0 GB instead of 18.3 GB with 8 jobs, and 20.5 GB instead of 19.8 GB with 16. [Build jobs and memory](../../ci/host-resources.md#build-jobs-and-memory) has the full table. |
| `split-debuginfo` | It has no effect on the MSVC target, which always writes debug information to a PDB file. |
