# Document and presentation backend feasibility

> **Status (DOC-1 feasibility decision, 2026-08-29; MD-2 integration update
> 2026-09-04; issue #356 update 2026-09-11; issue #357 update 2026-09-13).** This remains the dated
> dependency and packaging study: it selected no third-party parser, native
> binary, or helper for DOCX, PDF, or presentations. DOC-3/DOC-4 and PDF-1/
> PDF-2 use owned in-process adapters; DOC-QA-1a registers `.pdf` with exactly
> one output, `.docx`, without selecting another dependency or helper. Issue
> #356 registers DOCX's own bounded `plain-text` output on that same owned
> DOC-3 reader and the shared plain-text writer already selected for
> Markdown — no new dependency or helper. Issue #357 registers bounded
> Markdown output (`.md`) as DOCX's default target, reusing the existing
> in-process Markdown serializer with no new dependency. MD-1 separately selects `pulldown-cmark`
> 0.13.4, with default features disabled, as an in-process Markdown event
> parser; MD-2 composes that adapter with DOC-4 and registers local
> Markdown-to-DOCX. Recheck this
> study before a dependency or helper-version PR, and no later than 2026-11-29.

The later [MD-PDF-1 decision](markdown-pdf-decision.md) evaluates pure-Rust PDF
writing separately and defers implementation. For current Markdown targets,
MD-TXT-1 also exposes explicit `plain-text` alongside DOCX; the historical MD-2
scope below does not remove that shipped direction.

## Sections

- [Outcome](document-format-feasibility/1-outcome.md)
- [Selection criteria and evidence](document-format-feasibility/2-selection-criteria-and-evidence.md)
- [Dependency strategy](document-format-feasibility/3-dependency-strategy.md)
- [Helper and packaging contract](document-format-feasibility/4-helper-and-packaging-contract.md)
- [Representative probe and limits](document-format-feasibility/5-representative-probe-and-limits.md)
- [Focused validation](document-format-feasibility/6-focused-validation.md)
- [Explicit non-goals](document-format-feasibility/7-explicit-non-goals.md)
- [Exit gate for successors](document-format-feasibility/8-exit-gate-for-successors.md)
