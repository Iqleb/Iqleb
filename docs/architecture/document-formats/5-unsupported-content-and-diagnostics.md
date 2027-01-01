# Unsupported content and diagnostics

This page defines what an adapter must report about content it cannot carry, and
when it must refuse.

Unsupported content must never disappear silently. Every adapter returns
structured diagnostics beside the model or error. A warning record needs, at
minimum:

- a stable machine-readable code and severity;
- format plus the most precise available part, page, slide, or object location;
- the affected construct;
- the action taken (`normalized`, `omitted`, `substituted`, `flattened`,
  `rasterized`, or `refused`); and
- the resulting fidelity impact, with a concise user-facing explanation.

The allowed outcomes are deliberately ordered:

1. Preserve a supported construct without a warning.
2. Normalize with a warning when meaning remains safe but representation
   changes, such as substituting a font or flattening a supported effect.
3. Use an explicit fallback with a warning when it retains more useful
   content than omission, such as an ordered page image.
4. Refuse before output commit when safety or the promised minimum quality
   cannot be maintained.

A warning is allowed only when conversion still retains the document's core
payload safely and callers can surface the diagnostic. Unsupported active
content is never executed.

These cases are clean refusals:

- encrypted/password-required input;
- malformed packages;
- resource or recursion limit violations;
- cancellation or timeout;
- unavailable required backends;
- external content that would need fetching, in the formats that
  [refuse it](#external-content);
- content whose safe reconstruction or fallback cannot be established.

A refusal leaves the source unchanged and no final or partial output.

## External content

External content is never fetched in any format. Whether it refuses the file
depends on the format:

- DOCX and PPTX refuse the file when a package relationship points outside the
  package, such as a remote image. The exceptions are hyperlinks, whose unsafe
  targets are dropped, and an attached template, which is ignored.
- PDF refuses external file specifications and the actions that open or send
  data to another file or address (`GoToR`, `SubmitForm`, `ImportData`).
- HTML, EPUB, FictionBook, mail, ODT and ODP leave a remote or linked image out,
  report it, and convert the rest. In ODP a placeholder takes its place. An EPUB
  spine entry stored outside the package and a FictionBook file that uses
  external entities are refused.
