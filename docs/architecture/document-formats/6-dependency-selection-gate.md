# Dependency selection gate

This page lists the evidence a document or presentation backend needs before
Iqleb depends on it, and what a new document route must meet before it is
registered.

This contract does not approve a parser, writer, renderer, OCR engine, or office
suite, and adds no production dependency. Candidates are evaluated behind the
adapter boundary, with dated evidence for:

- real-world adoption, active releases, maintainer responsiveness, bus factor,
  API stability, and an actionable fallback;
- direct and transitive license compatibility with Iqleb's source and binary
  distribution, including native libraries, fonts, and optional components;
- Rust MSRV fit, Windows/Linux/macOS and architecture coverage, deterministic
  builds, binary size, installation model, and upgrade strategy;
- hostile-input behavior, unsafe/native-code surface, advisories, sandbox or
  process-isolation needs, panic containment, cleanup, cancellation, and hard
  resource limits;
- representative-corpus correctness, performance, memory use, output
  interoperability, and fuzz/regression seams; and
- proof that runtime conversion works offline and that `cargo xtask deny` and
  the repository's normal gates accept the selected dependency graph.

A lightly maintained or low-adoption backend is not accepted merely because a
demo parses one fixture. If no candidate clears the gate, the affected format
remains unsupported.

The dated [feasibility study](../decisions/document-format-feasibility.md)
records the candidate and local-helper decision. Any source URL, version,
activity, or adoption claim belongs there with an explicit recheck date, so that
it does not become a stale claim here. The study does not itself approve a
dependency or advertise a format; new routes still satisfy the gates below.

## Prerequisites of a new document route

A route meets these before it is registered:

- Dependency gate: any parser or writer follows the gate above and the
  [dependency
  rule](../../engineering/dependency-policy.md#choosing-a-dependency). A route whose only
  option fails the rule becomes `unsupported` with the reason recorded; the rule
  is not loosened.
- Security: the reader's hostile-input regressions (size, depth, expansion,
  containment, external-resource and active-content refusal) pass before the
  route appears in any surface. Package formats reuse the shared strict package,
  XML and PDF limits.
- Fidelity: its section of the
  [document format profiles](4-fidelity-profiles/3-matrix-v2-formats.md) is met and
  every loss is reported.
- Matrix: the change updates the frozen
  tables in `core-formats/src/matrix_tests.rs` as the
  [documents reference](../../reference/formats/documents.md#test-to-update-when-a-route-changes)
  describes, and no cell outside its scope changes.

Three capabilities stay outside the semantic scope, and none of them is built:

- DOCX-to-PDF rendering requires a separately approved local rendering contract.
- OCR must remain offline, bounded, cancelable, confidence-labeled, and
  explicitly chosen by the user.
- Legacy `.doc` requires its own maintained-backend, sandboxing, licensing,
  packaging, fixture, and platform decision. `.doc` must never be relabeled as
  DOCX or routed through a DOCX parser.

Document and presentation backends run in process, in Rust, with no helper
program. A change that selects an out-of-process backend must first add a shared
local-helper boundary for executable discovery, private profiles, process
isolation, limits, cancellation, and cleanup.
