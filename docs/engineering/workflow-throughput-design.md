# Workflow throughput

This page says how the throughput of the contribution workflow is measured. The goal is more merged pull requests per day without more defects reaching `main`.

[`scripts/ci/throughput-numbers.mjs`](../../scripts/ci/throughput-numbers.mjs) prints three numbers, each with its sample size and date range. [Workflow throughput metrics](workflow-throughput-design/decisions-and-metrics.md) defines them, gives the measured costs, and lists ideas that are not adopted.

None of the three is the merge rate itself. Two measure what one merged pull request costs, in cargo minutes and in hours to merge. The third, `regressions`, measures the defects. Its output also prints the number of pull requests merged in its date range; divide that by the days in the range to get merged pull requests per day.

A proposal may claim a saving only against a measured cost, stated with the sample size and the date range. A cost that was not measured is a risk, not a saving.

The commit gate and every command started through `scripts/watch-command.mjs` add a line to the [run ledger](../contributing/long-command-watch.md#run-ledger), which supplies the command times.
