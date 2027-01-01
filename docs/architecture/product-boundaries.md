# Product boundaries

Iqleb is an offline, native file converter. This page states what it does and does not do. The constraints apply to every format and surface. Active work is tracked in issues; an issue does not override these constraints.

## Runtime scope

Iqleb converts local files into supported output formats, with read-only inspection to help users choose a conversion.

A proposal that requires crossing one of these boundaries is refused, and the scope problem is recorded in its issue before implementation.

### Network

- Iqleb's own code contains no networking: no uploads, remote parsing, accounts, cloud services, telemetry or automatic updates. The checks that back this are listed in [`SECURITY.md`](../../SECURITY.md).
- The claim covers every process that Iqleb starts: an add-on runs with the network blocked by the operating system, or is not run.
- The desktop window uses the system web view (WebView2 on Windows, WKWebView on macOS, WebKitGTK on Linux), which Iqleb does not control. The claim covers Iqleb's own code.
- Build, dependency, release and contributor tools may access GitHub and other development services. That access is outside the shipped product runtime.
- A file on a network share or a mounted remote folder is converted like any other file, without detecting or refusing it. The operating system's file access then uses the network. The limits are in [`SECURITY.md`](../../SECURITY.md#files-on-network-shares).

### External programs

Iqleb starts no external program, with one exception: an add-on that the user installed and enabled, under the add-on contract in the [add-on system decision](decisions/add-on-system.md).

- Add-on support is off until the user turns it on.
- Iqleb never downloads, updates, bundles or installs an add-on, and never searches `PATH`.
- An add-on gets no network access, reads only the input, its own listed files and the system libraries, writes only a private staging directory, and starts no process.
- An add-on route is declared in the format registry, obeys every fence on this page, is labeled as an add-on route on every surface, and is not part of Iqleb's supported matrix.

Three uses of the operating system are not covered by this rule:

