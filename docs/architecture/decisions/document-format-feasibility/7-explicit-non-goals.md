# Explicit non-goals

This page lists what the document and presentation formats deliberately do not do or claim.

- No DOCX-to-PDF, DOCX-to-DOCX, Markdown-to-PDF, Markdown-to-Markdown, legacy
  `.doc` or `.ppt`. The registered document directions are those in
  [Documents](../../../reference/formats/documents.md); `txt` is not an output
  token. There is no all-to-all document conversion promise. The
  [Markdown-to-PDF decision](../markdown-pdf-decision.md) confirms that Markdown-to-PDF
  is not supported and records what an implementation must prove first.
- No full Word compatibility: the DOCX writer covers only its
  [documented semantic model subset](../../document-formats/1-decision.md) and
  does not promise layout, pagination, fields, revisions, comments, equations,
  floating drawings, macros/OLE, merged/nested tables, or arbitrary media
  support.
- No pixel-faithful, byte-identical, or cross-viewer-layout claim. Rendering
  stays a separately reproducible visual contract.
- No legacy `.doc`, OCR, Google Slides/Drive, browser automation, URL import,
  remote fonts/resources, runtime download, telemetry, or cloud processing.
- No document editing, in-place rewrite, macro execution, embedded-code
  execution, password prompting, or external-resource resolution.
- No LibreOffice/PDFium bundle, installer, native FFI link, or automatic
  discovery in the base product.
