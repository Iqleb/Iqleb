# JPEG, BMP and TIFF

This page describes which JPEG, BMP and TIFF files Iqleb reads, how it chooses their colors, which variants it refuses, and how it writes TIFF. For the formats and routes of the whole family, see [Image formats](../images.md).

## JPEG decode tolerance

JPEG files and JPEG-compressed TIFF pages are decoded by the JPEG decoder of the `image` crate (`zune-jpeg` 0.5.15 with `image` 0.25.10). Its output is not bit-identical to libjpeg-turbo, the decoder behind Pillow, ImageMagick and most browsers.

| Chroma layout | Difference from libjpeg-turbo on the test images |
|---|---|
| Grayscale | At most 1 level |
| 4:4:4 | At most 3 levels |
| 4:4:0 and 4:1:1 | At most 2 levels |
| 4:2:0 and 4:2:2, interior of the image | A few levels for photographs (3 to 6 levels on a 1000×800 photograph), and possibly more on noise-like chroma, because the chroma upsampling rounds differently |

### Known defect in the last pixel column

In a 4:2:0 or 4:2:2 JPEG whose width is even and not a multiple of 16, the last pixel column can have the wrong color. In a 4:2:0 or 4:2:2 JPEG that is 2, 3 or 4 pixels wide, every column can.

The error is large where the chroma changes sharply at the right edge, such as at a colored border: up to 36 levels on a 24×16 image with a red last column on blue, and up to 46 levels in a scan of widths 2 to 99.

Odd widths (except 3), widths that are multiples of 16, 4:4:4, 4:4:0, 4:1:1 and Grayscale are not affected. In images wider than 4 pixels, no column but the last is affected. JPEG-compressed TIFF pages with subsampled chroma are affected the same way, because they use the same decoder.

#### Cause

The decoder lays the chroma samples out in whole 8×8 blocks and applies the libjpeg "fancy" triangle filter across the padding that fills the last block. libjpeg-turbo replicates the last real chroma sample at the image edge instead. The last column therefore blends in the padding, which an encoder fills from the image's last column rather than from the averaged chroma sample.

Widths that are multiples of 16 have no padding, and odd widths take their last column from the sample on its left.

Iqleb's code cannot correct this: the decoder offers no option for the edge rule and gives no access to the chroma samples. `zune-jpeg` 0.5.16-rc2 shows the same values, so the fix needs a decoder change upstream or a replacement decoder.

#### Verification does not detect it

`--verify` cannot flag the deviation. A JPEG converted to PNG, BMP, TIFF or WebP is verified `sample-exact` against the pixels that Iqleb's own decoder produced, not against libjpeg, so a decoder deviation is on both sides of the comparison. Only JPEG or GIF output, or a route where the target rewrites the layout, is `structural`. See [Verification levels](encoding-and-color.md#verification-levels---verify).

### Implementation and tests: JPEG decode tolerance

The ignored regression tests `subsampled_jpeg_last_column_matches_libjpeg` and `jpeg_ycbcr_pages_with_subsampled_chroma_decode_the_last_column_like_libjpeg` record the expected libjpeg colors. They are to be enabled once the decoder is fixed.

## JPEG variants Iqleb reads

