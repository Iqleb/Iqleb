# Ebook interoperability

This page records a check of the EPUB, FictionBook and comic archive routes against pandoc, calibre, LibreOffice and EPUBCheck, which share no code with Iqleb. [HTML, ebooks and mail](../reference/formats/documents/html-ebooks-and-mail.md) describes the routes.

## Run of 2026-12-30 (Linux)

| Item | Value |
| --- | --- |
| Build | Iqleb 0.1.0, development version, release build |
| Programs | see [Programs](#programs) |
| Input files | a short book and numbered pictures, made by the script on each run; none is committed or taken from a third party |
| Result | 101 checks, no difference |

### Programs

| Program | Version | License |
| --- | --- | --- |
| pandoc | 3.1.3 | GPL-2.0-or-later |
| calibre | 7.6 | GPL-3.0 |
| LibreOffice | 24.2.7.2 | MPL-2.0 |
| EPUBCheck, from the `epubcheck` Python package | 5.4.0 | BSD-3-Clause |
| Pillow | 13.0.0 | MIT-CMU |
| poppler-utils | 24.02.0 | GPL |
| Info-ZIP | 3.0 | |
| 7-Zip | 23.01 | LGPL |
| Python | 3.13.18 | |

## What is converted

The script `scripts/corpus/check-ebooks.py` writes a short book with invented text in English and Arabic and a generated picture. pandoc, calibre and LibreOffice turn it into EPUB, and pandoc and calibre into FictionBook. Info-ZIP and 7-Zip pack numbered pictures as comic archives.

## What Iqleb reads

| Input made by | Outputs | Compared | Result |
| --- | --- | --- | --- |
| pandoc (EPUB 3 and EPUB 2), calibre (EPUB 2) | plain text, Markdown, DOCX | every phrase in order; headings, bold, italic, link, nested list, list start and table cells; DOCX title, author and picture pixels | as expected |
| LibreOffice (EPUB) | plain text, Markdown, DOCX | phrases, title, author, picture pixels | as expected |
| pandoc, calibre (FB2), Info-ZIP (`.fb2.zip`) | plain text, Markdown, DOCX | phrases, title, author, picture pixels | as expected |
| pandoc (EPUB and FB2 with two authors) | DOCX | the run succeeds and the DOCX author field names both, separated by `; ` | as expected |
| Info-ZIP (CBZ), 7-Zip (CB7) | PDF | picture pixels and sizes of pages 1, 2 and 10 | as expected |
| calibre (MOBI, AZW3) | none | refused with a message that names Kindle | as expected |

- LibreOffice leaves the table header row and the heading and list structure out of the book it writes, so those are not compared.
- pandoc and calibre write lists and headings in FB2 as plain paragraphs or text bullets, so structure is not compared there.
- Iqleb does not read Kindle books by design, because no published specification or patent statement exists for the format. See [Documents](../reference/formats/documents.md).

## What Iqleb writes

| Output | Opened by | Compared | Result |
| --- | --- | --- | --- |
| EPUB from Markdown, DOCX, plain text and a one-column PDF | EPUBCheck, pandoc, calibre | no EPUBCheck failure; title, author and every phrase in order; picture pixels from DOCX | as expected, within the limits below |
| FictionBook, MOBI, AZW3, CBZ, CB7 | none | Iqleb has no writer for them | not applicable |

The run also shows these limits of Markdown input, which the documentation or a printed note states:

- The metadata in front matter is not used, so the book takes its first heading as the title and has no author.
- A footnote stays literal, and so does `H~2~O`.
- Images are not imported.

## Not checked

Kindle, Apple Books, reading devices and systems other than Linux. This record claims no result for them.

## Run the check

```sh
apt-get install -y pandoc calibre libreoffice-writer poppler-utils zip 7zip default-jre-headless
pip install epubcheck pillow
cargo build --release -p iqleb-cli --locked
python3 -I scripts/corpus/check-ebooks.py target/release/iqleb < /dev/null
```
