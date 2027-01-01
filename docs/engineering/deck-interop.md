# Presentation interoperability

This page records a check of the PPTX and ODP routes against python-pptx, LibreOffice and poppler, which share no code with Iqleb. [Presentations](../reference/formats/presentations.md) describes the routes.

## Run of 2026-12-30 (Linux)

| Item | Value |
| --- | --- |
| Build | Iqleb 0.1.0, development version, release build |
| Programs | python-pptx 1.0.2 (MIT), LibreOffice 24.2.7.2 (MPL-2.0), Pillow 13.0.0 (MIT-CMU), poppler-utils 24.02.0 (GPL), Python 3.13.18 |
| Input files | a three-slide deck with invented text, made by the script on each run; none is committed or taken from a third party |
| Result | 73 checks, no difference |

## What is converted

The script `scripts/corpus/check-decks.py` has python-pptx write the deck from its default template. LibreOffice then saves it as ODP, and that ODP again as PPTX. The deck holds:

- a title and bulleted runs with bold, italic and color;
- speaker notes;
- a table with a merged cell;
- a picture and a hyperlink;
- a hidden slide with rotated Arabic text and a group;
- an author and a different last editor.

## What Iqleb reads

| Input made by | Outputs | Result |
| --- | --- | --- |
| python-pptx (PPTX) | PDF, PNG | as expected |
| LibreOffice (PPTX) | PDF, PNG | as expected |
| LibreOffice (ODP) | PDF, PNG, PPTX | as expected |

The same values are compared for every input:

| Output | Compared |
| --- | --- |
| PDF | page count and size, words of the two shown slides, characters of the hidden slide, title, author, link target, picture pixels, two fill colors |
| PNG | slide count, the note about speaker notes, three fill colors |

The hidden slide holds rotated Arabic, which poppler extracts in pieces, so its characters are compared and not their order.

## What Iqleb writes

| Output | Opened by | Compared | Result |
| --- | --- | --- | --- |
| PPTX from ODP | python-pptx | against the source deck: slide size, title, author, hidden slide, text of every shape and cell, bold, italic and color, link, table and merge, picture bytes | as expected |
| PPTX from ODP | python-pptx | against LibreOffice's PPTX export of the same ODP: position, size and rotation of every shape | as expected |
| PPTX from ODP | LibreOffice | slides shown, words of each slide, table header fill | as expected |
| PPTX from PDF | python-pptx | slide count, words, table values, bold, italic and color | as expected |
| PPTX from PDF | LibreOffice | slide count and words | as expected |
| ODP | none | Iqleb has no ODP writer | not applicable |

The run also shows these limits, which the documentation or a printed note states:

- Speaker notes are not written or drawn.
- PDF to PPTX keeps no link annotations and omits a picture stored with `FlateDecode`.

## Not checked

Microsoft PowerPoint, Keynote, Google Slides and systems other than Linux. This record claims no result for them.

## Run the check

```sh
apt-get install -y libreoffice-impress poppler-utils
pip install python-pptx pillow
cargo build --release -p iqleb-cli --locked
python3 -I scripts/corpus/check-decks.py target/release/iqleb < /dev/null
```
