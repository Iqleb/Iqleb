# End-to-end CLI benchmark methodology

This specification describes the real-scale benchmark suite of the Iqleb command line: how `cargo xtask bench` generates its corpus, runs Iqleb and other open-source tools, checks every output, and records the results. It is the single source of truth for the suite.

The guides below fix these parts:

- the architecture of the suite and its commands
- the deterministic corpus and the measurement protocol
- the fairness rules and the matrix of baseline tools
- the matrix of workloads and their validation
- the versioned JSON result schema and its Markdown rendering
- the regression gate and the release baseline

Three rules hold for every benchmark:

- It measures Iqleb inside its offline, conversion-only runtime boundary. See [product-boundaries.md](../architecture/product-boundaries.md#runtime-scope) and [offline-socket-guard.md](../security/offline-socket-guard.md#offline-socket-guard).
- It claims no universal speedup across hardware or workloads, and nothing about an operating system that was not exercised.
- No run is accepted unless its output passes an independent semantic validation outside the timing.

## Topic guides

| Guide | Covers |
|---|---|
| [`benchmark-methodology/architecture-and-cli.md`](benchmark-methodology/architecture-and-cli.md) | Scope, chosen and rejected architectures, and the `cargo xtask bench` commands with their exit codes. |
| [`benchmark-methodology/corpus-and-workloads.md`](benchmark-methodology/corpus-and-workloads.md) | Deterministic offline corpora, metrics contract, fairness rules, baseline tools, and workload matrix. |
| [`benchmark-methodology/schema-and-gates.md`](benchmark-methodology/schema-and-gates.md) | JSON result schema, Markdown rendering, regression gate thresholds, and release baseline workflow. |
