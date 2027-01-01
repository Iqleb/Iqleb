# Image interoperability

This page records a check of the picture routes on files that Pillow and ImageMagick wrote, with the output read back by programs that share no code with Iqleb. [Images](../reference/formats/images.md) describes the routes.

## Run of 2026-12-25 (Linux)

| Item | Value |
| --- | --- |
| Build | Iqleb 0.1.0, development version, debug build |
| Programs | Pillow 13.0.0, ImageMagick 6.9.12-98, librsvg 2.58.0, poppler 24.02.0, Python 3.13.18 |
| Input files | written during the run from pictures invented for this repository and covered by its license; none is committed |
| Result | 133 checks, no defect found |

## What is converted

The script `scripts/corpus/check-images.py` builds small invented pictures and compares every sample. It checks four areas.

### Reading

Pillow or ImageMagick writes 35 files in PNG, JPEG, BMP, GIF, TIFF, WebP, TGA, PNM, QOI, ICO, PSD and PSB, in the variants that the script lists. Iqleb converts each to PNG, which must hold what the other program reads from the same file.

### Writing

Iqleb converts PNG pictures, and the picture read back must equal the source, within the [allowed differences](#how-results-are-compared):

- Pictures of seven layouts are converted to PNG, BMP, TIFF, WebP, TGA, PNM, QOI and ICO.
- Suitable pictures are converted to JPEG, GIF, ICNS and PDF. For PDF, both the picture stored in the file and the page as poppler draws it must equal the source.

### Frames and properties

- Every page or frame of a TIFF, GIF, WebP, animated PNG and ICO file
- EXIF orientations 2 to 8
- Color profile and resolution between JPEG, PNG, TIFF and WebP. WebP holds no resolution, so only its color profile is compared

### Vector

One SVG drawing is converted to PNG and PDF and compared with the same drawing by librsvg.

## How results are compared

Lossless routes allow no difference at all. The other comparisons allow these differences, in levels of a sample:

| Comparison | Largest difference |
| --- | --- |
| Reading JPEG data, which different libraries decode | 3 |
| Reading CMYK turned into RGB | 1 |
| Writing a smooth picture as JPEG | 5 |
| Writing a smooth picture with transparency as JPEG, first laid on white | 7 |
| A drawn PDF page with transparency, which poppler lays on white | 1 |
| The drawing in PNG, off the edge of the circle | 0 |
| The drawing in PDF, off the edge of the circle | 1 |
| The drawing in PNG, on the edge of the circle | 12 |
| The drawing in PDF, which poppler draws, on the edge of the circle | 48 |

On the edge of the circle, each program smooths in its own way.

GIF is checked with pictures of few enough colors to need no reduction, and with full transparency only.

## Refused variants

Iqleb refuses TIFF files with CCITT Group 3, Zstandard and LZMA compression by name, as [Unsupported pages](../reference/formats/images/jpeg-bmp-and-tiff.md#unsupported-pages) describes for unsupported variants.

## Not checked

- Camera raw files, which none of these programs writes
- ICNS files from another program
- Reducing 16-bit samples to 8 bits
- SVG text, filters and gradients
- Layered PSD files from Photoshop
- Systems other than Linux

`scripts/verify-small-rasters.py` covers TGA, PNM and QOI output in more depth.

## Run the check

```sh
apt-get install -y imagemagick librsvg2-bin poppler-utils
pip install numpy pillow
cargo build -p iqleb-cli --locked
python3 -I scripts/corpus/check-images.py target/debug/iqleb < /dev/null
```
