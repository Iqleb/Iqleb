# Verification obligations

This page says what the tests of the document boundary cover and what to run before
a change to it merges.

## What the tests cover

Deterministic tests pin the numeric package, XML, PDF and cancellation boundaries at
and past their limits. They also cover:

- malformed ZIP and ZIP64 records;
- declared versus actual expansion;
- path traversal and duplicate entries;
- XML depth, text, entity and relationship cases;
- PDF budget counters and cycles;
- external, active and encrypted refusals;
- cancellation and expiry;
- source-byte preservation, cleanup and panic conversion.

The Markdown adapter separately tests oversized input, model-text and structure
refusals. Its tests do not claim exact at-limit coverage for every Markdown budget.

The `document_security` `cargo-fuzz` target passes the same arbitrary bytes to three
checks: the OOXML package, XML and relationships, and raw PDF with its budget. A
refusal by one check does not skip the others.

## Before a merge

The [`CI` check](../../ci/public-repository.md#what-runs-when) runs the tests that a
change can affect. For a risky change to these boundaries, run every test:

```sh
cargo xtask preflight --merged
```

Building a fuzz target only shows that it compiles. A fuzz run is not among the
conditions for a merge. To cite one as evidence, give its final statistics, the
platform, how long it ran and its limitations. The commands are in
[`core/fuzz/README.md`](../../../core/fuzz/README.md).
