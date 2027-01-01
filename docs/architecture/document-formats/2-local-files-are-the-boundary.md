# Local files are the boundary

This page defines which document and presentation inputs Iqleb accepts and the
offline rules that apply to them.

The unit of work is a file selected by the user or equivalent bytes supplied
through an existing local interface. A file exported from an online editor is
ordinary local input after the export has completed; its provenance does not
change Iqleb's behavior.

The table covers Word, PDF, Markdown and presentation files and two inputs that
are refused. It is not the full list: Iqleb also reads HTML, RTF, EPUB, ODT,
mail and other document formats, each described in the
[document format profiles](4-fidelity-profiles/3-matrix-v2-formats.md). The
targets of each registered input are the rows of `core-formats/src/matrix.rs`.

| Input named by a user | Product classification | Support |
|---|---|---|
| Local `.docx` | Modern reflowable document package | Bounded semantic inspection and conversion. The default target is bounded Markdown (`.md`); the bounded `plain-text` target needs an explicit selection. DOCX is also the destination of every row that lists Docx. No full Word claim. |
| Local `.pdf` | Fixed-page document | Bounded semantic inspection, reflowed/editable DOCX output and the other `PDF_ROW` targets. |
| Local `.md` or `.markdown` | Reflowable plain-text document | Bounded semantic reader in the command line and the desktop app, with DOCX as the default target and the other `MARKDOWN_ROW` targets; `plain-text` needs an explicit selection. Unsupported syntax and plain-text formatting loss are diagnosed. Markdown is also an output of several Document rows. |
| Local `.pptx` | Modern presentation package | Registered Presentation input (beta), also an output; see [presentation rendering](../decisions/presentation-rendering.md). |
| Local `.odp` | OpenDocument presentation package | Registered Presentation input (beta); see [presentation rendering](../decisions/presentation-rendering.md). |
| Google Slides URL or Drive object | Cloud service/object, not a file format | Refused; the user must export a local `.pptx` or `.odp` first. |
| Local legacy `.doc` | Binary Word format, not DOCX/OOXML | Not supported; it is a [separate capability](6-dependency-selection-gate.md#prerequisites-of-a-new-document-route) that is not built. |

The offline boundary is normative:

1. No URL import, OAuth, Google API, browser automation, remote conversion,
   cloud OCR, telemetry, or runtime download is permitted.
2. External package relationships, linked images, remote fonts, hyperlinks,
   and similar references are never resolved or fetched. An inert hyperlink
   may be preserved as data when safe; a relationship that requires fetching
   content produces a [warning or refusal](5-unsupported-content-and-diagnostics.md#external-content),
   depending on the format.
3. No source document is modified. Readers use read-only handles. Writers use
   a separate temporary output and commit it atomically only after conversion
   and validation succeed.
4. A local helper process or rendering engine is not network access, but it
   must be an explicitly approved, versioned capability. No such helper is
   selected for documents or presentations. An approval must decide whether the
   helper is bundled or an optional detected installation, and must document
   licensing, isolation, cleanup, platform support, and the error shown when it
   is absent. Iqleb must not silently depend on an installed office application.
