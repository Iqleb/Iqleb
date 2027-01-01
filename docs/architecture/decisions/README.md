# Architecture decision records

This page lists every architecture decision record in this folder, with its status, its scope and what would reopen it. A record states a decision that applies, the reasons and evidence for it, and the alternatives that were not chosen.

The product rules are in [`product-boundaries.md`](../product-boundaries.md). A record never overrides them.

## Status words

| Status | Meaning |
|---|---|
| Accepted | The decision is in force. |
| Deferred | Nothing is implemented for now. The record lists what reopens the question. |
| Superseded | A later record replaces this one, and the row names it. No record has this status today. |
| Proposed | The record is written, and maintainers have not accepted it yet. No record has this status today. |

- Status describes the decision, not a conversion route. A record can be accepted and keep a route unsupported. Route tiers (stable, beta, unsupported) are in the Scope column and in the record.
- An accepted decision can cover work that is not built. The record says which parts exist.

## Dates and rechecks

- The Date column gives the date of the decision or of its evidence, as the record states it. Versions, licenses, patents and measurements are as of that date, unless a line gives a later one.
- A recheck is a date or an event on which the evidence is read again. "Open" means that the recheck is not complete; the row names any part that is recorded. "No result recorded" means that the record holds no result for it. Rechecks named R1, R2 and R3 are defined in each record, so R1 of one record is not R1 of another.
- An accepted patent risk is not a legal clearance.

## Index

