# Architecture Documentation

This directory contains system architecture specifications, invariants, product boundaries, and Architectural Decision Records (ADRs) for Iqleb.

## Documents

| Document | Description |
|---|---|
| [`product-boundaries.md`](product-boundaries.md) | **Product Boundaries**: Offline native conversion, format-family isolation, and excluded editing/network behavior. |
| [`concurrency-and-hot-files.md`](concurrency-and-hot-files.md) | **Parallel Contribution Rules**: Shared hot files, why they conflict, and how to coordinate changes. |
| [`conversion-cancellation.md`](conversion-cancellation.md) | **Conversion Cancellation**: Cooperative cancellation token, checkpoints, stages, and execution promises. |
| [`document-formats.md`](document-formats.md) | **Document & Presentation Contract**: Offline scope, family boundaries, PDF-to-DOCX fidelity, diagnostics, and refusal rules. |
| [`notes.md`](notes.md) | **Refactoring & Design Reference**: Architectural decisions, non-obvious invariants, edge cases, comment policy, and lessons learned. |

## Architectural Decision Records (ADRs)

| Document | Description |
|---|---|
| [`decisions/document-format-feasibility.md`](decisions/document-format-feasibility.md) | **DOC-1 Backend Feasibility**: Evaluated parsers, renderers, and local helpers with dependency, packaging, and fidelity gates. |
| [`decisions/markdown-pdf-decision.md`](decisions/markdown-pdf-decision.md) | **MD-PDF-1 Decision**: Pure-Rust semantic PDF writer evaluation, implementation deferral, and required validation gates. |
| [`decisions/typed-output-preservation.md`](decisions/typed-output-preservation.md) | **Typed Output Preservation**: Decision to keep IR types for decimal, time, and tz columns in Parquet and Arrow IPC output, with the IR cost and revisit triggers. |