Iqleb reads a JPEG whose frame header is `SOF0` (baseline), `SOF1` (extended sequential) or `SOF2` (progressive), all Huffman-coded, within the limits in this section and in [Multi-scan sequential JPEG](#multi-scan-sequential-jpeg).

These variants are refused as unsupported, not as invalid files:

| Variant | Name in the message | Refused by |
|---|---|---|
| First frame marker `SOF3` | `lossless (SOF3)` | `inspect`, every conversion that decodes pixels, and `--to pdf` of a file the PDF route cannot embed unchanged |
| First frame marker `SOF5` to `SOF7` | `differential (SOF5)` | As for `SOF3` |
| First frame marker `SOF9` to `SOF11` or `SOF13` to `SOF15` | `arithmetic-coded (SOF9)` | As for `SOF3` |
| `SOF0` to `SOF2` with a horizontal sampling factor of 3 | `sampling factor 3 (SOF0)` | `inspect` and every conversion |
| `SOF1` or `SOF2` with 12-bit precision | `12-bit precision (SOF1)` | `inspect` and every conversion |
| `SOF0` to `SOF2` where a component after the first has a larger horizontal sampling factor than the first | `chroma sampled finer than luma across the image (SOF0)` | Every conversion that decodes pixels |

The number in the name is that of the file's own marker. The message has no final period:

```
Failed while reading 'photo.jpg': it is a JPEG variant Iqleb can't read (arithmetic-coded (SOF9)); re-save it as a baseline or progressive Huffman JPEG
```

The error kind is `read-failed` with the detail tag `jpeg-variant-unsupported` and a `variant` field naming the marker. The check reads only the marker segments before the first `SOS`, so it costs a few hundred bytes and decodes no pixels.

A truncated file whose frame marker never appears, and a corrupt file with a `SOF0` to `SOF2` marker, keep the `isn't valid` wording.

### Sampling factors

The decoder rejects a horizontal sampling factor of 3 as invalid, so Iqleb names the variant before any pixel is decoded. A vertical factor of 3 decodes correctly and converts.

Files such as `1x1,2x1,2x1`, `1x1,1x1,2x2` or `1x2,2x2,2x2` sample a later component at a larger horizontal factor than the first. The decoder returns wrong colors for them, up to 200 levels off, without an error, so every conversion that decodes pixels refuses them. Two routes still accept such a file:

- `inspect`, which decodes the image but reports only its size and color type, and skips this check.
- The PDF route, when it embeds the file unchanged, which it does only for 8-bit files. See [Embedding a color JPEG in a PDF](#embedding-a-color-jpeg-in-a-pdf).

Layouts that are finer only vertically, such as `1x1,1x2,1x2`, and every layout whose first component has the largest horizontal factor convert.

### JPEG-compressed TIFF pages

A JPEG-compressed TIFF page has its own check, which looks at the first frame marker of each strip or tile. It refuses [differential and arithmetic-coded frames](#differential-and-arithmetic-coded-jpeg) and the two refused [sampling factors](#sampling-factors) as a TIFF variant, and [lossless JPEG](#lossless-jpeg) pages are read. `inspect` gives the same refusal. This check does not test 12-bit precision:

| Strip or tile | Result |
|---|---|
| A horizontal sampling factor of 3 | Refused as a TIFF variant Iqleb can't read (`sampling factor 3 in its JPEG data is unsupported`) |
| 12-bit precision, in a page whose `BitsPerSample` is 12 | Refused as a TIFF variant Iqleb can't read |
| 12-bit precision, in a page with any other `BitsPerSample` | Refused as damaged (`compressed data is corrupt`) |
| A component after the first with a larger horizontal sampling factor than the first | Refused as a TIFF variant Iqleb can't read (`chroma sampled finer than luma across the image in its JPEG data is unsupported`) |

## JPEG color space

Iqleb chooses the color space of a JPEG in the same order as libjpeg (`jdapimin.c`, `default_decompress_parms`), so the picture equals the one that Pillow, ImageMagick and browsers show, within the [JPEG decode tolerance](#jpeg-decode-tolerance).

The decoder (`zune-jpeg` 0.5.15) lets the component ids and the Adobe transform override a JFIF marker and ignores JFIF entirely. Iqleb therefore reads the markers before the first `SOS` and corrects the result.

### Three components

The first rule that applies decides:

1. A JFIF marker means YCbCr. A file with a JFIF marker and an Adobe transform of 0 is therefore read as YCbCr, as libjpeg does, though either answer is defensible.
2. An Adobe marker with transform 0 means RGB. Any other value means YCbCr, including a value above 2, which the decoder alone would refuse as an unknown Adobe color space.
3. With neither marker, the component ids `R`,`G`,`B` mean RGB. Any other ids, including 1,2,3, mean YCbCr.

When the decoder returns the samples as RGB for a file that libjpeg reads as YCbCr, Iqleb converts them with libjpeg's integer YCbCr to RGB tables.

### Four components

Without an Adobe marker, or with transform 0, the file is CMYK. Any other Adobe value (1, 2 or higher) is YCCK. The JFIF marker and the component ids are not consulted.

An Adobe transform other than 0 and 2 is rewritten to 2 in memory before decoding, because the decoder reads 1 as CMYK and refuses 3 and above.

### Several or odd Adobe markers

Iqleb reads the Adobe markers as libjpeg does (`jdmarker.c`, `examine_app14`, and `jdapimin.c`):

- The last Adobe marker before the first `SOS` that is at least 14 bytes long decides, whatever an earlier one says.
- A marker shorter than 14 bytes is ignored.
- A marker after the first `SOS`, between progressive scans or after the last scan, is ignored. So is a JFIF marker after the first `SOS`.

The decoder would use every marker, refuse an earlier unknown transform and refuse a short marker. Iqleb therefore blanks the identifier of each marker that libjpeg ignores in the in-memory copy it decodes. The file on disk is never changed.

### Embedding a color JPEG in a PDF

With `--to pdf`, an 8-bit Grayscale JPEG is embedded, and [Images to PDF](decoders-and-beta-formats.md#images-to-pdf) says which segments the embedded stream keeps. The component ids and color markers of an 8-bit, 3-component JPEG decide whether it is embedded or its pixels are decoded and re-encoded. "Adobe" in this table is the effective Adobe transform by the rules in [Several or odd Adobe markers](#several-or-odd-adobe-markers).

| Component ids | Markers | In the PDF |
|---|---|---|
| Any | JFIF and Adobe 0 | Decoded and re-encoded |
| `R`,`G`,`B` | No JFIF, and either no Adobe segment or Adobe 0 | Embedded, with the color transform stated as 0 |
| `R`,`G`,`B` | JFIF, or an Adobe transform other than 0 (such as 1, 2, 3 or 255) | Decoded and re-encoded |
| Lowercase `r`,`g`,`b` | No JFIF and no Adobe | Decoded and re-encoded |
| Lowercase `r`,`g`,`b` | JFIF or an Adobe segment, but not JFIF with Adobe 0 | Embedded unchanged |
| Any other, such as 1,2,3, 3,2,1, 0,1,2 or Y,B,R | No markers, JFIF alone, a nonzero Adobe transform including 3 or more, or Adobe 0 without JFIF | Embedded unchanged |

#### Files that libjpeg reads as RGB

For an embedded file with the ids `R`,`G`,`B`, the image dictionary carries `/DecodeParms << /ColorTransform 0 >>`, and the Adobe segments are replaced by one that states transform 0. Both are needed: a viewer lets the Adobe segment override the entry, and a libjpeg-based viewer reads a stream with no Adobe segment from its component ids.

PDFium, poppler (pdftoppm) and pdf.js render such a PDF equal to the PNG conversion. MuPDF does too, because it reads the component ids `R`,`G`,`B` as RGB whatever the Adobe segment, `/ColorTransform` or JFIF marker say.

#### Why the other files are re-encoded

Each re-encoded case is one that libjpeg reads as YCbCr and some viewer reads as RGB:

| File | Viewer result if it were embedded |
|---|---|
| Ids `R`,`G`,`B`, read as YCbCr by libjpeg | MuPDF shows the data up to 232 levels off the PNG, whatever the PDF states |
| Ids 1,2,3, 3,2,1, 0,1,2 or Y,B,R with JFIF and Adobe 0 | MuPDF, pdftoppm and Ghostscript show the data about 75 to 82 levels off the PNG |
| Ids `r`,`g`,`b` with no JFIF and no Adobe marker | MuPDF reads the stream as RGB and shows it 134.9 levels off the PNG |

For the lowercase ids, the rendering of the re-encoded PDF was not measured in MuPDF. A test checks that the PDF carries the pixels of the PNG conversion.

#### Truncated and damaged files

A baseline or progressive JPEG with no end-of-image marker (`FF D9`) is refused before it is embedded, with `'photo.jpg' isn't valid — expected JPEG: the file is truncated or empty`. Embedding it would silently drop the rest of the picture. The marker is found by the same walk of the file's segments that the pixel routes use, and any bytes after it are ignored. Nothing is written, and `--combine` publishes nothing and keeps an existing output.

With any other kind of damage, a color JPEG that the PDF route embeds is embedded without decoding, including a damaged YCbCr JFIF file and a damaged file with the ids `R`,`G`,`B`. A viewer may show it black or wrong (PDFium and MuPDF render some damaged files all black), while the pixel route for PNG, TIFF and WebP output may still convert it.

The effect was measured on 600 single-byte flips and truncations of eight base files, comparing embedding with decoding and re-encoding. The measurement was made without the end-of-image check, which refuses a file that has lost that marker.

- Embedding accepts 29 files that the decoder refuses. Of these, 7 render all black in PDFium and MuPDF.
- Of the 324 files that the decoder converts, 4 render wrongly in the PDF when embedded (black, or 107 levels off), though the PNG conversion succeeds.

#### CMYK and YCCK files

A 4-component file is decoded and its pixels are re-encoded into the PDF. A `DCTDecode` stream with `/ColorSpace /DeviceCMYK` (and `/Decode [1 0 1 0 1 0 1 0]` for the inverted samples that Adobe writes) could embed it unchanged. The viewer would then convert CMYK to RGB with its own tables, and the picture would differ from the PNG conversion, whose conversion is arithmetic.

| Viewer | Largest difference per channel, on four CMYK photographs | Mean difference |
|---|---|---|
| PDFium | 36 to 58 levels | 6 to 27 levels |
| pdftoppm | 58 to 201 levels | 10 to 29 levels |

A picture that differs from the PNG is not an embed that keeps the pixels, so Iqleb does not embed CMYK streams.

### Limitation for JPEG-compressed TIFF pages

The rules for three and four components and for the Adobe markers do not cover JPEG-compressed TIFF pages. Their color space is chosen inside the `tiff` crate (0.11.3), which hands each strip's bytes to `zune-jpeg`, keeps the color space that the strip's own markers give and asks for no conversion. The samples therefore come back as they are stored. [Lossless JPEG pages](#lossless-jpeg) are the exception, because Iqleb decodes them itself.

Iqleb then goes by the page's photometric tag. It converts a YCbCr page to RGB with the tags that [YCbCr pages](#ycbcr-pages) describes, and keeps the samples of an RGB page as they are. When the markers of a strip and the photometric tag disagree, the tag decides.

The reference for these pages is libtiff, which takes the color space from the page's photometric tag (`YCbCr` and `RGB`, with `JPEGColorMode`) and not from the JPEG markers. libjpeg's order is therefore not the right reference for them either.

The markers can still make a page fail. Iqleb does not correct the Adobe markers of a strip as it does for a JPEG file, so a page is refused as damaged (`compressed data is corrupt`) in these cases, although the file itself can be valid:

- A strip has an Adobe marker that is too short or has a transform above 2.
- A 3-component strip whose component ids are not `R`,`G`,`B` has an Adobe marker with transform 0 or 2. With transform 1, or without an Adobe marker, such a strip converts.

The `tiff` crate offers no hook between reading a strip and decoding it, and Iqleb cannot rewrite the strips first, because the file is read through the crate's own seekable reader. Correcting the markers would need one of these, and Iqleb does neither:

- A rewritten copy of the whole TIFF, with every strip and tile offset, byte count and `JPEGTables` entry moved.
- A patched `tiff` dependency.

### Implementation and tests: JPEG color space

The color rules for JPEG files are in the `iqleb-image` crate. `cli/tests/image_to_pdf/truncated_jpeg.rs` covers the refusal of truncated JPEG files on the PDF route.

## Multi-scan sequential JPEG

A sequential (baseline or extended) JPEG can store its components in several scans, one `SOS` per component or `[Y+Cb][Cr]`, instead of one interleaved scan. libjpeg, ImageMagick, Pillow and Chromium read such files. The JPEG decoder of the `image` crate (`zune-jpeg` 0.5.15) places their blocks in the wrong order and returns a different picture without an error, and `--verify` could not detect that, because it compares only with Iqleb's own decode. Iqleb therefore refuses them.

### What is refused

A JPEG whose frame is `SOF0` or `SOF1` and whose first `SOS` scan lists fewer components than the frame is refused before its pixels are decoded, and nothing is written:

`'photo.jpg' isn't valid — expected JPEG: a multi-scan sequential JPEG is not supported`

The refusal covers:

- Every conversion that decodes pixels: PNG, JPEG, WebP, TIFF, BMP and GIF output.
- `inspect`, which decodes the image to report its color type.
- JPEG data read from memory.
- Every JPEG-compressed TIFF page. The refusal names the page: `page 1 uses a TIFF variant Iqleb can't read (a multi-scan sequential JPEG is not supported)`, and `--page all` reports it for that page.

To convert such a file, re-save it as a single-scan or progressive JPEG, for example with `jpegtran -optimize` or `jpegtran -progressive`.

### What still works

- Single-scan JPEGs, progressive JPEGs (`SOF2`) and a sequential JPEG whose first scan holds every component convert, even when the file repeats a scan afterward.
- `--to pdf` embeds the compressed image data of an 8-bit, 3-component JPEG unchanged as a `DCTDecode` stream, which PDF viewers read correctly. A file that the PDF route has to decode, by the rules in [Embedding a color JPEG in a PDF](#embedding-a-color-jpeg-in-a-pdf), is refused like any other conversion that decodes pixels, and re-saving it also lets that conversion run.
- The library functions `read_header_from_path` and `read_header_from_memory`, which read only the header (width and height), do not refuse such a file. `inspect` is not such a case, because it decodes the image.

The check reads only the marker segments up to the first `SOS`, so it costs a few hundred bytes per file or TIFF strip.

### Why every such file is refused

Whether the decoder's result is right depends on sampling, layout and size in no rule that Iqleb can state exactly. A sweep covered 192 `jpeglib` files: 4:4:4, 4:2:2, 4:2:0 and 4:1:1, each as one scan per component, `[Y][CbCr]`, `[YCb][Cr]` and `[Y][Cr][Cb]`, at 12 sizes from 8×8 to 200×150.

- 82 files decoded to a wrong picture, including 4:4:4 at 16×16 and 4:2:2 at 16×16, 17×17, 100×100 and 200×150.
- 110 files matched Pillow within 3 levels.

Refusing every file of this kind is the only rule that never converts a wrong picture, at the price of refusing the 110 that decoded correctly. Multi-scan sequential JPEGs are rare; most files are interleaved.

Reading them needs a fix in the decoder dependency. The refusal stays until a decoder that reads them correctly is adopted.

## Reading BMP

Iqleb reads the Windows `BITMAPINFOHEADER` family (40, 52, 56, 108 and 124 bytes) and the 12-byte OS/2 v1 header, with uncompressed, RLE and bitfield pixels.

### Unsupported variants

A valid BMP that uses a variant the decoder Iqleb uses can't read is refused as a BMP variant Iqleb can't read, never as an invalid file, and the error names the variant:

`Failed while reading 'scan.bmp': it is a BMP variant Iqleb can't read (OS/2 v2 header)`

| Variant | Name in the message |
|---|---|
| OS/2 v2 header (64 bytes, or its 16-byte short form) | `OS/2 v2 header` |
| 64 bits per pixel | `64 bits per pixel` |
| `BI_JPEG` compression, where the pixels are an embedded JPEG stream | `JPEG compression` |
| `BI_PNG` compression, where the pixels are an embedded PNG stream | `PNG compression` |

The error kind is `read-failed` with the detail tag `bmp-variant-unsupported` and a `variant` field. `inspect`, `convert` and the desktop preview give the same refusal.

The check reads the header only. A header cut before its last byte, a header size Iqleb doesn't know, and a depth or compression value that no BMP defines keep the `isn't valid` wording.

### Pixel data offset

A BMP is refused as invalid data when its file header says that the pixel data starts inside the headers, or inside a color table that the header declares (`biClrUsed` entries of 4 bytes, for 1- to 8-bit pixels):

`the pixel data starts at byte 54, inside the headers and colour table that end at byte 1062`

Reading from that offset would convert the header or palette bytes into pixels without an error. Other readers do not agree on such files: Pillow reads the pixels after the color table only when the offset is exactly the end of the info header, and ImageMagick refuses an offset inside the header. Because no reader gives the same pixels for every such file, Iqleb refuses them all.

A gap between the color table and the pixel data, and any offset past the end of the tables, still convert from the stated offset.

## Reading TIFF

Each TIFF page is decoded on its own, with its own layout and compression.

### Sample layouts

| Stored layout | Decoded as |
|---|---|
| Bilevel, 2-, 4-, 8- or 16-bit Grayscale | Grayscale. Bilevel, 2-bit and 4-bit pages become 8-bit, with their highest level as white |
| Signed 8-, 16-, 32- or 64-bit, or unsigned 32- or 64-bit integer Grayscale | Grayscale without rescaling, 8-bit for signed 8-bit samples and 16-bit for the others. Values that do not fit are clipped. Unsigned 32- and 64-bit samples convert only as BlackIsZero. See [Integer samples](#integer-samples) |
| 8-bit or 16-bit Grayscale-Alpha | Grayscale-Alpha |
| 16-, 32- or 64-bit floating-point Grayscale | 32-bit floating-point RGB, with the gray value in every channel |
| Palette color with 1-, 2-, 4-, 8- or 16-bit indices | 8-bit RGB, looked up in the page's color map |
| 8-bit or 16-bit RGB or RGBA, 32-bit floating-point RGB or RGBA | As stored |
| 16-bit or 64-bit floating-point RGB or RGBA with interleaved samples | 32-bit floating-point RGB or RGBA, so 64-bit samples keep 24 bits of precision |
| 8-bit or 16-bit CMYK | RGB at the same sample depth |
| 8-bit JPEG-compressed YCbCr | 8-bit RGB. See [YCbCr pages](#ycbcr-pages) |

Extra samples and alpha have their own rules: see [Spare samples](#spare-samples) and [Associated alpha](#associated-alpha).

#### Integer samples

Iqleb does not rescale signed samples or unsigned 32- and 64-bit samples, and it has no signed or deeper integer layout. A value below 0 therefore reads as 0, and a value above 65535 reads as 65535. No note reports the clipping.

#### YCbCr pages

A JPEG-compressed YCbCr page is converted with its `YCbCrCoefficients` and `ReferenceBlackWhite` tags, as TIFF 6.0 section 21 specifies. When they are absent, ITU-R BT.601 and full-range JPEG levels apply.

Both tags are read as RATIONAL (as libtiff, tifffile and libvips write them) or FLOAT. A page whose coefficients or reference levels are unusable (a zero denominator, equal black and white points, a zero green coefficient) is refused as invalid.

#### Extra BitsPerSample values

A page whose `BitsPerSample` lists more values than `SamplesPerPixel` is read with the first `SamplesPerPixel` values, as libtiff does (it warns and trims the tag). Without this, the page would be refused as `inconsistent sizes encountered`.

The count is corrected in the bytes handed to the decoder, never in the file. This applies to files read from a path and to TIFF bytes decoded from memory, which are patched in a copy of the bytes.

### Compression

A page can be uncompressed or use one of these methods:

- LZW
- Deflate
- PackBits
- CCITT Group 4
- JPEG (TIFF compression 7) with Grayscale, RGB or YCbCr samples, and [lossless JPEG](#lossless-jpeg)

#### LZW read-ahead

LZW strips and tiles are read with eight bytes of input beyond their `StripByteCounts` or `TileByteCounts` length: the following file bytes, or `0xFF` past the end of the file.

The `tiff` crate, the TIFF decoder that Iqleb uses, reads a tile row by row. Its LZW reader reports `no lzw end code found` when a row read exhausts the compressed bytes while the LZW decoder still holds pending output. Without the extra bytes, that fails about a fifth of tiles from libtiff, ImageMagick, libvips and tifffile, whatever their content, and tiled LZW grayscale pages would be refused as invalid.

The extra bytes follow the end code, so a complete stream never reads them. A stream cut short still ends in an error or reads at most those eight bytes.

#### Old-style LZW

A page is refused as `page 1 uses a TIFF variant Iqleb can't read (old-style LZW)`, never as an invalid file, when its `Compression` is 5 and its first strip or tile starts with the bytes `0x00` and an odd byte. This is the pre-6.0 little-endian code order that libtiff reads as "old-style LZW codes".

A TIFF 6.0 stream starts with a clear code, whose first byte is `0x80`, so a damaged stream of that kind still reports `invalid code in LZW stream`.

The test is libtiff's own and reads the raw first two bytes, not bytes reversed per `FillOrder`. A new-style stream that omits the leading clear code and begins `00 01` is therefore also refused as old-style LZW. libtiff and Pillow cannot read such a stream either.

#### Old-style JPEG

Old-style JPEG (TIFF compression 6) is refused by name: `page 1 uses a TIFF variant Iqleb can't read (old-style JPEG (compression 6))`. libtiff decodes it with its OJPEG codec and Pillow does not. The `tiff` crate has no such codec, so Iqleb cannot read it.

#### JPEG tables stored outside the strips

A baseline JPEG page (`SOF0`) whose Huffman and quantization tables are held only in the `JPEGTables` tag decodes from a file, in strips and tiles, to the samples of a reference decode. A page whose `JPEGTables` is cut short or does not start with `SOI` is refused as damaged (`compressed data is corrupt`), never as a variant. For bytes in memory, see [Decoding TIFF bytes from memory](#decoding-tiff-bytes-from-memory).

#### Differential and arithmetic-coded JPEG

A JPEG-compressed page with a differential frame (`SOF5` to `SOF7`) is refused by name, not as damaged: `page 1 uses a TIFF variant Iqleb can't read (differential JPEG compression is unsupported)`. An arithmetic-coded frame (`SOF9` to `SOF11`, `SOF13` to `SOF15`) gets the same message with `arithmetic-coded JPEG`. `convert` to every target and `inspect` give this refusal.

### Lossless JPEG

A JPEG-compressed page (compression 7) whose frame header is `SOF3` is lossless JPEG: ITU T.81 process 14, which tifffile writes with `compressionargs={'lossless': True}`. A decoder inside `iqleb-image` reads it, with no added dependency.

Iqleb looks for the frame and color markers up to the first scan, within the declared byte count of the first strip or tile, even when long metadata segments precede the frame.

The decoder reads Huffman-coded Grayscale, RGB, CMYK and palette pages with these features:

- strips or tiles
- interleaved (chunky) samples, or separate planes in strips
- 2- to 16-bit precision
- predictors 1 to 7
- a point transform
- restart intervals
- a `JPEGTables` tag, including Huffman tables held only there, in strips and tiles

#### Sample depth

A precision of 8 or less is stored as 8-bit samples. A larger one is stored as 16-bit samples that hold the decoded value unscaled, as tifffile returns it. A 12-bit page therefore reads as `L16` or `Rgb16` with values from 0 to 4095, and looks dark until its levels are stretched.

#### RGB pages tagged as YCbCr

An RGB page with interleaved samples that tifffile writes by default carries `PhotometricInterpretation` 6 (YCbCr) and `YCbCrSubSampling` 2 by 2, but its frame is three full-size components with no color transform. libjpeg, and so tifffile, returns those samples unchanged as RGB.

Iqleb also reads such a page as RGB when its stream has neither of these:

- a JFIF `APP0` segment of 14 bytes or more
- an Adobe `APP14` segment whose transform byte is not 0

Two kinds of lossless YCbCr page are refused by name as a TIFF variant Iqleb can't read (a YCbCr color type or chroma subsampling):

- a page whose stream declares a transform, which libjpeg refuses to convert losslessly
- a page stored as separate planes, whose planes tifffile returns unconverted

A stream whose own components are subsampled is refused as damaged, whatever the tags say: see [Damaged lossless pages](#damaged-lossless-pages).

#### Damaged lossless pages

These are refused as damaged, never as a variant:

- components that the stream's frame header declares as subsampled
- a scan that does not carry every component
- a frame whose size differs from its strip or tile
- a missing or out-of-range Huffman table, predictor or restart marker
- a stream cut short
- a `JPEGTables` tag that is cut short or does not start with `SOI`

A hostile size is bounded before anything is allocated. The decoded page is charged to the shared [memory budget](limits-and-memory.md#decoder-memory-limit) through the charge helpers, and a stream with fewer bits than samples is refused unread.

### Fill order

A page whose `FillOrder` tag is 2 stores the bits of each strip or tile byte least-significant first. Iqleb reverses the bits of those bytes as it reads them, before decompression or unpacking and for every bit depth. The page converts to the same pixels as its `FillOrder` 1 twin, as with libtiff. JPEG-compressed pages ignore the tag, as in libtiff.

Reversal is streamed over the page's strip or tile byte ranges, so it allocates no extra page copy. The ranges come from `StripOffsets` or `TileOffsets` and their byte counts, and stop at the end of the file.

### Spare samples

A spare sample is a sample beyond the color channels and alpha, such as a depth or mask channel. Iqleb reads the page as plain interleaved samples and drops the spare ones.

The `tiff` crate drops such samples before it undoes the predictor, which it then runs with the full sample count over the shortened row, and it mis-sizes tiled chunks the same way. Reading the page as the crate sees it would scramble the colors of every pixel after the first in each row of an LZW or Deflate page with `Predictor` 2, and of tiled pages. Iqleb therefore reads the page as Grayscale with that many samples per pixel, which keeps the predictor and the tile layout correct. Tiled pages with partial edge tiles are read the same way.

#### Integer RGB pages

This covers an RGB page with `SamplesPerPixel` 4 and `ExtraSamples` 0, or with 5 or more samples, when its samples are 8- or 16-bit unsigned, interleaved and not JPEG-compressed. The color channels are kept, plus the first extra sample when `ExtraSamples` marks it as alpha. The output is RGB, or RGBA when the first extra sample is alpha.

A JPEG-compressed RGB page with one spare sample is not read this way. The `tiff` crate drops the spare sample itself, which keeps the colors of a page in strips, of a page that is one tile wide, and of a page whose width is a multiple of the tile width. Any other tiled page would come out with wrong colors, because the crate mis-sizes its chunks, so it is refused by name (`JPEG-compressed tiles with a spare sample are unsupported when the tiles do not fit the width`). A JPEG-compressed page with interleaved samples and more than four of them is refused.

#### CMYK pages

This covers a CMYK page (`PhotometricInterpretation` 5) with `SamplesPerPixel` 5 or more, `ExtraSamples` 0 and no alpha sample first, when its samples are 8- or 16-bit unsigned, interleaved and not JPEG-compressed. The four CMYK samples are converted to RGB at the same sample depth, with the formula a plain 4-sample CMYK page uses. The page converts to the pixels of the same page stored uncompressed.

A CMYK page whose first extra sample is alpha is not read this way and is refused.

#### Floating-point RGB pages

This covers an interleaved RGB page of 16-, 32- or 64-bit floating-point samples with at least one spare sample, for example a depth or mask channel beside the color, when `ExtraSamples` names every extra sample. The tile layout and the floating-point predictor (`Predictor` 3) see the real sample count. The color channels are kept, plus the first extra sample when `ExtraSamples` marks it as alpha. Every later extra sample is dropped, whatever its value says.

The output is 32-bit floating-point RGB, or RGBA when the first extra sample is alpha. It equals the stored samples, except that [associated alpha](#associated-alpha) becomes straight alpha. 16- and 64-bit samples are converted to 32-bit float, as for floating-point RGB pages without spare samples. If the spare samples were dropped before the predictor was undone, as the `tiff` crate does, every tiled page and every `Predictor` 3 page would be scrambled, and the 16- and 64-bit pages would be refused as invalid.

A floating-point RGB page without spare samples, with or without alpha (`ExtraSamples` 1 or 2), converts as [Sample layouts](#sample-layouts) and [Associated alpha](#associated-alpha) describe.

### Associated alpha

A page whose first `ExtraSamples` value is 1 (associated, or premultiplied, alpha) is converted to straight alpha, so a semi-transparent pixel keeps its color instead of coming out darkened.

- Integer samples: each color channel is multiplied by the largest sample value, divided by the alpha with the remainder dropped, and capped at the largest sample value. A pixel with alpha 0 becomes black.
- Floating-point samples: each color channel is divided by the alpha. A pixel whose alpha is not above 0 becomes black.

The conversion applies to these layouts:

- 8- and 16-bit RGBA, stored as interleaved samples or as separate strip planes (`PlanarConfiguration` 2), with the same pixels from both
- 8- and 16-bit Grayscale-Alpha
- floating-point RGBA stored as interleaved samples
- the interleaved RGB pages with [spare samples](#spare-samples) after the alpha, at every depth that is read

These pages with associated alpha are refused by name (`associated alpha in separate planes with these samples is unsupported`):

- a 32-bit floating-point RGB page stored as separate planes
- an 8- or 16-bit RGB page stored as separate planes with spare samples after the alpha

A page whose first `ExtraSamples` value is 2 (unassociated alpha) is read as straight alpha, with its samples unchanged.

### Missing or empty strips and tiles

#### Sparse tiles and strips

A page with a tile or strip whose offset or byte count is 0 (the GDAL `SPARSE_OK` convention for a chunk that holds only no-data) is refused before any pixels are decoded: `page 1 uses a TIFF variant Iqleb can't read (tile 2 of 4 is sparse, with no data stored)`. The message names the first such tile or strip, 1-based and counted over all planes of a page stored as separate planes.

The outcome is the same for strips and tiles, interleaved samples and separate planes, every compression and bit depth, and for TIFF bytes decoded from memory as for a path.

Offset 0 is the TIFF header, so reading a chunk from there would put the file's own header bytes into the picture with exit code 0. Other readers differ:

- libtiff refuses a zero-byte-count tile (`Invalid tile byte count`) and refuses compressed strips as corrupt, but its memory-mapped path for uncompressed strips reads offset 0 as pixels.
- tifffile reads a sparse chunk as zeros.

Iqleb follows neither the leak nor the zero fill: it does not guess that the writer meant no-data.

#### Missing byte counts

A page that stores its pixels in uncompressed strips but has no `StripByteCounts` tag (single strip or several, any byte order, classic or BigTIFF) is read with derived counts, as libtiff does. They come from `ImageWidth`, `ImageLength`, `BitsPerSample`, `SamplesPerPixel` and `RowsPerStrip`.

- The counts are handed to the decoder as a directory kept in memory beside the file, never as a size read from the file, so nothing larger than the file's own `StripOffsets` array is allocated.
- A strip that runs past the end of the file is reported as `the file is truncated or empty`, like one with byte counts.
- The page's `ImageWidth` and `ImageLength` still pass the [decode-bomb limits](limits-and-memory.md#dimension-limits) first.

A compressed page, a tiled page and a separate-plane page without byte counts are refused as `page 1 uses a TIFF variant Iqleb can't read (its strip or tile byte counts are missing)`, because the size of compressed data cannot be derived.

### Unsupported pages

A page with any layout or compression that Iqleb does not decode is refused as a TIFF variant Iqleb can't read, never as an invalid file. The error names the page and the variant: `Failed while reading 'scan.tif': page 3 uses a TIFF variant Iqleb can't read (compression method Fax3 is unsupported)`.

Refused variants include:

- CCITT Group 3 and Modified Huffman fax compression.
- Zstandard and WebP compression.
- YCbCr without JPEG compression.
- 12-bit Grayscale, except lossless JPEG, because the `tiff` crate cannot unpack its samples.
- Signed 8-, 16-, 32- and 64-bit and unsigned 32- and 64-bit integer samples in anything but one Grayscale channel. A page with no `SampleFormat` tag stores unsigned integers, so 32-bit RGB or RGBA without the tag is refused too and never read as floating point.
- Signed, unsigned 32- or 64-bit integer, or 16-bit floating-point Grayscale stored as WhiteIsZero.
- JPEG-compressed RGB with a spare sample in several tiles across that do not fit the width of the page; see [Integer RGB pages](#integer-rgb-pages).
- Some RGB pages with associated alpha stored as separate planes; see [Associated alpha](#associated-alpha).
- JPEG data with an unsupported sampling factor; see [JPEG-compressed TIFF pages](#jpeg-compressed-tiff-pages).
- 16- and 64-bit floating-point RGB and RGBA stored as separate planes.
- CIE L\*a\*b\*.
- Grayscale-Alpha whose extra sample is not marked as alpha or is stored as a separate plane.
- CMYK stored as separate planes.
- Multi-sample pages that are both tiled and stored as separate planes (`PlanarConfiguration` 2), which the `tiff` crate aborts on: `page 1 uses a TIFF variant Iqleb can't read (tiles stored as separate planes are unsupported)`.

Other striped separate-plane pages, and tiled pages with interleaved samples, convert.

### Page lists and refused pages

Messages count pages from 1, but `--page` counts from 0: the page that a message calls page 3 is `--page 2`. See [Multi-page and animated images](decoders-and-beta-formats.md#multi-page-and-animated-images---page).

Counting pages reads only each page's directory, so a refused page still counts. `--page N` still converts every other page, and `--page all` writes every other page to its own file and reports each refused one.

A PDF is all-or-nothing. Without `--page`, and with `--page all`, it holds every page of the TIFF, so one refused page fails the conversion and no PDF is written. `--page N` puts only that page in the PDF. See [Images to PDF](decoders-and-beta-formats.md#images-to-pdf).

`inspect` and a conversion to any other target without `--page` decode the first page, so they fail only when that page is refused. Whatever follows the first page never decides that: the page chain is read one directory at a time, and a defect after a readable page ends the chain there.

#### Page chain defects

A next-directory offset ends the page list when it is zero, lies at or past the end of the file, or returns to a directory already walked (in a short or a long cycle, including the page's own). Every earlier page counts and converts, and nothing is reported. libtiff, Pillow and ImageMagick read these files the same way.

An offset that lies inside the file but does not lead to a readable directory counts as one more page. Examples are a directory with no entries, an entry table that runs past the end of the file, a directory with no `ImageWidth`, and the middle of pixel data. That page is refused with `page 3 uses a TIFF variant Iqleb can't read (its directory is damaged or unreadable)`. The chain ends there, and the pages after it are not counted. A first page that is damaged is still refused as an invalid file.

A page's own next-directory field is ignored when the page is decoded, so a bad value there cannot fail `--page 0` either.

#### Cost of counting pages

The whole walk reads the file through one open handle and a small read window: 16 KiB at the position being read, plus one at the start of the file for the header that every page directory is read through. Only a page that is decoded opens the file again for its pixel data.

Each directory is still parsed and checked, because the page count, the dimension limit and the refusal of a damaged directory depend on every one of them. With the window, a directory costs memory copies instead of about 40 system calls and one open and close. A 64,000-page file counts in about 0.18 s.

#### Work over all pages

A multi-page TIFF that costs far more to read than it holds is refused as an invalid TIFF (`reading its pages costs far more than the file holds`; details withheld, see SECURITY.md). Where each page has its own output, the pages before the refusal convert and the rest are refused. A PDF is not written.

### Decoding TIFF bytes from memory

The library functions `iqleb_image::decode_from_memory` and `iqleb_image::read_header_from_memory` read TIFF bytes. No conversion hands TIFF bytes to them: slide decks and DOCX output draw or keep only PNG and JPEG pictures.

- Bytes that start with a BigTIFF header (`II+\0` or `MM\0+`) are read as TIFF, as a classic TIFF is. A BigTIFF cut short is refused as a damaged TIFF.
- Unsupported variants are refused by name, as `page 1`.
- Lossless JPEG pages are decoded first and then follow the rules for uncompressed pages. A palette page is therefore refused, as in the table below.
- A JPEG-compressed Grayscale or RGB page without alpha goes to the same decoder as from a path, with or without `JPEGTables`.
- A JPEG-compressed YCbCr page, in strips or tiles and with or without `JPEGTables`, decodes to the same samples as with `decode_from_path`. One with damaged `JPEGTables` is refused as damaged.

Other pages go to the TIFF decoder of the `image` crate without the layouts that Iqleb decodes itself for a path. Some pages that convert from a path are therefore refused from memory:

| Page | Refused as |
|---|---|
| `FillOrder` 2, unless JPEG-compressed | A TIFF variant Iqleb can't read |
| Palette color | A TIFF variant Iqleb can't read |
| Grayscale with 2- or 4-bit, signed, 32- or 64-bit integer or floating-point samples, and Grayscale-Alpha | A TIFF variant Iqleb can't read |
| 16- or 64-bit floating-point RGB or RGBA | A TIFF variant Iqleb can't read |
| Uncompressed strips with [no byte counts](#missing-byte-counts) | A damaged TIFF |
| Some tiled LZW pages, because the eight extra bytes of [LZW read-ahead](#lzw-read-ahead) are not supplied | A damaged TIFF |

The rules in [Spare samples](#spare-samples) and [Associated alpha](#associated-alpha) are not applied to bytes in memory either, except that a page they refuse by name is refused from memory too. The `tiff` crate drops the spare samples itself, and associated alpha is not converted to straight alpha.

### Implementation and tests: reading TIFF

Pixel equality of lossless JPEG pages with tifffile 2026.10.15 and imagecodecs 2026.10.10 is checked on files they wrote, in `iqleb-image/tests/support/tifffile_lossless_jpeg/`:

- A 734-byte Grayscale file.
- 14 files made by `generate.py` in that folder. Among them are Grayscale in strips, big-endian and BigTIFF layouts, 12- and 16-bit Grayscale, every predictor, chunky, tiled, planar and 12-bit RGB, and a second page.

## Writing TIFF

Iqleb writes one uncompressed page.

The page's directory has no `Predictor` tag (317). The tag is defined only for LZW, Deflate and Zstandard data, so libtiff warns `Unknown field with tag 317` on a directory that stores it beside `Compression` 1, and `identify -regard-warnings` fails on it.

The `tiff` crate stores the tag for every page it writes and has no way to omit it. Iqleb therefore writes the directory itself with the crate's low-level directory encoder, using the crate's strip layout and tags without the predictor.