| Record | Status | Date | Scope | Recheck trigger |
|---|---|---|---|---|
| [3D model family](3d-model-family.md) | Accepted | 2026-10-25 | STL, OBJ, PLY, glTF and GLB through one mesh model and in-house code. The STL, OBJ and PLY routes are beta; glTF and GLB are not built. Draco and meshopt compression is refused. No patent record was searched for OBJ and PLY: an accepted risk since 2026-11-18, not a legal clearance. | No date. A format whose patent record cannot be confirmed stays unregistered, except OBJ and PLY. Reopens when the glTF reader outgrows its estimate, when a qualifying Draco or meshopt decoder appears, or when scene-graph output is wanted. |
| [Add-on system](add-on-system.md) | Accepted | 2026-11-18 | Separately installed programs, each in a sandbox without network access, for formats that Iqleb does not convert itself. Iqleb does not download, bundle or install them. Built for the command line on Linux (x86-64, kernel 6.2 or later). Every other system refuses add-ons, and the desktop part is not built. | No date. Reopens on a platform whose sandbox cannot deny the network, a supported macOS sandbox, a qualifying WebAssembly runtime, or legal advice against publishing a bridge (an add-on that uses another program the user installed). The record lists what Windows needs. |
| [Ambiguous extensions in menus](ambiguous-extensions-in-menus.md) | Accepted | 2026-12-30 | The Windows 11 menu reads at most 817 bytes of a `.ts` file and offers Iqleb only for a transport stream. Static menus leave `.ts` out. | No date. Repeat the tests when a Windows release stops asking again after `E_PENDING`, or when a Linux file manager shows actions by sniffed type. |
| [Camera RAW embedded preview](camera-raw-embedded-preview.md) | Accepted | 2026-10-27; ARW, RW2 and RAF measured again 2026-12-24 | Camera RAW files give their largest embedded JPEG preview, as a beta route. A preview that does not cover the picture is refused. Sensor data is not decoded, and ARW, RW2 and RAF are not registered. | 2027-04-25 for the refusal to decode sensor data. A new measurement can register ARW, RW2 or RAF. |
| [Document and presentation backends](document-format-feasibility.md) | Accepted | 2026-08-29 | No third-party DOCX, PDF or presentation parser, native binary or helper is selected; in-house adapters do this work. `pulldown-cmark` is approved for Markdown. | Before any dependency or helper-version change. The DOCX, PDF, presentation and helper candidates were due 2026-11-29: no result recorded. Calamine 0.39.0, `quick-xml` 0.42.0, `zip` 9.9.0 and `pulldown-cmark` 0.13.6 were rechecked on 2026-12-22; next by 2027-03-06 and before any Calamine or `quick-xml` update. The workspace asks for Calamine 0.40: no result recorded for it. |
| [EOT and MicroType Express patent grant](eot-mtx-patent-grant.md) | Accepted | Follows a patent audit of 2026-11-01 | Compressed EOT fonts are refused: the patent grant is unverified from a primary source, and no decoder exists. | No date. Reopens when the Monotype grant and the W3C submission are read and recorded, or when maintainers record an exception to rule 4 of the [dependency policy](../../engineering/dependency-policy.md#choosing-a-dependency). The refusal changes only together with a decoder. |
| [Family scaffolding and route options](family-scaffolding-and-route-options.md) | Accepted | Not stated | How the registry declares families and formats, and why conversion options are written by hand. | None stated. |
| [Geodata model](geodata-model.md) | Accepted | 2026-10-25 | Geometry is a column of the Tabular family, handled by in-house code. Every route is beta. Shapefile and GeoPackage are read only. | R1, due 2026-11-15, is recorded: 2026-10-27 for GeoJSON, GPX, KML and KMZ, 2026-10-30 for Shapefile and GeoPackage. A source that contradicts the evidence makes that format unsupported. The record also lists events. |
| [Image codec backends](image-codec-backends.md) | Accepted | 2026-10-25; WebP 2026-11-18 | Static SVG is beta. AVIF, HEIC, JPEG XL and JPEG 2000 are unsupported. WebP stays as input and output with a residual patent risk: an accepted risk, not a legal clearance. | R1, first due 2026-11-15, is open and due before v0.1.0. AVIF 2027-01-25; every row 2027-04-25. The record names the evidence that reopens JPEG XL, JPEG 2000 and HEIC. WebP: a clarified Google grant, a reversal by the maintainers, or expiry of the latest listed patent (2032-07-09 or later). |
| [Localization layout](localization-layout.md) | Accepted | 2026-12-23 | One folder of JSON files per language, English as the source, other languages loaded on demand. | No date. Reopens when outside translators join, or when a string needs grammar that the plural forms cannot express. |
| [Markdown to PDF](markdown-pdf-decision.md) | Deferred | Libraries rechecked 2026-09-05 | Markdown to PDF is not built, and no Document-family input has a PDF target. The intended profile is semantic PDF, with selectable text instead of pixel fidelity. | No date. Reopens only with a concrete composition of libraries and code that meets every requirement in the record, and its checks and dependency gates. |
| [Media engine](media-engine.md) | Accepted | 2026-10-25; copy-only routes 2026-11-18 | In-process Rust only, without a helper, lossy encoder or video codec; a tier for each codec and container. Copy-only routes never encode or decode: an accepted risk, not a legal clearance. | R1 is done for FLAC, Vorbis and ALAC (2026-11-15), R2 is done in part (2026-12-24), and R3 found none of the FLAC, Ogg, Vorbis and ALAC routes ready for stable (2026-12-24). Next 2027-01-15 (Opus, AV1, AAC), 2027-04-25 (includes the rest of R2) and 2027-12-01 (H.264 patents). The record also lists events for each codec. |
| [PDF page rendering](pdf-page-rendering.md) | Accepted | 2026-10-25 | PDF to image is unsupported for now. `hayro` in process is the prepared beta route, and it is not built. | 2027-01-25, and on each of four triggers: minimum Rust version, bounded wrapper with fuzz target, patent sources, annotations and non-Latin text. |
| [Presentation rendering](presentation-rendering.md) | Accepted | 2026-10-25 | An in-house slide renderer for a documented subset, without LibreOffice. Supported routes are beta; PPT and Keynote inputs are unsupported. | R1, first due 2026-11-15, is open and due before v0.1.0. Of its sources, only the Microsoft Open Specification Promise has been read (2026-12-22). Crates and formats 2027-01-25. The record also lists events. |
| [Product boundary: families and routes](product-boundary-families-and-routes.md) | Accepted | Not stated | Which format families and cross-family routes are approved. Approval does not mean that a route is built. No new format family is added before v0.1.0 is tagged. | No date. A route whose only options fail the dependency policy becomes unsupported. |
| [Table splitting](table-splitting.md) | Accepted | 2026-12-22 | A table may be split by row count or by a column, with every row written once and unchanged. Splitting into sheets is built; splitting into workbooks is not. | None: no external dependency. |
| [Text layout, shaping and fonts](text-layout-shaping-font-policy.md) | Accepted | 2026-10-25 | In-house layout and PDF font objects over pure-Rust shaping, for generated PDFs. Noto Sans, Arabic and Hebrew are bundled; CJK is not. Dependent routes are beta. | R1, first due 2026-11-15, is open and due before v0.1.0. R2 2027-01-25. The record also lists events. |
| [Typed output preservation](typed-output-preservation.md) | Accepted | 2026-12-22 | Parquet and Arrow IPC outputs do not keep decimal, time-of-day, duration or time-zone types. Decimals stay text in v0.1.0. | No date. Reopens when an ORC or Avro writer is added, or when a user reports a concrete failure caused by the lost type. |

### Pages of the document and presentation record

The record on document and presentation backends continues on five pages in `document-format-feasibility/`:

- [Outcome](document-format-feasibility/1-outcome.md)
- [Selection criteria and evidence](document-format-feasibility/2-selection-criteria-and-evidence.md)
- [Dependency strategy](document-format-feasibility/3-dependency-strategy.md)
- [Helper and packaging contract](document-format-feasibility/4-helper-and-packaging-contract.md)
- [Explicit non-goals](document-format-feasibility/7-explicit-non-goals.md)

## Add or change a record

1. Copy [`0000-template.md`](0000-template.md) to a new file in this folder. Name the file after the subject, in lowercase words joined by hyphens and without a number.
2. Fill in every section. State the date of the evidence, and mark every statement that was not read from a primary source as unverified.
3. Add a row to the index in the same pull request.

A pull request that changes the status, scope or recheck of a record updates its row too. When a recheck is done, write its date and result in the record. When a new record replaces an old one, set the old one to Superseded and name the new file in both the old record and its row.
