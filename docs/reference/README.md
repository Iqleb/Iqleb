# Reference

These pages describe what Iqleb does: the command line, the desktop notices, the library preview, add-ons, and each family of formats with its limits.

## Guides and core reference

| Page | Scope |
|---|---|
| [Turn a large text file into an Excel workbook](text-to-excel.md) | Steps for the desktop app and the command line: separators, encodings, splitting into sheets, and the limits. |
| [Command line](cli.md) | Subcommands, options, piping, batches, splitting tables, loss policy and verification. |
| [JSON output](cli/json-schemas.md) | The fields that `convert`, `inspect` and `formats` print with `--json`. |
| [Exit codes, environment variables and dry-run plan](cli/execution-and-planning.md) | Exit codes, `IQLEB_*` variables, `--dry-run`, shell completions and man pages. |
| [What can go wrong](what-can-go-wrong.md) | What a conversion can lose, when Iqleb refuses a file, and how much disk space and memory it can need. |
| [Conversion notes](notes.md) | Every kind of note, which ones count as a loss, and `--fail-on-loss`. |
| [Desktop notices](notices.md) | What the desktop app says about a conversion before and after it runs. |
| [Beta routes](beta-routes.md) | What stable and beta mean, the limits of each beta route, and how a route becomes stable. |
| [Use Iqleb as a library](library.md) | The preview of the Rust crate `iqleb-core`: an example, what the preview covers, and what a caller should know. |

## Add-ons

[Add-on reference](add-ons/README.md) is the start page.

| Page | Scope |
|---|---|
| [Install and manage add-ons](add-ons/manage.md) | The add-ons folder, the commands of `iqleb addons`, and what Iqleb records. |
| [Convert and inspect with an add-on](add-ons/convert.md) | The options, the checks on the output, the report and the errors. |
| [Write an add-on](add-ons/author-guide.md) | A first add-on and how to test it. |
| [Add-on manifest](add-ons/manifest.md) | Every key of `addon.json` and its bounds. |
| [Add-on protocol 1](add-ons/protocol.md) | Messages, order, limits and error codes. |

## Formats

| Page | Scope |
|---|---|
| [Tabular formats](formats/tabular.md) | The supported formats, the shared data model, and links to the page of each format. |
| [MessagePack, BSON and CBOR](formats/binary-json.md) | Input shapes, type mapping, refusals, limits and output layout. |
| [Document formats](formats/documents.md) | The supported conversions and links to the pages on [PDF conversion](formats/documents/pdf-conversion.md), [reading PDF files](formats/documents/pdf-reading.md), [PDF page layout](formats/documents/pdf-layout.md), [Word input](formats/documents/docx-reading.md), [Markdown](formats/documents/markdown.md), [RTF, HTML, plain text and markup](formats/documents/word-markdown-and-markup.md), and [HTML, ebooks and mail](formats/documents/html-ebooks-and-mail.md). |
| [Presentation formats](formats/presentations.md) | Reading PowerPoint and OpenDocument decks, slides to PDF and images, and writing PowerPoint files from PDF and ODP. Every one of these conversions is beta. |
| [Image formats](formats/images.md) | The supported formats, the pixel model, and links to the pages on [limits and memory](formats/images/limits-and-memory.md), [JPEG, BMP and TIFF](formats/images/jpeg-bmp-and-tiff.md), [encoding and color](formats/images/encoding-and-color.md), and [multi-page images, beta formats and PDF output](formats/images/decoders-and-beta-formats.md). |
| [Audio formats](formats/audio.md) | Containers and codecs, sample, rate and channel rules, tags, options, limits and inspection. |
| [ALAC encoder](formats/alac-encoder.md) | What the encoder for M4A output guarantees, its provenance and license, and how it is verified. |
| [Video formats](formats/video.md) | Containers and codecs, copying streams without encoding, video to audio, limits and inspection. |
| [Captions and lyrics](formats/captions.md) | SRT, WebVTT, ASS, SSA, LRC, TTML, SBV and MicroDVD: reading, writing, markup and limits. |
| [Archive formats](formats/archives.md) | Links to the pages on [formats and routes](formats/archives/formats-and-routes.md) and [entries, limits and testing](formats/archives/entries-limits-and-testing.md). |
| [Font formats](formats/fonts.md) | TTF, OTF, WOFF, WOFF2, EOT and font collections (beta): what is kept, limits and verification. |
| [WOFF2 `glyf` transform](formats/fonts-woff2-glyf-packing.md) | How many fonts Iqleb writes without the transform, measured over system fonts. |
| [3D model formats](formats/models.md) | STL, OBJ and PLY (beta): the mesh model, `.mtl` rules and limits. |
| [Unsupported and beta formats](formats/unsupported-and-beta.md) | Which formats are not converted and why, what an add-on can lift, and what a beta route is. |
