# Font interoperability

This page records a check of the font routes against other programs, with published fonts: which fonts were converted, how the results were compared, and what the run does not cover. [Fonts](../reference/formats/fonts.md) describes the routes.

## Run of 2026-12-25 (Linux, Ubuntu 24.04)

| Item | Value |
| --- | --- |
| Build | Iqleb 0.1.0, development version, debug build |
| Programs | see [Programs](#programs) |
| Input files | the [fonts](#fonts) below, read from the installed packages; none is committed |
| Result | 100 checks, 0 problems |

## What is converted

The script `scripts/corpus/check-fonts.py` takes ten fonts and one collection from Ubuntu's font packages. Other programs wrap each font as WOFF, WOFF2 and EOT. Iqleb converts the font and each wrapped copy to every format it writes for them, and the collection to one OTF per member. Other programs then unwrap the outputs, and the script compares them with the original.

### Fonts

| Font | Package | License | What it adds |
| --- | --- | --- | --- |
| Cantarell, EB Garamond | fonts-cantarell 0.303.1, fonts-ebgaramond 0.016 | OFL-1.1 | CFF outlines |
| STIX Math | fonts-stix 1.1.1 | OFL-1.1 | a mathematics table |
| Amiri, Amiri Quran Colored | fonts-hosny-amiri 1.000 | OFL-1.1 | Arabic joining, color layers |
| DejaVu Sans | fonts-dejavu-core 2.37 | Bitstream Vera | many scripts and hints |
| Liberation Serif, Lato | fonts-liberation 2.1.5, fonts-lato 2.015 | OFL-1.1 | TrueType outlines |
| Noto Color Emoji | fonts-noto-color-emoji 2.047 | OFL-1.1 | picture glyphs, no outlines |
| Cascadia Code | fonts-cascadia-code 2102.03 | OFL-1.1 | a variable font |
| Noto Sans CJK (ten members) | fonts-noto-cjk 20230817 | OFL-1.1 | a collection of 19 MB |

### Programs

| Task | Program |
| --- | --- |
| Make and unwrap WOFF | `sfnt2woff` and `woff2sfnt`, woff-tools 2009.10.04 |
| Make and unwrap WOFF2 | `woff2_compress` and `woff2_decompress`, woff2 1.0.2, Google's reference implementation |
| Make EOT | `mkeot`, eot-utils 1.1 |
| Check outputs | `ots-sanitize` 8.2.1; `hb-shape` and `hb-view`, HarfBuzz 8.3.0 |
| Read the tables | fontTools 4.69.1 |

The tools are not all independent of each other: `ots-sanitize` reads WOFF2 with the same Google library as `woff2_decompress`. The Brotli codec in Iqleb is a Rust port of Google's. The WOFF2 code of Iqleb is its own.

## How results are compared

- Tables: every table must have the same bytes, except the whole-file checksum in `head`.
- Checksums: in a TTF or OTF, the checksum of every table and of the whole file must be right.
- Sanitizer: `ots-sanitize` must give the same exit code and the same messages as for the original.
- Shaping and drawing: `hb-shape` must place the same glyphs for a short text in the font's script, and `hb-view` must draw the same picture.

The collection is compared member by member with `hb-shape`. `hb-view` is not run on it, and `ots-sanitize` must accept each member without a message.

The tables are compared with a reference that depends on the source:

| Source | Reference |
| --- | --- |
| TTF, OTF or EOT | The original font |
| WOFF made by `sfnt2woff` | What `woff2sfnt` makes of it |
| WOFF2 made by `woff2_compress` | What `woff2_decompress` makes of it, because the format allows a decoder to pack glyphs in its own way |

The contents of every table that Iqleb unpacks from WOFF2 are the same as those from `woff2_decompress`. The order of the tables in the file differs.

## Not checked

- Conversions with metadata or private data blocks
- Collections other than Noto Sans CJK, and its members as WOFF or WOFF2
- Compressed EOT
- Table checksums inside WOFF
- Browsers
- Systems other than Linux

## Run the check

```sh
apt-get install -y woff2 woff-tools eot-utils opentype-sanitizer libharfbuzz-bin fonts-cantarell fonts-ebgaramond fonts-stix fonts-hosny-amiri fonts-dejavu-core fonts-liberation fonts-lato fonts-noto-color-emoji fonts-cascadia-code fonts-noto-cjk
pip install fonttools brotli
cargo build -p iqleb-cli --locked
python3 -I scripts/corpus/check-fonts.py target/debug/iqleb < /dev/null
```
