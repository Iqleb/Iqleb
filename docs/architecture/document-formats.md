# Document and presentation format architecture

This page is the product and architecture contract for document and presentation
formats. The [format matrix](../../core-formats/src/) is the source of truth for
shipped support. The contract does not claim full Word compatibility, pixel
identity, OCR, or a DOCX-to-PDF direction.

## Sections

- [Decision](document-formats/1-decision.md)
- [Local files are the boundary](document-formats/2-local-files-are-the-boundary.md)
- [Family and adapter boundaries](document-formats/3-family-and-adapter-boundaries.md)
- [Fidelity profiles](document-formats/4-fidelity-profiles.md)
- [Unsupported content and diagnostics](document-formats/5-unsupported-content-and-diagnostics.md)
- [Dependency selection gate and route prerequisites](document-formats/6-dependency-selection-gate.md)
