# Cancellation, cleanup, and panic containment

This page says how a document operation stops, what it removes, and which parser
failures it can contain.

## Cancellation and deadlines

Cancellation and deadlines are cooperative. ZIP, XML, raw-PDF and accounting loops
check at bounded intervals. An operation that is already canceled or expired is
refused deterministically.

Rust cannot forcibly interrupt an uncooperative in-process dependency, so a future
adapter must prove checkpoint placement and bounded calls. A hard timeout requires
an isolated process.

## Cleanup

An operation that stages its output uses its own private temporary directory. File
names in it may hold only ASCII letters, digits, `.`, `_` and `-`. The directory and
everything in it is removed on success, error, cancellation, timeout and panic. A
killed or aborted process cannot clean up and may leave it behind.

Staged output is never the final destination. It must be independently reopened or
validated before the atomic-output mechanism commits it.

## Panic containment

The DOCX, PPTX, ODP and PDF readers parse the document content inside a `panic_scope` plus `catch_unwind` boundary, which turns a panic into a structured refusal. The package and XML checks, the raw PDF preflight, and the parsing of DOCX metadata, styles and numbering run outside it. The other
document readers do not use this boundary; the general rules are in
[panic containment](../security.md#panic-containment).

Bounds must run before the parser:
allocator aborts, stack overflow, process aborts, native memory corruption and
killed processes are not Rust panics, and `catch_unwind` cannot recover them.
