# Conversion performance and resource baselines

These pages describe the `baselines` benchmark of `iqleb-bench` and record what it measured. For each fixture, the benchmark records phase-time proxies, Rust allocation counters, input and output bytes, and first-progress latency.

The corpus ([bench/README.md](../../bench/README.md)) includes these shapes for it:

- sparse, wide, nested, skewed and compressed JSON
- XLSX string distributions
- SQLite tables on either side of a column-width boundary
- a batch of files in different formats, converted concurrently

The records are a baseline for evaluating changes to one adapter at a time. They hold measured numbers for named builds and hosts, and make no universal speedup claim.

## Sections

- [What each fixture adds and why](conversion-baselines/1-what-each-fixture-adds-and-why.md)
- [Measurement method](conversion-baselines/2-measurement-method.md)
- [Reproduction protocol](conversion-baselines/3-reproduction-protocol.md)
- [Validation record](conversion-baselines/4-validation-record.md)
- [Measurement records](conversion-baselines/5-measurement-records.md)
