# Document processing security boundary

These pages describe how Iqleb protects itself when it reads untrusted documents:
DOCX, PPTX, ODT, ODP, EPUB, FB2, PDF, Markdown, HTML and mail files. They list the
limits, what is refused, and what happens on failure. An adapter is the code that
reads or writes one format.

The [document format architecture](../architecture/document-formats.md)
and the
[document format feasibility decision](../architecture/decisions/document-format-feasibility.md)
set the conditions that a document format or route must meet before Iqleb supports it.

## Sections

- [Threat model and trust boundary](document-processing/01-threat-model-and-trust-boundary.md)
- [Pinned limits](document-processing/02-pinned-limits.md)
- [OOXML package enforcement](document-processing/03-ooxml-package-enforcement.md)
- [XML and relationship enforcement](document-processing/04-xml-and-relationship-enforcement.md)
- [Markdown adapter enforcement](document-processing/05-markdown-adapter-enforcement.md)
- [DOCX writer containment](document-processing/06-docx-writer-containment.md)
- [PDF aggregate content-stream ceiling](document-processing/07-pdf-aggregate-content-stream-ceiling.md)
- [PDF reader enforcement](document-processing/08-pdf-what-is-enforced-now-and-what-remains-gated.md)
- [Cancellation, cleanup, and panic containment](document-processing/09-cancellation-cleanup-and-panic-containment.md)
- [Local-helper contract and platform boundary](document-processing/10-local-helper-contract-and-platform-boundary.md)
- [Verification obligations](document-processing/11-verification-obligations.md)
- [HTML reader enforcement](document-processing/12-html-reader-enforcement.md)
- [Mail reader enforcement](document-processing/13-mail-reader-enforcement.md)