- On macOS the app runs the system programs `defaults` and `pbs` to switch its Finder menu on and to refresh Finder ([macOS](../platform/macos.md#installed-by-the-app)).
- When the user clicks Open, Open with, Show in folder or the Explorer item [Open in Excel](../platform/windows-context-menu.md#open-in-excel), Iqleb hands the file or folder to the system's own opener or app chooser. See [`SECURITY.md`](../../SECURITY.md#conversion-history).
- After the user confirms it, the desktop app asks the system to open the user's web browser at the single fixed address of [the update page](../../SECURITY.md#the-update-page). This is the only further handoff allowed. Iqleb itself still connects to nothing.

### Data edits

Iqleb does not edit data or run transformations. Cell edits, column selection, renaming, retyping, user-authored SQL queries and schema-editing tools are out of scope. Parser options describe the input; they are not a transformation language.

There is one narrow exception: a delimited-text conversion may declare the parsing and representation of named columns (Text, Int64, Float64, Boolean, Date32, Timestamp). This reinterprets the source fields and never edits, renames, reorders, filters or computes values.

Splitting one table into parts, by row count or by the values of a column the user names, is partitioning, and it is in scope for sheets and workbooks ([table splitting decision](decisions/table-splitting.md)):

- Every source row is written exactly once, unchanged, in source order within its part, and every column is kept.
- The user names a column, never a value, a condition or an expression.
- Nothing is sorted, filtered, deduplicated, aggregated or renamed.

Iqleb is not an interactive spreadsheet or image editor. Cropping, resizing, filtering and other content-editing tools are out of scope.

## Format families and fidelity

[The shared Rust format registry](../../core-formats/src/) defines supported inputs, outputs, families and allowed conversion pairs. Frontend and shell surfaces are generated from that registry; no other independent format matrix is maintained.

Conversions stay within a family unless a route in [Cross-family routes](#cross-family-routes) says otherwise:

- Tabular data uses Arrow record batches.
- Images decode to pixels and re-encode.
- Documents and presentations use their own bounded semantic model and never pass through Arrow, except that the tables of a PDF become Arrow record batches on the way to a tabular format.

A registered family does not imply that every possible pair is supported. In particular, document conversions have an explicit, narrower matrix. Every family is offline, deterministic, never edits content and reports fidelity loss as notes. Not every loss has a note ([what can go wrong](../../README.md#what-can-go-wrong)).

### Registered families

The registered families are Tabular, Image, Document, Presentation, Audio, Video, Caption (subtitles), Archive, Font and Model (3D). Every route that starts from a Video, Presentation, Font or Model file is beta. See the [decision on families and routes](decisions/product-boundary-families-and-routes.md).

Registering a family does not by itself enable a format: a family reports `available: false` until one of its formats is registered ([family scaffolding](decisions/family-scaffolding-and-route-options.md)).

The families beyond Tabular, Image, Document and Presentation register the following formats:

| Family | Input and output | Input only |
|---|---|---|
| Audio ([formats](../reference/formats/audio.md)) | WAV, AIFF, FLAC, M4A, CAF, AU | MP3, Ogg Vorbis |
| Video ([formats](../reference/formats/video.md)) | MP4, MOV, MKV, WebM, 3GP, 3G2, M4V | MPEG-TS, MPEG-PS |
| Caption ([formats](../reference/formats/captions.md)) | SRT, WebVTT, ASS, SSA, LRC, TTML, SBV, MicroDVD | |
| Archive ([formats](../reference/formats/archives.md)) | ZIP, TAR, TAR.GZ, TAR.ZST, TAR.XZ, TAR.BZ2, GZ, ZST, XZ, BZ2, LZ4, 7z | CAB, ISO, CBZ, CB7 |
| Font ([formats](../reference/formats/fonts.md)) | TTF, OTF, WOFF, WOFF2 | EOT, TTC, OTC |
| Model ([formats](../reference/formats/models.md)) | STL, OBJ, PLY | |

### New inputs

These inputs need no decision of their own, because they stay inside their family:

- Stats-package, dBase, MessagePack, BSON, CBOR, HTML-table, XML-record, contact and calendar files join Tabular.
- Geodata files (GeoJSON, GPX, KML and KMZ, Shapefile, GeoPackage) join Tabular with a `geometry` WKT column. They carry their declared coordinate system without applying it; see the [geodata decision](decisions/geodata-model.md).
- Mail, notebook, HTML, markup, RTF, EPUB, FictionBook and Kindle files join Document. Kindle is [unsupported](../reference/formats/unsupported-and-beta.md) for now.
- Further raster formats join Image.

## Cross-family routes

Every image input may target PDF, which places the decoded or passed-through image on a page without resampling, cropping or editing it. Page size and margin choose the page the image sits on; they are layout, not image edits. Combining several images into one PDF orders whole images as pages and is not a page editor: splitting, merging existing PDFs, rotating or reordering pages inside a PDF stay out of scope.

Exactly these further routes are approved. A beta route ships behind the [beta tier](../reference/beta-routes.md) and graduates by [its checklist](../reference/beta-routes.md#graduating-a-route-to-stable). A route whose only implementation options fail the dependency rule becomes unsupported with the reason recorded; that is not a broken fence.

| Route | Outcome | Fence |
|---|---|---|
| PDF to image | Approved as beta; not built ([PDF page rendering decision](decisions/pdf-page-rendering.md)) | Whole pages as the file defines them; page selection is selection, DPI is layout; no cropping, regions or OCR. |
| PDF to tabular | Approved as beta | Text-first cells; no typing, cleanup, column selection or edits. |
| Deck to PDF and image | Approved as beta | Every slide rendered as authored; hidden-slide policy documented; no slide editing. |
| PDF to deck | Approved as beta | Page-per-slide placement of semantic content; no restyling. |
| Tabular to PDF | Approved as beta | Values as the reader produces them; page size, orientation and margin are layout; no formulas, charts, cell styling or merged-cell reproduction; a page ceiling refuses instead of truncating. |
| Tabular to Markdown | Approved as beta | Values as the reader produces them, delimited text as its source spelling; no summarizing, truncating, sampling or column selection. |
| Video to audio | Approved | Selects a stream and writes it, copied or decoded and encoded again; no trimming or mixing. |
| GIF and video, both directions | Approved as beta; not built, and no work on it is planned | Size or frame ceilings refuse the conversion instead of scaling or dropping frames. |
| Caption to `plain-text` | Approved | Cue text only, no timing. |
| Archive repack | Approved | See [Archive fence](#archive-fence). |
| Comic archives to PDF | Approved | Entries become pages in natural order, as whole images, through the existing image to PDF writer; nothing is resized or cropped. |
| Font and Model (3D) families | Approved as beta | Fonts: container conversion only, no subsetting, glyph or outline changes. Models: format conversion only, no mesh editing, repair, decimation or rescaling. |

Rejected routes: none. Any route not listed is out of scope until the project owner approves it.

## Media editing fence

Allowed conversion parameters for Audio and Video: container, codec, bitrate or quality preset, and sample rate or channel count only where the target requires it or the user sets it (default: preserve). Not allowed: trim, crop, scale, frame-rate change, filters, normalization, mixing, fades, speed or pitch change, tag or metadata editing.

## Font fence

Font conversion is container conversion only: TrueType and OpenType files (`.ttf`, `.otf`) and the WOFF and WOFF2 wrappers around them. Embedded OpenType (`.eot`) and collections (`.ttc`, `.otc`) are input only. Table contents are carried byte for byte; only the table directory, checksums and compression change. Out of scope: subsetting, instancing variable fonts, hinting or outline changes, conversion between TrueType and CFF outlines, renaming and any glyph edit. The routes and their rules are in [Font formats](../reference/formats/fonts.md).

## Archive fence

Archive conversion is repacking only. Entries are copied verbatim between ZIP, TAR, TAR.GZ, TAR.ZST, TAR.XZ, TAR.BZ2, 7z and single-file compression streams; CAB and ISO are read-only (beta); RAR is unsupported (see [unsupported formats](../reference/formats/unsupported-and-beta.md)). Out of scope: extract-to-folder, adding, removing or renaming entries, and password handling.

## Same-format output

Same-format output needs a meaningful encoding choice. Parquet recompression or row-group resizing, image quality/lossless re-encoding and audio or video codec and bitrate choices are permitted conversion operations. They do not authorize content editing or a generic same-format copy command.

## Fidelity and representation

Preserve data meaning to the extent supported by the target format and report formatting or fidelity loss explicitly. Representation adapters, such as encoding nested values for flat formats or flattening document formatting, must follow the format contract; they do not authorize user-defined transforms. Do not promise that a lossy format conversion preserves every source feature.

## Text file extensions

Extension meanings must remain unambiguous. `.txt` input is delimited tabular data or a plain-text document, chosen by its content and the conversion target; plain-text output is selected with the `plain-text` token or a `.txt` output name, never by default, and `txt` is not a token. The rules are in [Plain text documents](../reference/formats/documents/word-markdown-and-markup.md#plain-text-document-ingestion-txt).

## Related pages

See [README.md](../../README.md#supported-conversions) for the current user-facing matrix and [core engine rules](../../core/AGENTS.md) for scoped implementation constraints.
