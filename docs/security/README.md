# Security documentation

These pages cover what Iqleb protects against, its guard layers (the checks that
untrusted input files pass through), how the offline claim is tested, and the known
limitations. Start with [`security.md`](security.md).

| Page | Covers |
|---|---|
| [`security.md`](security.md) | The primary reference: trust model, streaming decompression guards, workbook pre-flights, Parquet bounds and the register of known limitations |
| [`document-processing.md`](document-processing.md) | The document processing boundary: limits for packages, XML and PDF, refusal of external resources, cancellation, cleanup, containment, and the contract and platform boundary for local helpers |
| [`offline-socket-guard.md`](offline-socket-guard.md) | The Linux test that traces one conversion of the CLI for each format family with strace and fails on a network system call |
| [`add-on-proof.md`](add-on-proof.md) | A recorded run of release builds with add-ons off and on, and what was not exercised |
