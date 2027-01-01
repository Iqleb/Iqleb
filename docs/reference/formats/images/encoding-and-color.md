# Image encoding, lossless modes, color profiles and metadata

This page describes how Iqleb reads and writes the small raster and icon formats, and how every image conversion treats sample depth, transparency, color, color profiles, EXIF data, resolution and orientation. It also covers the image options: lossless mode, verification, JPEG quality and size, and PNG presets. It is part of the [image formats reference](../images.md).

## TGA, PNM and QOI

TGA, PNM and QOI are small raster formats, read and written through the same pipeline as the other image formats. They hold one frame and carry no color profile and no resolution. Iqleb reads nothing from such a file but its pixels.

As for every format, a same-format conversion such as `image.qoi --to qoi` needs an explicit destination; see [Converting an image to its own format](../images.md#converting-an-image-to-its-own-format).

### Reading TGA

Iqleb reads these TGA images, uncompressed or run-length encoded:

- True color with 24 or 32 bits, grayscale and color-mapped images.
- Either origin, chosen by the top or bottom bit of the descriptor.
- An alpha channel, when the file stores one.

A run-length packet that runs past the last pixel is clipped to the image, as other readers do. Data that ends inside a packet is refused as truncated.

The extension `.tga` selects the decoder. Decoding from memory (standard input) also recognizes a TGA 2.0 footer (`TRUEVISION-XFILE.`). Every TGA that Iqleb writes ends with this footer, so its own output round-trips from standard input.

### Writing TGA

TGA output is run-length encoded, as 8-bit Grayscale, RGB or RGBA.

- No run-length packet crosses the end of a row, as the TGA 2.0 specification asks. Pillow refuses a file where a repeated run does.
- Grayscale-Alpha is written as RGBA, because other readers (ffmpeg, ImageMagick) read a 16-bit grayscale-with-alpha TGA as 5-5-5 color.

### Reading PNM

Iqleb reads P1 to P6 (ASCII and binary bitmap, graymap and pixmap) and PAM (P7), with 8-bit and 16-bit samples. The PAM tuple types are `BLACKANDWHITE`, `GRAYSCALE`, `RGB` and their `_ALPHA` forms.

The variant is read from the magic number. `.pnm` and `.pam` therefore need no particular content, and `.pbm`, `.pgm` and `.ppm` hold whichever variant they hold.

ASCII variants can be very large text. A P1, P2 or P3 file of more than 256 MiB is refused with the `needs more memory` message before it is read, and the message advises re-saving it as binary (P4, P5 or P6). The [limits of the three formats](#limits-of-tga-pnm-and-qoi) apply to everything else.

### Writing PNM

PNM output is always binary. The layout chooses the variant:

| Layout | Variant |
|---|---|
| Grayscale | P5 |
| RGB | P6 |
| With alpha | PAM (P7), `GRAYSCALE_ALPHA` or `RGB_ALPHA` |

The maximum value is 255 for 8-bit samples and 65,535 for 16-bit samples, which are big-endian as the format requires.

`--to pnm` names the file after the variant it will hold, read from the input header before any pixel is decoded:

| Source | Default extension |
|---|---|
| Grayscale | `.pgm` |
| RGB, including 32-bit float RGB, which is written as 16-bit | `.ppm` |
| With alpha | `.pam` |
| A header that cannot be read | `.pnm`; the conversion then fails with its own message |

The command line, the desktop app and the shell integrations all use this default name.

With `--page all` on the command line, the names depend on the source:

- Every frame of an animated GIF, PNG or WebP is named `.pam` (`an-1.pam`), because each frame is decoded with alpha whatever the header says.
- The pages of a multi-page TIFF, ICO or ICNS keep `.pnm`, because each page can have its own layout.
- A GIF, PNG or WebP with one picture also keeps `.pnm`.

`-o` accepts `.pnm`, `.pgm`, `.ppm` and `.pam` and uses the name as given. The magic number, not the extension, says which variant the file is.

### Reading QOI

Iqleb reads QOI with RGB (3 channels) and RGBA (4 channels). Both recorded color spaces, sRGB with linear alpha and all linear, are accepted as written and no pixel is converted. Any other value in the color space field is refused.

A run that is longer than the remaining pixels stops at the last pixel.

### Writing QOI

QOI output is 8-bit RGB or RGBA, with the sRGB color space recorded. The file holds the end marker of seven 0 bytes and a 1 byte, and no other chunk.

### Limits of TGA, PNM and QOI

The declared dimensions are read from the header and held to the 32,768 px [input limit](limits-and-memory.md#dimension-limits) and the [memory limit](limits-and-memory.md#decoder-memory-limit) before any pixel is allocated, as in every other reader. A header that declares more than the limits is refused with the same messages as a PNG or BMP.

Each of the three formats is charged its decoded size (width × height × bytes per pixel) against the decoder limit.

### Verifying TGA, PNM and QOI

`--verify` is `sample-exact` wherever the target keeps the decoded layout and `structural` otherwise; see [Verification levels](#verification-levels---verify).

### Implementation and tests: TGA, PNM and QOI

- The QOI decoder and encoder are Iqleb's own. The dimensions of a QOI come from Iqleb's own check of its 14-byte header, and those of a TGA or PNM from the header read of the `image` decoder.
- `scripts/verify-small-rasters.py` converts PNG sources of every layout and depth to TGA, PNM and QOI with the built command line. It reads every output back with Pillow, ImageMagick and ffmpeg and compares every sample. These readers are for development only; none of them is a dependency.
- `tga_decode`, `pnm_decode` and `qoi_decode` in `core/fuzz` drive each decoder through a conversion to PNG; see the [fuzz README](../../../../core/fuzz/README.md).

## ICO and ICNS

Windows icons (`.ico`) and macOS icons (`.icns`) are containers of several pictures. Iqleb reads every picture and writes the pictures it is given. It never resizes them, because resizing is an edit.

### Reading icons

Every embedded picture is one frame, in the order the file stores them, so the rules for [animations and pages](decoders-and-beta-formats.md#multi-page-and-animated-images---page) apply:

- A conversion keeps the first picture and notes how many there are. When Iqleb cannot read that picture, the conversion fails with a message that says so; it does not move on to the next one. Choose another with `--page N`.
- `--page N`, counted from 0, picks one picture.
- `--page all` writes one numbered file per picture (`app-1.png`, `app-2.png`, and so on). An unreadable picture is reported on its own and the others are still written.
- `inspect` lists the number of frames and describes the first.

#### ICO entries

| Entry | How it is read |
|---|---|
| PNG | As the PNG it is, with its depth and alpha |
| Uncompressed bitmap with 1, 4, 8, 24 or 32 bits per pixel, the form Windows itself writes | With its color table and its AND mask |
| Bitmap with other compression or 16 bits per pixel | Refused by name, as an unsupported BMP variant |

The transparency of a bitmap entry depends on its bit depth:

- A 32-bit entry with a non-empty alpha channel keeps that alpha and ignores the mask.
- A 32-bit entry whose alpha channel is entirely 0, and an entry of every other bit depth, take their transparency from the mask.

The monochrome AND mask is only ever read, never written. Cursor files (`.cur`) and animated cursors (`.ani`) are not read.

#### ICNS entries

| Entry | How it is read |
|---|---|
| Modern entry that holds a PNG, with the standard sizes 16, 32, 64, 128, 256, 512 and 1024 px | Read, including the high-resolution types `ic11` to `ic14`, which hold a PNG of twice their nominal size |
| Older 24-bit forms `is32`, `il32`, `ih32` and `it32`, with run-length color planes | Read, with the transparency masks `s8mk`, `l8mk`, `h8mk` and `t8mk` |
| Picture stored as JPEG 2000 or as ARGB (`ic04`, `ic05`) | Not read, but counted as a frame. Converting that frame fails with a message that names the entry |
| Legacy 1-, 4- and 8-bit pictures, which need the classic Mac palette | Not read; ignored |

A file that holds no picture Iqleb reads is refused.

### Writing icons

| Target | Entries | Allowed sizes |
|---|---|---|
| ICO | One PNG-compressed entry per image | Up to 256 px wide and 256 px tall, not necessarily square |
| ICNS | One PNG entry per image | Square, exactly 16, 32, 64, 128, 256, 512 or 1024 px |

Alpha is kept, and the bit depth follows the source.

An ICNS entry is stored under the 1× type for its size: `icp4`, `icp5`, `icp6`, `ic07`, `ic08`, `ic09` or `ic10`. The high-resolution types are read but not written.

### Size rule

A source whose size the container does not allow is refused before it is decoded, and nothing is written. The message names the sizes:

```
'logo.png' isn't valid — expected an image of a size ICNS can hold: 16×16, 32×32, 64×64, 128×128, 256×256, 512×512 and 1024×1024 px: it is 300×300 px, and Iqleb doesn't resize
```

A Photoshop composite follows the same rule, as a [beta](../../beta-routes.md#psd-to-ico) route. The menu marks `(beta)` per input extension, so the entries for other pictures stay unmarked.

### Where ICO and ICNS are offered

The desktop app reads a picture's size from its header, without reading pixels, and drops ICO, ICNS or both from that picture's target list when the size rule refuses it. A 300 px picture is offered neither, a 256 px picture both, and a 512 px picture ICNS only.

A one-line reason appears under the format list:

```
ICO isn’t offered: logo.png is 300 × 300 px, and ICO holds only 1 to 256 px wide and 1 to 256 px tall. Iqleb doesn’t resize.
```

For a selection of several pictures, ICO or ICNS is offered only when every picture satisfies the rule, and the reason names the first picture that does not. A picture whose size cannot be read keeps both targets, and the conversion refuses it if needed.

Some surfaces see only the extension and cannot read a size before the menu opens: `iqleb formats`, the registry, the Windows Explorer menu and the Linux file-manager scripts. They list ICO and ICNS for every picture. The size is checked when the conversion runs, and the [size rule](#size-rule) refusal names the allowed sizes and writes nothing.

### Combining pictures into one icon

`--combine` puts every image into one icon:

```sh
iqleb convert a.png b.png c.png --combine -o set.ico
```

The same works with `-o set.icns`.

- The pictures are stored smallest first, whatever order they are given in, and each is checked against the size rule.
- Two images of one size are refused, because an icon holds one picture per size.
- An icon holds at most 1,024 pictures.
- `--page` selects or fans in frames as it does for a PDF.
- The color profile is dropped, with the [usual note](#color-profiles).
- Nothing is written when any image is refused.

`--combine` into an icon is a command-line feature; the desktop app has no such action.

### Icon limits

These are refused before the pixels are allocated:

- A file over 256 MiB.
- A picture over 64 MiB.
- An entry count over 1,024.
- A picture whose declared dimensions exceed the input [dimension](limits-and-memory.md#dimension-limits) and [memory](limits-and-memory.md#decoder-memory-limit) limits.

A container whose declared length passes the end of the file is reported as truncated. An entry that lies outside the file is refused as damaged, with a message that names the entry. A canceled conversion stops between pictures.

### Verifying icons

`--verify` is `sample-exact` for an ICO or ICNS of a single image whose layout the icon keeps; see [Verification levels](#verification-levels---verify), which also says what `--combine --verify` does.

### Implementation and tests: ICO and ICNS

- The desktop app's list of targets per extension comes from `src/formats.generated.ts`, which is one of the surfaces that see only the extension.
- The `iqleb-image` library words the size refusal itself as `ICNS files hold only 16×16, 32×32, 64×64, 128×128, 256×256, 512×512 and 1024×1024 px; the image is 300×300 px. Iqleb doesn't resize, so use an image that already has one of those sizes.`
- `ico_decode` and `icns_decode` in `core/fuzz` drive each reader through a conversion to PNG; see the [fuzz README](../../../../core/fuzz/README.md).

## Lossless mode and sample depth preservation

`--lossless` requires an exact, bit-faithful reproduction of the decoded pixel samples. JPEG and GIF have no lossless mode and refuse `--lossless` outright.

The other formats accept these sample depths and layouts:

| Format | Supported sample depths and layouts | Refused under `--lossless` |
|---|---|---|
| PNG | 8-bit and 16-bit: Grayscale, Grayscale-Alpha, RGB, RGBA | 32-bit float samples |
| TIFF | 8-bit and 16-bit: Grayscale, RGB, RGBA; 32-bit float: RGB, RGBA | Grayscale-Alpha |
| BMP | 8-bit: Grayscale, RGB, RGBA | Grayscale-Alpha; 16-bit and 32-bit float samples |
| WebP | 8-bit: Grayscale, Grayscale-Alpha, RGB, RGBA (stored by expansion to RGBA) | 16-bit and 32-bit float samples |
| TGA | 8-bit: Grayscale, RGB, RGBA | Grayscale-Alpha; 16-bit and 32-bit float samples |
| PNM | 8-bit and 16-bit: Grayscale, Grayscale-Alpha, RGB, RGBA | 32-bit float samples |
| QOI | 8-bit: RGB, RGBA | Grayscale and Grayscale-Alpha; 16-bit and 32-bit float samples |
| ICO, ICNS | 8-bit and 16-bit: Grayscale, Grayscale-Alpha, RGB, RGBA (stored as PNG entries) | 32-bit float samples |

With `--lossless`, a conversion that would force a reduction in bit depth, such as a 16-bit PNG to BMP or WebP, is refused before any existing output file is touched.

One input is refused for every target, whatever the table says: a 16-bit animated PNG, because Iqleb reads its samples at 8 bits. See [16-bit APNG](decoders-and-beta-formats.md#16-bit-apng). In the table of [Conversions without `--lossless`](#conversions-without---lossless) such a file counts as 8-bit.

## Conversions without `--lossless`

A decoded image is Grayscale, Grayscale-Alpha, RGB or RGBA with 8-bit or 16-bit samples, or RGB or RGBA with 32-bit floating-point samples. Without `--lossless`, every one of them converts to every image target, within the [size rule](#size-rule) of the icon formats and the [16,383 px limit](limits-and-memory.md#webp-output) on each side of WebP output. When the target can't store the decoded layout, the pixels are converted to the closest layout it can store.

No note says that the sample depth was reduced or that an image was quantized for GIF. Use `--lossless` to refuse such a conversion, or `--verify` to learn which [verification level](#verification-levels---verify) the output reaches. [Notes and `--fail-on-loss`](#notes-and---fail-on-loss) lists the losses that are reported.

| Target | Stored layout |
|---|---|
| PNG | As decoded for 8-bit and 16-bit samples. Floating-point RGB and RGBA become 16-bit. |
| TIFF | As decoded, except Grayscale-Alpha, which becomes RGBA at the same sample depth so its transparency is kept. |
| BMP | 8-bit Grayscale, RGB or RGBA. Grayscale-Alpha becomes 8-bit RGBA so its transparency is kept. |
| WebP | 8-bit RGBA. |
| JPEG | 8-bit RGB, flattened onto white as described in [Transparency in JPEG output](#transparency-in-jpeg-output). |
| TGA | 8-bit Grayscale, RGB or RGBA. Grayscale-Alpha becomes 8-bit RGBA, and 16-bit and floating-point layouts become 8-bit at the same channel count. |
| PNM | As decoded for 8-bit and 16-bit samples, with the variant chosen by the layout (see [Writing PNM](#writing-pnm)). Floating-point RGB and RGBA become 16-bit. |
| QOI | 8-bit RGB, or 8-bit RGBA when the layout has alpha. Grayscale becomes RGB, Grayscale-Alpha becomes RGBA, and 16-bit and floating-point layouts become 8-bit. |
| ICO, ICNS | As PNG, because each entry is a PNG: as decoded for 8-bit and 16-bit samples, and floating-point RGB and RGBA become 16-bit. The image must also have a size the icon allows; see [ICO and ICNS](#ico-and-icns). |
| GIF | A palette of up to 256 8-bit RGB colors, so Grayscale becomes gray palette entries. An image with more colors is quantized by [median cut](#quantization-in-gif-output). Only pixels whose alpha is 0 once reduced to 8 bits stay transparent, and every other pixel becomes opaque: a partially transparent pixel is first blended over white. See [Transparency in GIF output](#transparency-in-gif-output). |

### Floating-point samples

Floating-point samples are clamped to 0.0–1.0 when they are reduced. Infinity clamps to 1 and negative infinity to 0. A NaN sample (a no-data pixel) becomes 0, so it comes out black in every target but TIFF. No note is printed for NaN samples.

TIFF output keeps floating-point samples, NaN included, as stored.

### Alignment in TIFF output

TIFF output starts every directory and every out-of-line tag value on an even byte offset, as TIFF 6.0 requires. To do so, it writes one zero pad byte after an odd-sized strip or ICC profile. The pad is not counted in `StripByteCounts`.

### Implementation and tests: conversions without `--lossless`

A note for NaN samples would need its own `NoteKind`, which is part of the IPC contract with the desktop app (`src/ipc.generated.ts`), and a text in every interface language.

## Notes and `--fail-on-loss`

The command line prints a note on standard error as a `note:` line, or lists it in the result's `notes` with `--json`. The desktop app shows it with the finished conversion.

[`--fail-on-loss`](../../cli.md#fidelity-policy---fail-on-loss) refuses a conversion that has a note counted as a loss, and writes nothing. These are the notes that this page describes:

| Note | `kind` | Loss |
|---|---|---|
| [Transparency flattened in JPEG](#flattening-note-in-jpeg-output) or [GIF](#flattening-note-in-gif-output) | `transparencyFlattened` | Yes |
| [Color profile dropped](#which-outputs-keep-a-profile), or a [PNG color tag](#tags-that-change-how-colors-are-read) dropped | `colorProfileDropped` | Yes |
| [EXIF data not carried](#the-note-about-exif-data) | `cameraDataNotCarried` | No |
| [First picture of several converted](decoders-and-beta-formats.md#multi-page-and-animated-images---page) | `frameChosen` | No |

These changes give no note, so `--fail-on-loss` does not refuse them: a reduced sample depth, colors quantized for GIF, NaN samples written as 0, an unusable profile ignored on input and a resolution that is not carried. SVG, Photoshop, camera RAW and damaged GIF inputs have notes of their own. [Conversion notes](../../notes.md) lists every kind.

## Verification levels (`--verify`)

`--verify` decodes the staged output before it replaces anything, within the same decode limits as an input, and reports one of two levels. See [Output verification](../../cli.md#output-verification---verify) for the flags and the JSON field.

| Level | Routes | What is compared |
|---|---|---|
| `sample-exact` | PNG, BMP, TIFF, WebP, TGA, PNM, QOI, ICO and ICNS, when the format stores the decoded layout as it is. These are the layouts that the table in [Lossless mode and sample depth preservation](#lossless-mode-and-sample-depth-preservation) lists as supported. | Dimensions, then every sample of every channel including alpha, widened to a common depth, and a color profile the format keeps. The selected frame is compared after EXIF orientation. |
| `structural` | JPEG and GIF, and any other route where the target rewrites the layout as listed in [Conversions without `--lossless`](#conversions-without---lossless), such as 16-bit input to WebP or Grayscale-Alpha to TIFF. Also every route from a [16-bit animated PNG](decoders-and-beta-formats.md#16-bit-apng). | That the output decodes at the converted image's dimensions. This does not prove the pixels are unchanged, and no perceptual threshold is applied. |

A frame fan-out with `--page all` verifies each frame against its own source frame.

PDF output has no verification level: `--to pdf --verify` is refused before anything is converted. `--combine --verify` is also refused before anything is converted, for a PDF and for a combined icon.

## Transparency in JPEG output

JPEG has no alpha channel, so an image with transparency is flattened onto a white background before it is encoded as JPEG. The background is always white; there is no option to choose another color.

Each 8-bit sRGB channel is blended over white by the pixel's alpha, rounded to the nearest value:

```
(color × alpha + 255 × (255 − alpha)) / 255
```

Fully transparent pixels become white. Semi-transparent pixels are blended rather than thresholded: black at alpha 128 becomes gray 127.

### Which images are flattened

RGBA and Grayscale-Alpha images are flattened, and so are palette PNGs whose `tRNS` chunk marks entries transparent. 16-bit and floating-point alpha is reduced to 8 bits before blending.

An image without an alpha channel, or whose alpha is fully opaque everywhere, encodes exactly as it would without flattening and gets no note.

Only JPEG output is flattened in full. GIF output is partly flattened, as described in [Transparency in GIF output](#transparency-in-gif-output). [Conversions without `--lossless`](#conversions-without---lossless) lists how much transparency each other format keeps.

### Flattening note in JPEG output

When any pixel is less than fully opaque, the conversion adds this note:

```
Flattened transparency onto a white background — JPEG can't store transparent pixels.
```

It is a loss; see [Notes and `--fail-on-loss`](#notes-and---fail-on-loss).

## Color tables in GIF output

Iqleb writes a GIF as one frame, with its palette in that frame's local color table and no global color table.

The underlying encoder otherwise adds a two-entry, all-black global table. Pillow prefers that table over the local one for a 256-level grayscale image, so `convert("RGB")` would return an all-black picture. Iqleb removes the table from the output header, so Pillow, ImageMagick and ffmpeg decode the same pixels.

## Quantization in GIF output

An image with at most 256 colors is written with its exact colors as the palette, sorted by red, green, blue. The limit is 255 colors when the image has transparent pixels, because the transparent entry takes one slot.

An image with more colors is quantized by median cut:

1. Iqleb builds a histogram of the top 5 bits of each 8-bit sample (32 levels per channel).
2. The box holding the most pixels is split at its median pixel along its widest channel, until there are 256 boxes (255 with transparent pixels).
3. Each pixel takes the entry of its box, and an entry is the rounded mean of the pixels it serves.

When the image uses fewer histogram buckets than the palette has entries, as a gray ramp does, the cut starts with one box per bucket and then splits boxes by their exact colors. The palette is still filled, and no entry serves colors from two buckets.

There is no dithering, and the same image always gives the same bytes.

### Color error

There is no bound on the error in general. An image whose colors fall into at most as many buckets as there are entries is written within 7 levels per channel. A smooth gradient with more than 256 steps shows bands; PNG keeps its exact colors.

The measurements compare Iqleb's median cut with the quantizers of ImageMagick and Pillow, and with NeuQuant, the neural-network quantizer that the `gif` crate applies to an image with more than 256 colors. Iqleb does not use NeuQuant.

Measured absolute error for a 500 × 500 two-axis RGB gradient, in levels per channel:

| Quantizer | Mean | Maximum |
|---|---:|---:|
| Iqleb (median cut) | 4.1 | 22 |
| ImageMagick `-colors 256 -dither None` | 4.4 | 39 |
| NeuQuant | 18.9 | 113 |

NeuQuant also left large flat regions in the gradient.

Across 167 photographs, gradients and repository images with more than 256 colors, the mean absolute error is 6.6 levels per channel, against 6.5 from ImageMagick and 7.0 from Pillow median cut. The error of every image is at most twice ImageMagick's.

Measured time to write a 40-megapixel image:

| Image | Median cut | NeuQuant |
|---|---:|---:|
| Photograph | 2.2 s | 50 s |
| Gradient | 1.1 s | 65 s |

## Transparency in GIF output

GIF stores each pixel as either fully transparent or fully opaque, with one transparent palette entry, so only the semi-transparent pixels of an image are flattened:

| 8-bit alpha | Output |
|---|---|
| 0 | Stays transparent |
| 1 to 254 | Blended over white with the same rule as [JPEG output](#transparency-in-jpeg-output), then written opaque |
| 255 | Keeps its color |

A soft shadow of black at alpha 90 becomes gray 165, and black at alpha 1 becomes near-white 254, instead of solid black.

The sources of alpha are the same as for JPEG output, including Grayscale-Alpha, palette PNGs with a `tRNS` chunk, and 16-bit or floating-point alpha reduced to 8 bits before blending.

### Reserved transparent entry

Exactly the pixels whose alpha is 0 are transparent in the output, however many colors the image has. When an image with transparent pixels is [quantized](#quantization-in-gif-output), the 256th palette entry is used only by the alpha-0 pixels, so no opaque pixel can be quantized onto the transparent entry.

### Flattening note in GIF output

When any pixel has partial alpha, the conversion adds this note, which is a [loss](#notes-and---fail-on-loss) like the JPEG note:

```
Flattened partial transparency onto a white background — GIF keeps only fully transparent or fully opaque pixels.
```

An image whose alpha is only 0 or 255 gets no note.

## Color profiles

An embedded ICC color profile says which color space the pixel values are in. A wide-gamut photo (Display P3, Adobe RGB) looks wrong if the profile is lost. Iqleb carries the profile from the input to the output and never converts pixel values to sRGB.

### Which outputs keep a profile

| Output | Profile |
|---|---|
| PNG, JPEG, WebP, TIFF | Carried, whatever the input format, and also with a different quality, `--png-preset` or `--lossless`. TIFF stores it in the page's `ICCProfile` tag. |
| GIF, BMP, TGA, PNM, QOI, ICO, ICNS | Dropped, with a note. The pixel values are written unchanged, with no sRGB conversion. |

The note is `Colour profile dropped; colours may shift.` It is a loss; see [Notes and `--fail-on-loss`](#notes-and---fail-on-loss).

An image without a profile does not get this note, except a PNG with [other color tags](#other-png-color-tags-and-metadata). A camera RAW preview that declares a color space other than sRGB but carries no profile gets a different note, `rawPreviewColourUntagged`, which is also a loss; see [Color of the preview](decoders-and-beta-formats.md#color-of-the-preview).

`--strip-metadata` does not remove the profile, because removing it would change how the colors are shown.

Every frame decoded from an animated PNG or WebP carries the file's profile. GIF has no profile to carry.

### The color model must match

A profile is carried only when its color space matches the pixels it is written with:

- An RGB profile stays with RGB output.
- A grayscale profile stays with grayscale PNG output, with or without alpha, and with grayscale TIFF output. A TIFF of grayscale with alpha is written as RGBA, so the profile is dropped.
- Grayscale input written as JPEG or WebP, which store RGB, loses its profile.
- A profile whose color space does not match the image is dropped.

A profile dropped for one of these reasons gives the same note.

### Ignored and trimmed profiles

An unusable profile is ignored on input: the output carries none, and no note says so. These rules apply to every input format. A profile is ignored when one of these is true:

- It is larger than 1 MiB.
- The decoder cannot read it.
- It is shorter than the 128-byte ICC header.
- It lacks the `acsp` signature at offset 36.
- It declares, in its first four bytes, a size that is larger than its length or smaller than the 128-byte header.
- It has bytes after its declared size, and that size is smaller than the end of any tag in its tag table.

libpng and MuPDF refuse a profile whose declared size is larger than the data, so Iqleb does not copy such a profile to a PNG `iCCP`, TIFF `ICCProfile`, WebP `ICCP`, JPEG `APP2` or PDF color space.

A usable profile with bytes after its declared size (padding) is carried cut to the declared size, as libpng, ImageMagick and MuPDF read it. Every other usable profile is carried byte for byte, whatever its ICC version, when the output [keeps a profile](#which-outputs-keep-a-profile) and the [color model matches](#the-color-model-must-match).

A PNG profile is checked before it is inflated into memory. The check allows about 4 MiB of working memory, so a small `iCCP` chunk that inflates to hundreds of megabytes is ignored instead of allocating that much. An `iCCP` chunk larger than 2 MiB cannot hold a profile within the limit and is ignored too.

### Other PNG color tags and metadata

A PNG can also say how to read its numbers without an ICC profile. Iqleb does not edit or re-tag color, so none of these chunks is written to any output, not even from PNG to PNG.

| Chunk | Note when dropped |
|---|---|
| `cICP`, `gAMA`, `cHRM` | Yes, when the tag changes how colors are read |
| `sRGB` | None, because untagged output is read as sRGB |
| `sBIT`, text chunks (`tEXt`, `zTXt`, `iTXt`), XMP and IPTC | None, because they describe the source or carry free text, not how to read the samples |

XMP and IPTC in JPEG, WebP and TIFF inputs, and JPEG comments (`COM`), are dropped without a note in the same way.

#### Tags that change how colors are read

The pixel values are copied unchanged. A viewer that honored a linear `gAMA` of 1.0, a PQ or HLG `cICP` or wide-gamut `cHRM` primaries on the input therefore shows the output differently. These tags count:

- any `cICP`
- a `gAMA` whose value differs from the sRGB-equivalent 45455 by more than 1000
- a `cHRM` where any of the eight values differs from the sRGB primaries and white point (31270, 32900, 64000, 33000, 30000, 60000, 15000, 6000) by more than 1000

An input with such a tag gives the note `Colour profile dropped; colours may shift.` once per output image, for every target format, with or without `--strip-metadata`. It is worded and reported exactly like the profile note, and counts as the same loss.

The `sRGB` chunk adds no note on its own or beside an sRGB-like `gAMA` and `cHRM`. It does not hide a `cICP` or a different `gAMA` or `cHRM` next to it.

#### With an ICC profile, in animations and in other inputs

- A PNG that carries a usable ICC profile alongside these tags follows the ICC rules. It gets the profile note only when the profile is dropped, never a second note for the tags. When the profile is [ignored](#ignored-and-trimmed-profiles), the tags decide.
- The tags belong to the file, so every frame written from an animated PNG with `--page all` gets the same single note.
- JPEG, WebP, TIFF, GIF and BMP inputs have no such PNG tags, so only the ICC rules apply to them.

## Quality slider (`--quality 1-100`)

`--quality` applies to JPEG output. The default is 90. Lower values give smaller files with quantization loss, and higher values preserve high-frequency detail.

Every other image target accepts the option and ignores it: it does not change a single byte of a PNG, BMP, TIFF, WebP, TGA, PNM, QOI, ICO, ICNS or GIF. GIF output is not lossless, but it has no quality setting; see [Quantization in GIF output](#quantization-in-gif-output).

## PNG encoding presets (`--png-preset`)

`--png-preset` applies to PNG output only. Other image formats and tabular targets ignore it.

| Value | Desktop app, "PNG compression" | Result |
|---|---|---|
| no flag | "Fast, larger file", selected at first and sent as no preset | The same bytes as `fast` |
| `fast` | The same choice | Usually much larger than `default` |
| `default` | "Balanced" | A different encoding, usually much smaller than `fast` |
| `best` | "Smallest file, slower" | The smallest and slowest |

Omitting the flag does not behave as `default`, on the command line or in the desktop app. Pass `--png-preset default` explicitly to get that file.

Presets are hints: on noisy content `fast` can come out smaller than `best`.

### Measured sizes

The table gives the bytes of the PNG written from an 800×600 RGB TIFF by a release build of `iqleb convert <input>.tif --to png`, on Linux 6.18.44 with a 4-CPU Intel Xeon at 2.1 GHz and rustc 1.97.0.

| Input | No flag | `fast` | `default` | `best` |
|---|---|---|---|---|
| Gradient | 198,103 | 198,103 | 13,936 | 7,679 |
| Screenshot (text and boxes) | 22,962 | 22,962 | 9,971 | 9,167 |
| Flat color | 8,745 | 8,745 | 2,791 | 2,313 |

### Implementation and tests: PNG encoding presets (`--png-preset`)

A test in `iqleb-image/src/encode/tests/png.rs` pins the rule that an omitted flag writes the bytes of `fast` and not those of `default`. The rule keeps the output of a conversion without the flag byte-identical from one version to the next.

## Target file size for JPEG (`--max-size`)

`--max-size SIZE` asks for a JPEG no larger than `SIZE`, without trying quality values by hand:

```sh
iqleb convert photo.png --max-size 200KB -o photo.jpg
```

`SIZE` is a whole number of bytes with an optional suffix, in capital or small letters. `KB`, `MB` and `GB` are powers of 1,000, and `KiB`, `MiB` and `GiB` are powers of 1,024, so `200KB` is 200,000 bytes. [Image options](../../cli.md#image-options) gives the refusal messages.

### How the quality is chosen

Iqleb binary-searches quality 1 to 100 and keeps the highest quality found whose encoded bytes fit the limit. That is at most 7 encodes, so the work is fixed. An encode that passes the limit stops as soon as it does, so memory stays near the limit instead of the full-quality size.

JPEG size is nearly but not strictly monotonic in quality. On a rare image, a higher quality than the one chosen could also fit.

Dimensions, aspect ratio and orientation are never changed, and transparency is flattened as in [Transparency in JPEG output](#transparency-in-jpeg-output). An embedded color profile counts toward the limit.

### Result

On success, the file on disk is no larger than `SIZE`. The actual byte count decides, never an estimate. The result reports the dimensions and the selected quality: the command line prints `(W×H px, JPEG quality Q)`, and `--json` adds `image` with `width`, `height`, `quality` and `maxBytes`.

When even quality 1 exceeds `SIZE`, the conversion fails and writes nothing, so an existing destination is untouched. Iqleb never resizes, crops or publishes an oversized file as compliant. The message is:

```
Can't fit W×H px within N bytes: even quality 1 gives a larger JPEG. Iqleb doesn't resize or crop to meet a size, so raise the limit.
```

The limit in the message is counted with a singular noun and thousands separators: `1 byte`, `20,000 bytes`.

A cancellation is honored between encodes. The output is staged privately and published atomically like any other conversion.

### Limits of the option

- `--max-size` conflicts with `--quality` and `--lossless`.
- It is refused for targets other than JPEG and for tabular and document conversions.
- `0` is invalid.
- The desktop app has no size preview, and there are no size targets for other formats or PDFs.

## Metadata stripping (`--strip-metadata`)

No EXIF tags, GPS coordinates, camera serial numbers or timestamps are ever written to output images, with or without `--strip-metadata`. The flag affirms this guarantee and changes no image output. It does change a video and the [pictures in a document](#pictures-in-documents).

### What is kept and what is dropped

| Data in the input picture | In the output image, with or without the flag |
|---|---|
| EXIF tags, GPS coordinates, camera serial numbers, timestamps | Never carried |
| PNG text chunks, XMP, IPTC, JPEG comments | Never carried; see [Other PNG color tags and metadata](#other-png-color-tags-and-metadata) |
| Color profile | Not metadata in this sense: kept as described in [Color profiles](#color-profiles) |
| Resolution | Not metadata in this sense: carried to the formats that can store it; see [Resolution (DPI)](#resolution-dpi) |

### The note about EXIF data

When the source holds EXIF data about how the picture was taken, the conversion adds the note `EXIF data, such as camera, date and place, is not carried into the output.` (`cameraDataNotCarried`), once per output and with or without the flag. It is not a loss, so [`--fail-on-loss`](#notes-and---fail-on-loss) still writes the file.

The note needs one of these entries in the first EXIF directory:

| Entry | Tag |
|---|---|
| Camera maker | 271 |
| Camera model | 272 |
| Date | 306 |
| The Exif block | 34665 |
| The GPS block | 34853 |

A picture whose EXIF holds only an orientation, a resolution or a program name gives no note.

The EXIF is read from these places:

- a JPEG or WebP
- a PNG `eXIf` chunk, or `Raw profile type exif` or `Raw profile type APP1` text, before or after the image data
- the tags of the converted TIFF page
- a Photoshop file
- a camera RAW file

### Where the desktop app shows the setting

The desktop app shows the setting for:

- a video that becomes a video, M4A or FLAC file
- a document, presentation or email that becomes DOCX, ODT, EPUB, HTML or PPTX, unless it comes from Markdown, AsciiDoc, reStructuredText or plain text

It does not show the setting where it changes nothing:

- for a picture
- for an MPEG-TS or MPEG-PS file, whose tags are not read
- for the sound of a WebM file, which is always decoded and written anew without such data

## Pictures in documents

A document, presentation or email keeps its JPEG, PNG and WebP pictures as files. A target that stores such files, DOCX, ODT, EPUB, HTML or PPTX, gets a copy.

Without `--strip-metadata` the copy has the same bytes, with the camera and location data in it. With `--strip-metadata`, the following is left out of the copy:

- EXIF, XMP and C2PA provenance data
- IPTC data and comments in a JPEG
- text and time chunks in a PNG
- anything stored behind the end of the picture, such as a phone's depth map or HDR gain map

The pixels are not encoded again and the color profile stays. A picture whose EXIF orientation is not upright keeps a new EXIF block that holds only the orientation, so it is not shown turned.

Pictures of other kinds, such as GIF, TIFF, HEIC, SVG, EMF and WMF, are copied as they are, with or without the flag.

### Implementation and tests: pictures in documents

The code is `core/src/rich_content/photo_details.rs`.

## Resolution (DPI)

Iqleb carries the source resolution into the formats that can store it. A 300-DPI scan converted between PNG, JPEG, TIFF and BMP comes out at 300 DPI. Resolution describes the pixel density and is not metadata: `--strip-metadata` does not remove it.

| Format | Read from | Written as |
|---|---|---|
| PNG | The `pHYs` chunk | `pHYs`, in whole pixels per meter |
| JPEG | The JFIF density or, without one, the EXIF resolution tags | JFIF density, in whole dots per inch |
| TIFF | The page's `XResolution`, `YResolution` and `ResolutionUnit` tags | The same tags, as a rational in inches (to a thousandth) |
| BMP | The header's pixels per meter | The header, in whole pixels per meter |
| WebP, GIF, TGA, PNM, QOI | Nothing | Dropped, with no note, because these formats cannot store a resolution |
| ICO, ICNS | Nothing, not even the `pHYs` chunk of a PNG entry | `pHYs` in the PNG entry |

Units in inches, centimeters and meters are converted to dots per inch. Each axis is kept, so a non-square density stays non-square. PNG and BMP read back as 299.9994 for a 300-DPI source, because they store whole pixels per meter.

### Missing and out-of-range resolutions

A source is read as having no resolution when it has none, when it holds only an aspect ratio (a unit of "none" or "unknown"), or when its resolution is zero, negative or not a number. The output then gets the encoder default:

| Output | Default |
|---|---|
| TIFF | 1/1 with no unit |
| BMP | 0 pixels per meter |
| PNG, JPEG, ICO, ICNS | None |

A resolution is carried only when both axes round to a value from 1 to 65,535 DPI. Anything outside that range is dropped for every format, not written as a clipped value.

Images decoded from memory carry no resolution, because there is no file to read it from.

### Rotation, pages and animations

- An image whose EXIF or TIFF orientation turns it by 90° (orientations 5 to 8) is rotated on conversion, so its horizontal and vertical resolutions swap too.
- An animated PNG gives every frame its file's `pHYs` resolution.
- Each page of a multi-page TIFF has its own resolution, and an output takes that of the page it holds: the first page without `--page`, page N with `--page N`.
- Animated GIF and WebP carry no resolution.

### JPEG with `--max-size`

JPEG output with `--max-size` keeps the resolution at every quality it tries. The density takes the same number of bytes whatever its value.

### PDF page size

Converting an image to PDF reads the resolution from the source file and sizes the page from it; see [Images to PDF](decoders-and-beta-formats.md#images-to-pdf). The two resolutions swap together with the pixels, only for orientations 5 to 8: mirrors and the 180° turn keep the axes. A TIFF page, `--page N` and `--page all` use that page's own orientation and resolution.

## Orientation handling

EXIF orientation tags (values 1 through 8) are honored on read. The pixels are physically rotated, so portrait photos are saved upright. `inspect` reports the oriented size, and no output image carries an orientation tag, with or without `--strip-metadata`.

### The orientation entry

The entry may be a SHORT, as the EXIF specification defines it, or a LONG with count 1, which some writers produce. Pillow, ExifTool and the TIFF reader honor both. This holds in both byte orders and for JPEG `APP1`, PNG `eXIf` before or after `IDAT`, WebP and APNG alike.

The `image` crate accepts only a SHORT. When it reports no rotation, Iqleb rewrites a LONG entry whose value is 1 through 8 to the SHORT form in a copy of the payload and asks again.

A value outside 1 through 8, a count other than 1 and any other entry type are ignored.

### WebP

A WebP `EXIF` chunk is read with or without the `Exif\0\0` prefix that Pillow writes, so still and animated WebPs from either kind of writer are oriented. The `image` crate reads only a chunk that begins with the TIFF byte-order mark, so Iqleb strips the prefix and asks it again when the first read reports no rotation.

A truncated chunk or a wrong IFD offset leaves the image unrotated.

### Animations

Every frame of an animated WebP or APNG is oriented the same way. The default frame, `--page` and `--page all` output therefore match the dimensions that `inspect` reports. Animated GIF has no orientation tag.

An APNG frame is rotated after it is composed onto the canvas, not as its own rectangle, so `fcTL` offsets, sizes and dispose and blend operations behave as for an unrotated file. An APNG `eXIf` chunk is honored before or after the image data, for 8-bit, 16-bit and palette files. An APNG without one is not rotated, unless it has a [raw profile text chunk](#png-raw-profile-text-chunks).

### PNG `eXIf` chunks

A PNG `eXIf` chunk is read wherever the PNG specification allows it, before or after `IDAT`, as ImageMagick and libpng write it. The PNG decoder reads a chunk before `IDAT`.

Iqleb finds a chunk after `IDAT` with one bounded walk over the chunk headers. The limits of this walk do not affect a chunk before `IDAT`:

- Only a chunk of at most 1 MiB with a correct CRC and an orientation entry counts, and the first such chunk in the file wins.
- A truncated, oversize, CRC-bad or malformed chunk is ignored as a missing orientation, never an error.
- The walk seeks past the image data, so the file is neither decoded twice nor read into memory. The walk changes neither the [decoder memory limit](limits-and-memory.md#decoder-memory-limit) nor the [memory cap](../tabular/parquet-arrow.md#the-memory-cap), which is the total for all conversions.
- A run of equal-sized `IDAT` chunks is crossed 64 chunks at a time. Each jump is confirmed by finding the same `IDAT` header there.
- The walk reads headers through a 64 KiB window, so its cost for a long animation stays small.

#### The chunk limit

The walk stops after 4096 chunks that are not `IDAT`. A file padded with millions of tiny chunks therefore costs nothing extra and counts as having no trailing orientation.

In an animated PNG, two kinds of chunk do not count toward the limit:

- `fcTL` chunks, up to the frame count that the file's `acTL` declares, and never more than 1,000,000,000 divided by the pixels of the canvas, which is the frame count that the [animation cost ceiling](decoders-and-beta-formats.md#animation-cost-ceiling) allows
- any `fdAT` chunk that carries frame data (a length above its 4-byte sequence number), however many chunks an encoder split a frame into

The walk reads only the headers of those chunks and seeks over their payloads, so it stays linear in the chunk count. A chunk that carries data costs at least 13 bytes of the file, so the work is proportional to the file. A trailing `eXIf` is therefore honored at any frame count and chunk size, the same for the default frame, `--page`, `--page all` and `inspect`.

Every other chunk counts, including an `fcTL` beyond the declared frame count and an empty `fdAT`. A three-frame file padded with 100,000 empty `fcTL` or `fdAT` chunks counts as having no trailing orientation. A PNG without an `acTL` keeps the plain limit of 4096.

### PNG raw profile text chunks

A PNG with no usable `eXIf` chunk takes its orientation from a legacy `Raw profile type exif` or `Raw profile type APP1` text chunk. The chunk may be in `tEXt`, `zTXt` or `iTXt` form (compressed or not), before or after `IDAT`.

#### Which chunk is used

- An `eXIf` chunk with an orientation entry always wins, wherever it sits.
- Otherwise only the first chunk whose keyword matches is considered. A later duplicate is ignored even when the first is unusable, which keeps the cost of a file padded with matching chunks to one read and one inflate.
- The keyword is matched exactly, as Pillow and ExifTool match it.
- A chunk is read only when its keyword matches, its data is at most 1 MiB and its CRC is correct. A text chunk of another keyword is stepped over without being read.
- The chunk is found by the same bounded header walk as a trailing `eXIf`, so the image is not decoded twice and a PNG without such a chunk costs nothing extra.

#### What the chunk holds

The text is a profile name, a decimal byte length and a hex dump. The name is not checked. Line breaks and spaces inside the dump are accepted, and the dump must hold exactly the declared number of bytes. The payload may carry the `Exif\0\0` prefix and follows the same orientation rules as `eXIf`, including a LONG entry.

A dump that is truncated, has a wrong length, is not hex, or whose payload has no orientation entry is ignored as a missing orientation, never an error. A `zTXt` or `iTXt` stream that inflates past 1 MiB is abandoned and ignored.
