# Document and presentation backend feasibility

This is the dependency and packaging study of 2026-08-29 for
document and presentation formats. It is accepted, and it covers which
third-party parsers, native binaries and helpers Iqleb may use for them.

- For DOCX, PDF and presentations the study selected no third-party parser,
  native binary or helper. They use in-process adapters of Iqleb's own. The
  adapters build on general libraries such as `quick-xml` and `zip`.
- As a fallback the study selected only a neutral protocol for a local helper,
  with LibreOffice as a candidate to test behind it. Neither is implemented.
- Markdown uses `pulldown-cmark` with default features disabled as an
  in-process event parser (0.13.4 at the time of the study, 0.13.6 in the
  lockfile read on 2026-12-22).

The [format matrix](../../../core-formats/src/) lists what ships now, and the
[Markdown-to-PDF decision](markdown-pdf-decision.md) defers Markdown-to-PDF, which is
not supported.

Recheck this study before a dependency or helper-version change. The
[2026-12-22 recheck](document-format-feasibility/3-dependency-strategy.md#recheck-of-2026-12-22)
covers only Calamine, `quick-xml`, `zip` and `pulldown-cmark`; no recheck of
the DOCX, PDF, presentation and helper candidates is recorded.

## Sections

- [Outcome](document-format-feasibility/1-outcome.md)
- [Selection criteria and evidence](document-format-feasibility/2-selection-criteria-and-evidence.md)
- [Dependency strategy](document-format-feasibility/3-dependency-strategy.md)
- [Helper and packaging contract](document-format-feasibility/4-helper-and-packaging-contract.md)
- [Explicit non-goals](document-format-feasibility/7-explicit-non-goals.md)
