# Independent readers

`cargo xtask independent-readers` checks Iqleb's output with five tools that share no code with Iqleb. All five are development-only: the product never calls them and ships none of them. Iqleb's own code contains no networking; see [`SECURITY.md`](../../SECURITY.md) for what that claim covers.

| Tool | Checks |
|---|---|
| LibreOffice (`soffice`) | reads ODT, DOCX and XLSX files |
| pandoc | reads ODT, DOCX and EPUB files |
| EPUBCheck | validates EPUB files |
| Pillow | reads pictures |
| `pdftoppm` (poppler-utils) | renders the PDF that embeds a JPEG |

## Running it

```sh
cargo xtask independent-readers < /dev/null
```

In Windows PowerShell 5.1:

```powershell
$null | cargo xtask independent-readers
```

The command looks for `soffice`, `pandoc`, `epubcheck` and `pdftoppm` on `PATH`, and for the Pillow package in `python3`. It prints one line per tool:

```text
FOUND soffice LibreOffice 24.2.7.2 420(Build:2)
FOUND pandoc pandoc 3.1.3
FOUND epubcheck EpubCheck v5.4.0 - Validate your ebooks
FOUND pillow Pillow 13.0.0
FOUND pdftoppm pdftoppm version 24.02.0
PASSED independent readers: <n> test(s) with soffice, pandoc, epubcheck, pillow, pdftoppm
```

| Situation | Output | Exit |
|---|---|---|
| No tool installed | `SKIP <tool>: not installed` for each, then `SKIPPED independent readers: no tool is installed, so no check ran` | 0 |
| Some tools installed | `FOUND` for them, `SKIP` for the others, their tests run, then `PASSED ... (<tools> SKIPPED)` | 0 when they pass |
| All installed | every tool `FOUND`, all tests run, `PASSED ...` | 0 when they pass |
| A check fails | the failing test output | non-zero |
| Cargo reports no test ran | `no independent-reader test ran ...` | non-zero |

A skip never prints `PASSED`. The command also refuses to report a pass when the test run executed zero tests, because a silent skip that reports a pass hides a failing check.

Every call of a tool has a limit of 120 seconds. A tool that runs longer is stopped with the processes it started, and its test fails. Asking a tool for its version has a limit of 60 seconds.

### Running one check by hand

A test name starts with its tool: `soffice_`, `pandoc_`, `epubcheck_`, `pillow_` or `pdftoppm_`. Use that prefix as a filter:

```sh
cargo test -p iqleb-core --test independent_readers -- --ignored pandoc_
cargo test -p iqleb-core --test integration_media -- --ignored pdftoppm_
```

A hand run with the tool missing fails instead of skipping.

## Installing the tools

On Ubuntu:

```sh
apt-get install -y libreoffice-writer libreoffice-calc pandoc poppler-utils python3-pil epubcheck
```

- EPUBCheck needs Java. The `epubcheck` package of Ubuntu 24.04 is version 4.2.6, which checks EPUB 3.2. It is a Java archive that starts only where the kernel can run one directly.
- In a container the packaged EPUBCheck usually cannot start, and the command then prints `SKIP epubcheck: not installed`. There, `pip install epubcheck` gives a newer version that starts everywhere. It leaves out messages that name no place in the book.
- Pillow is looked for in `python3`. A Windows installation that has only `python.exe` prints `SKIP pillow`.

## When it runs

The check runs only on a host that has the tools. Other machines print `SKIP` and carry on. It has been run on Linux only.

