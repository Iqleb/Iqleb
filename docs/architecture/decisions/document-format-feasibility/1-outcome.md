# Outcome

This page states the architecture that the study of 2026-08-29 selected for document and presentation formats, and the decision for each capability.

## Decision

Iqleb uses a backend-neutral, in-process Rust adapter architecture as the primary path for the semantic, editable document model described in the [format architecture](../../document-formats.md). Format adapters translate to and from Document or Presentation models and diagnostics that Iqleb owns. No public model or caller may expose a backend object graph.

The selected fallback is a single, neutral, out-of-process local-helper protocol, not a direct binding to an office suite or renderer. It is meant only for work where the Rust ecosystem does not clear the [dependency selection gate](../../document-formats/6-dependency-selection-gate.md), the list of evidence that a backend needs before Iqleb depends on it. The study named two such cases, presentation conversion and later visual rendering. No helper was selected for either:

- Presentation conversion runs in process ([presentation rendering decision](../presentation-rendering.md)).
- For visual rendering, PDF page rendering is unsupported ([PDF page rendering decision](../pdf-page-rendering.md)). DOCX-to-PDF rendering is not built and needs a separately approved local rendering contract.

The helper is not built; its requirements are in the [helper and packaging contract](4-helper-and-packaging-contract.md). Under the contract, a missing helper is an explicit typed `missing-backend` refusal, never an implicit dependency on an installed application. The diagnostic code exists, and no route reports it today.

## Reasons

No third-party candidate cleared that gate for DOCX, PDF or presentations:

- DOCX has a promising pure-Rust candidate, `docx-rs`, but its hostile-input contract still needs independent verification.
- PDF candidates split semantic extraction and rendering.
- Presentation crates are too young to substitute for an established ODF or OOXML implementation.

The owned DOCX subset builds on two shared foundations: the safety boundary in [document processing security](../../../security/document-processing.md) and the backend-neutral document model. The approval of the PDF-to-DOCX route covers only that direction. It does not cover `docx-rs`, any helper or another conversion direction.

## Decision by capability

The registered targets and their tiers are in [Documents](../../../reference/formats/documents.md) and [Presentations](../../../reference/formats/presentations.md).

### Markdown import and writing

- Architecture: the adapter reads the event stream of `pulldown-cmark` into the canonical `Document` model and owns deterministic serialization. No parser type crosses the adapter boundary.
- Refusals and fallbacks: unsupported syntax is diagnosed, and retained or normalized when that is safe. Malformed input, unsafe links and resource limits use typed refusals or local-text fallbacks.
- Status: registered. `.md` and `.markdown` are inputs whose targets include DOCX and an explicit `plain-text`. The same Markdown serializer writes the bounded DOCX-to-Markdown output. The dependency was [rechecked on 2026-12-22](3-dependency-strategy.md#recheck-of-2026-12-22) at 0.13.6.

### DOCX import and writing

- Architecture: small owned in-process adapters cover the bounded model subset, deterministic package generation, and validation by preflight and reopening.
- Refusals and fallbacks: there is no automatic helper fallback. Unsupported model features are refused before an atomic output commit.
- Status: registered. DOCX is a target of PDF and Markdown, among others. As an input, DOCX has bounded Markdown output (`.md`) as its default target and a bounded `plain-text` output. Both reuse the existing reader and writers and add no dependency.

### PDF import and PDF to DOCX

- Architecture: an owned, bounded direct-object adapter reads a narrow fixed-page subset. The accepted model is then mapped into the reflowed Word flow of the DOCX writer.
- Alternative not chosen: `lopdf` remains unselected, because its whole-object-graph load cannot meet this adapter's aggregate accounting boundary.
- Refusals and fallbacks: a page that consists of one full-page JPEG image is kept as that image, explicitly labeled and non-editable. The JPEG is the one already stored in the PDF; no page is rendered. A fallback image created by rendering a page remains deferred.
- Status: registered in the command line and the desktop app, with deterministic naming, progress, cancellation, structured diagnostics and refusals, and no added dependency. Candidates were to be rechecked no later than 2026-11-29; no result is recorded.

### PDF page rendering

- Architecture: a separate renderer adapter, never on the semantic path.
- Fallback considered by the study: a pinned PDFium sidecar, after its own security, reproducibility and visual-regression decision.
- Status: unsupported. The [PDF page rendering decision](../pdf-page-rendering.md) selects no PDFium sidecar and no helper, and it records the prepared in-process route with the triggers that reopen it.

### PPTX and ODP import and writing

- Architecture: no Rust crate is selected. The Presentation adapter owns the subset and the diagnostics ([presentation rendering decision](../presentation-rendering.md)).
- Refusals and fallbacks: no helper is selected. PPT and Keynote are unsupported.
- Status: beta. PPTX and ODP are read, and PPTX is written. ODP is input only.

### PPTX and ODP conversion and rendering

- Architecture: an owned in-process renderer for a documented subset. It draws a scene to PDF and, through `tiny-skia`, to images.
- Refusals and fallbacks: there is no fallback engine. Slides outside the subset get a visible placeholder and a report.
- Status: beta. The thresholds are in the presentation rendering decision.
