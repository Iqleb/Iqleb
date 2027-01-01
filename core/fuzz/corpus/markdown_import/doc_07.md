# Outcome

Iqleb uses a **backend-neutral, in-process Rust adapter architecture** as
the primary path for the semantic/editable document model described in
[DOC-0](../../document-formats.md). Format adapters translate to and
from Iqleb-owned Document or Presentation models and diagnostics; no public
model or caller may expose a backend object graph.

The selected fallback is a **single, neutral, out-of-process local-helper
protocol**, not a direct binding to an office suite or renderer. It is needed
only where the Rust ecosystem does not clear the maturity gate: presentation
conversion and any later visual rendering. A missing helper is an explicit
typed `missing-backend` refusal, never an implicit dependency on an installed
application.

No third-party candidate cleared the production gate for DOCX, PDF, or
presentations in DOC-1. In particular, DOCX has a promising pure-Rust candidate
but its hostile-input
contract still needs independent verification; PDF candidates split semantic
extraction and rendering, and current presentation crates are too young to
substitute for an established ODF/OOXML implementation. SEC-DOC-1 supplies the
shared safety boundary, DOC-2 supplies the backend-neutral model, and DOC-3/
DOC-4 use those foundations for an owned DOCX subset. DOC-QA-1a approves only
the already-implemented PDF-to-DOCX direction; it does not approve `docx-rs`,
any helper, or another conversion direction.

| Capability | Primary architecture decision | Fallback or refusal | DOC-1 status |
| --- | --- | --- | --- |
| Markdown semantic import and writer | MD-1 reads `pulldown-cmark`'s event stream into the canonical `Document` model and owns deterministic serialization; no parser type crosses the adapter boundary. | Unsupported syntax is diagnosed and retained or normalized when safe; malformed, unsafe-link, and resource-limit cases use typed refusals or local-text fallbacks. | **The bounded adapter landed; MD-2 registers `.md`/`.markdown` as inputs with DOCX and explicit `plain-text` targets. Issue #357 exposes the Markdown serializer for bounded DOCX-to-Markdown output. Recheck the dependency no later than 2026-11-29.** |
| DOCX semantic import and writer | DOC-3/DOC-4 use small owned in-process adapters for the bounded model subset, deterministic package generation, and preflight/reopen validation. | No automatic helper fallback: unsupported model features refuse before an atomic output commit. | **DOCX inspection and writer landed; registered routes expose the writer as PDF's or Markdown's target. Issue #356 registers DOCX's own bounded `plain-text` output, and issue #357 registers bounded Markdown output (`.md`) as DOCX's default target, reusing the existing reader and writers with no new dependency.** |
| PDF semantic import and PDF-to-DOCX | PDF-1 uses an owned, bounded direct-object adapter for a narrow fixed-page subset; PDF-2 maps that accepted model into DOC-4's reflowed Word flow; `lopdf` remains unselected because its whole-object-graph load cannot meet this adapter's aggregate accounting boundary. | Existing full-page JPEG fallback is explicit, labelled, and non-editable; rendering-created fallback otherwise remains deferred. | **Registered and exposed by DOC-QA-1a through CLI/GUI with deterministic naming, progress/cancellation, structured warnings/refusals, and no new dependency. Recheck candidates no later than 2026-11-29.** |
| PDF page rendering | Separate renderer adapter, never on the semantic path. | A pinned PDFium sidecar after its own security, reproducibility, and visual-regression decision. | Deferred to `REND-1`. |
| PPTX and ODP semantic import/writer | No Rust crate is selected. The future Presentation adapter owns the subset and diagnostics. | Explicitly requested local LibreOffice helper, behind the shared helper boundary and only for implemented directions. | Deferred; unavailable without the helper. |
| PPTX/ODP conversion or rendering | No in-process conversion engine is accepted. | Same helper protocol, one job per process, then validate the produced file before atomic commit. | Deferred to `PRES-1` / later rendering work. |