No workflow installs the tools, and no schedule starts the check. A scheduled job needs a decision by the maintainers. The static checks job of `ci.yml` runs the preflight with its `independent-readers` row, which covers only tools that the runner already has and is skipped when there are none. The affected-tests job leaves the row out. Any host with the tools can run the same check. For the state of Actions see [Current Actions status](../ci.md#current-actions-status).

### Weekly run

A maintainer runs the command once a week on current `main`, on a host that has all five tools, and posts the printed `FOUND` and `PASSED` lines as a comment on the open issue that tracks the format checks against other programs. Report a failure as an issue of its own.

### Preflight

The full preflight has an `independent-readers` row after `module-graph`. `--skip independent-readers` skips it.

The row is skipped, with the reason shown in the summary, when the diff changes nothing under these paths:

- `core/src/rich_content/odt_write`
- `core/tests/independent_readers`
- `core/tests/common/outside_tool.rs`
- `core/tests/image_pdf/jpeg_colour`
- `core/tests/image_pdf/support/`
- `iqleb-image/src/pdf_embed.rs`
- `iqleb-image/src/jpeg_colour.rs`
- `iqleb-image/src/jpeg_segments.rs`
- `core/src/image_pdf.rs`
- `core/src/image_pdf/`
- `xtask/src/independent_readers`
- `xtask/src/preflight/shared_graph.rs`
- `xtask/src/preflight/cargo_step.rs`
- `xtask/src/preflight/steps.rs`

A change to the DOCX, EPUB, XLSX or picture writers does not start the row. The weekly run covers them.

When none of the five tools is installed, the row reports `SKIP ... not installed (soffice, pandoc, epubcheck, pillow, pdftoppm not on PATH ...)`, the same way `gui-smoke` reports a missing browser. It costs one `PATH` scan in that case.

## What it checks

### ODT

Each test writes an ODT from a fixture with `write_odt` and reads it back with Iqleb's own reader. It then compares the text and structure that each tool extracts with what Iqleb read from the same file.

| Concern | File | soffice (`--convert-to txt:Text`, `html`) | pandoc (`-t json`) |
|---|---|---|---|
| Headings, paragraphs, links | `structure.rs` | text lines in order | heading levels, paragraph text, link targets |
| Lists, bullets and numbered marker formats | `lists.rs` | list item text in order | bullet and ordered list nesting, start numbers, numbering style and delimiter |
| Tables | `tables.rs` | cell text in order | row and cell text |
| Right-to-left text | `rtl.rs` | text intact | text intact |
| Later-section headers and footers, page break | `page_parts.rs` | header, footer and body text present | body text order |

### DOCX, EPUB, XLSX and pictures

The DOCX and EPUB tests write the same fixtures and compare with the document they were written from.

| Output | File | Tool | What is compared |
|---|---|---|---|
| DOCX | `docx.rs` | soffice | text in order, the markers of decimal lists, heading levels, the link, table and cell count |
| DOCX | `docx.rs` | pandoc | text in order, list nesting and decimal numbering, the bytes of a picture |
| EPUB | `epub.rs` | pandoc | text in order, heading levels, the link, the bytes of a picture |
| EPUB | `epub.rs` | epubcheck | no error and no warning |
| XLSX | `xlsx.rs` | soffice | every cell as LibreOffice shows it: text, numbers, dates, booleans, a formula-like text, leading zeros, a 20-digit number, a line break, Arabic |
| PNG, BMP, TIFF, WebP, GIF, TGA, PNM, QOI, ICO, ICNS | `pictures.rs` | pillow | every pixel of an opaque picture with 16 colors and of one with a single color |
| PNG, BMP, TIFF, WebP, TGA, QOI, ICO, ICNS | `pictures.rs` | pillow | every pixel and its transparency |
| JPEG | `pictures.rs` | pillow | size, and each channel less than 60 from the source |

### Documented differences

Each difference below is handled in the test or helper named, and nothing else is tolerated:

- LibreOffice's text export starts with a UTF-8 byte-order mark. `soffice_text` in `support.rs` strips it.
- LibreOffice's text export prefixes each list item with its marker or a bullet glyph. The list test compares the end of each line with the item text and, for numbered items, checks that the line starts with the marker Iqleb read (`a)`, `(i)`, `IV.`).
- pandoc does not keep the start value of an ordered list: a list written to start at 3 reads as a decimal list from 1 (`pandoc_reads_a_list_that_starts_at_three_as_a_decimal_list`). LibreOffice does keep it (`<li value="3">`), and `soffice_exposes_the_list_styles_and_start_value` checks that.
- pandoc does not read headers, footers, page breaks or paragraph direction. The pandoc tests for those fixtures check the body text order only; LibreOffice checks the headers and footers (through a `fodt` conversion), the page break (`page-break-before: always`) and the direction (`dir="rtl"`).
- pandoc ends a table cell or list item paragraph as `Plain`, not `Para`; the extraction treats both as paragraph text.

### The PDF render check

The test converts a JPEG to PNG with Iqleb, converts the same JPEG to PDF, and renders the PDF with `pdftoppm` at 48x40. It requires a mean per-channel difference under 10 from the PNG. This catches a wrong `/ColorTransform` entry that Iqleb's own reader would not notice.

The JPEG fixtures have these component ids:

| Component ids | Markers |
|---|---|
| uppercase `RGB` | none, JFIF, Adobe transform 1, 255 or 0 |
| numbered: `[1,2,3]`, `[3,2,1]`, `[0,1,2]`, `YBR` | none, JFIF, Adobe 1 or Adobe 0 |
| lowercase `rgb` | JFIF, Adobe 1 or Adobe 0 |

Iqleb embeds them as DCTDecode, except uppercase `RGB` ids with JFIF, Adobe 1 or Adobe 255, which it stores as pixels.

The repository has no test that compares the rendering with PDFium.

### Comic archives to PDF, checked by hand

On 2026-12-24 a CBZ and a CB7 with the same four pages were converted. The pages were two JPEG and two PNG pictures, one of them a double-page spread, and a `ComicInfo.xml` asked for right-to-left reading.

- The two PDFs were byte-identical.
- MuPDF 1.28.7, PDFium 159.0.8149.0 and Poppler 24.02.0 each drew four pages in the natural order of the names, at the same sizes and with the source colors at two points of every page.
- MuPDF also read the title and the right-to-left direction.

No test repeats this.

### EPUB in three readers, checked by hand

On 2026-12-24 five books that Iqleb wrote were opened on Ubuntu 24.04 in Calibre 7.6.0 (`ebook-viewer`), Okular 23.08.5 and MuPDF 1.28.7. Four were made from Markdown: a book with nested headings, a table and a list, an Arabic one, a Hebrew one and a text without headings. The fifth was made from a DOCX with a PNG and a BMP.

- All three readers showed the text, headings, table, list and PNG. In place of the BMP they showed `[image omitted]`, and nothing after it was lost.
- All three set the Arabic and Hebrew lines from the right. In Calibre the left arrow key turned the Arabic book to its second chapter, so it follows the declared page direction.
- Calibre and MuPDF showed the full nested table of contents. Okular showed none, because it reads only the EPUB 2 `toc.ncx`, which the books of that check did not hold. Iqleb now writes `toc.ncx` in every EPUB; Okular's result with it is not recorded here.
- EPUBCheck, from the Ubuntu package `epubcheck`, reported no error and no warning for the five books.

Apple Books and Thorium were not tried, and no book came from a real user file. No test repeats this.

## What it does not prove

- It does not prove that Word, Excel, Pages or any reader other than the five tools opens the file.
- Pillow does not read the PNM variant that holds transparency (`P7`), so a see-through PNM is not checked here. `scripts/verify-small-rasters.py` compares it with ImageMagick and ffmpeg.
- The DOCX list checks cover bullets and decimal numbers only. The lettered and roman markers that Iqleb writes are not checked here.
- It does not check appearance: fonts, colors, pagination, header placement on the printed page.
- It does not replace the desktop and file-manager checks on Windows, macOS and Linux.
- A pass on one version of a tool says nothing about another; the versions are printed on every run.

## Implementation

- The checks are `#[ignore]` tests in `core/tests/independent_readers/`, one file per concern, in their own test target. The PDF render check is the exception.
- The PDF render check is the `#[ignore]` test `pdftoppm_a_viewer_shows_the_pixels_of_the_png_conversion` in `core/tests/image_pdf/jpeg_colour.rs`. It is part of the `integration_media` binary, so a plain `cargo test` of that binary leaves it ignored.
- The command passes the tool prefixes as filters, one cargo run per test target, for the tools it found.
- The time limit of a tool call is set in `core/tests/common/outside_tool.rs`.
