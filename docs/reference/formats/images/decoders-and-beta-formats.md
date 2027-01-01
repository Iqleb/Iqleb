# Multi-page images, beta inputs and PDF output

This page describes how Iqleb reads images with several frames or pages, which beta image inputs it reads (static SVG, Photoshop composites and camera RAW previews), and how it writes images to PDF.

It belongs to the [image formats reference](../images.md). [JPEG, BMP and TIFF](jpeg-bmp-and-tiff.md) describes how those three formats are read and written, including the JPEG, BMP and TIFF variants that are refused.

## Multi-page and animated images (`--page`)

Animated GIF, animated WebP and animated PNG (APNG) files hold a sequence of frames, and a TIFF can hold several pages. ICO and ICNS files hold several pictures, and each picture counts as a frame; see [ICO and ICNS](encoding-and-color.md#ico-and-icns).

| Selection | Result |
|---|---|
| No `--page` | The first frame or page, with a note that says so |
| `--page <INDEX>` | The frame or page with that zero-based index, for example `--page 2` for the third |
| `--page all` | Every frame or page, each in its own numbered file |

PDF output differs: without `--page` a TIFF gives one PDF page for each of its pages, and `--page all` puts every frame or page in one PDF. See [Images to PDF](#images-to-pdf).

An index that is out of range is refused. The message repeats the zero-based index and speaks of pages for TIFF, and of frames for every other image, including ICO and ICNS.

### One file per frame or page

`--page all` writes numbered files such as `scan-1.png` and `scan-2.png`. The file numbers start at 1, but `--page` indexes start at 0, so `--page 0` extracts the page that `--page all` writes as `scan-1.png`.

An animation is decoded and composed once, in order, and each frame is written as it is composed. Each output job takes its size from the frame it receives and does not reopen the file to read a header. The time of a `--page all` run is therefore linear in the number of frames for GIF, WebP and APNG: 4,000 frames of 64×64 convert in under 5 seconds on a 4-CPU Linux host. A single `--page N` composites N + 1 frames.

A `--page all` run is not staged as a whole. Each frame is written as its own file:

- A frame that fails while the run is under way, for example because it is damaged, the disk is full or its file already exists and `--overwrite` is not given, is reported on its own line.
- The files already written stay in the output folder, with no cleanup and no marker.
- The run exits with a non-zero code and the message `N of M conversions failed`.

Refusals that can be decided from the header or directory of the file are made before the first file is written, so they leave nothing behind. These are the file-count ceiling, the byte ceiling and the animation cost ceiling.

### At most 10,000 files per input

One `--page all` run writes at most 10,000 files per input. A GIF, WebP, APNG or TIFF with more frames or pages is refused before the first file is written. The message names the count, the ceiling and `--page N`; nothing is written and no output directory is created. A file with exactly 10,000 frames or pages converts.

An ICO or ICNS file never reaches this ceiling, because an icon with more than 1,024 entries is refused first; see [Icon limits](encoding-and-color.md#icon-limits).

The count is the one that Iqleb already takes to plan the outputs, and the same one that `inspect` reports, so the check adds no pass over the file. The ceiling applies to each input of a batch, not to the batch in total.

The "Convert every frame" action of the desktop app applies the same ceiling:

- The app does not start the run when the inspection already reports more frames.
- The conversion command refuses with the `fanout-over-ceiling` error before it reserves an output, so no file and no `.iqleb-reserve` marker is made.
- The refusal is shown in every interface language, with the count, the ceiling and a "Choose another file" action.
- The command takes one input per call, so the refusal is per input.

### At most 32 GiB of planned output per input

The planned output of one `--page all` run is also checked against 32 GiB per input. Before the first file is written, Iqleb reads the width, height and stored sample layout of each frame and adds up, with checked arithmetic, the size at which each frame would be written. A total equal to the ceiling converts. One byte over is refused before any file or output directory exists:

`'name.gif' has 40 frames that would write about 40.0 GiB — more than the 32.0 GiB one run writes. Convert one frame at a time (--page N instead of --page all on the command line).`

For a TIFF the sentence names pages. An arithmetic overflow counts as over the ceiling.

The layout of a frame depends on the input:

| Input | Planned layout |
|---|---|
| GIF, WebP or APNG animation | The canvas, RGBA at 8 bits, for every frame |
| TIFF page | The size, channels and sample depth of that page, read from its directory without decoding pixels |
| TIFF page whose directory does not state the color layout | Four channels of four bytes |
| ICO or ICNS picture | The size of that picture, RGBA at 8 bits |
| Any other still image | One RGBA frame at 8 bits |

For PNG, TIFF, WebP, JPEG, GIF and PDF the plan is width × height × channels × bytes per sample, the size of the pixels before compression. It is an estimate that is checked against the ceiling, not a bound on the written file: a written file can differ from it by its headers and chunk framing.

For BMP the plan is exact for TIFF pages, apart from CMYK pages, and for the RGBA frames of GIF, WebP and APNG animations. The written file is a header, then rows of 8-bit samples padded to a multiple of 4 bytes:

| Frame | BMP header |
|---|---|
| Gray | 1,078 bytes: the 54-byte header and the 1,024-byte palette |
| Three channels | 54 bytes |
| Gray with alpha, or RGBA (both written as four channels) | 122 bytes |

Two kinds of frame are planned at another size than the BMP that is written:

- A still image, and each picture of an ICO or ICNS file, is planned as four channels. That is above the written size for ordinary gray and RGB frames, and slightly below it for very small gray frames, because a gray BMP header is larger than the planned RGBA one.
- A CMYK TIFF page is planned above the written size.

The free space of the destination is not read, because the standard library has no portable way to read it. The lookup that archive and video conversions use ([free disk space](../archives/entries-limits-and-testing.md#free-disk-space)) is not connected to image conversions. A full disk is reported by the write as `write-failed`; see [Full disk on write](../tabular/spreadsheet-output.md#full-disk-on-write). Like the file count, the ceiling applies to each input of a batch.

The "Convert every frame" action of the desktop app applies the same 32 GiB ceiling to the same planned bytes, with the same sentence, before it reserves an output. The refusal is a `fanout-over-ceiling` error whose `unit` field is `bytes` and whose `count`, `ceiling` (in bytes) and `bytes` fields carry the frame count, the ceiling and the planned total. The app shows its message, and no file and no `.iqleb-reserve` marker is made.

### Animation cost ceiling

To reach frame N of an animated GIF, WebP or APNG, Iqleb composites every frame before it. Each frame costs a copy of the whole canvas, however small its own rectangle is. The work is therefore (N + 1) × canvas width × canvas height pixel copies, and that product is capped at 1,000,000,000.

An accepted animation therefore decodes in at most about 4 to 6 seconds on a 4-CPU Linux host, at 170 to 225 megapixels per second. The work is compositing, through Iqleb's own GIF reader and the WebP and APNG decoders of the `image` crate.

| Canvas | Frames reachable by index |
|---|---|
| 1080p | Up to about 480 |
| 4K | Up to about 120 |
| 3000×3000 | Up to 111 |

A frame whose running total would pass the ceiling is refused with the "needs more memory" error that protects against decode bombs. The error names the file, the frame index, the canvas and the ceiling. What is still produced depends on the selection:

- `--page N` is refused before any frame is decoded when (N + 1) × canvas area is above the ceiling. An index that stays within the ceiling still converts to an image, however many frames follow it.
- `--page all` to separate files checks the ceiling for the last frame before any frame is converted. An animation whose frames × canvas area is above the ceiling is refused with the same error. The frame index in it is the last frame for a GIF or WebP, and the first frame past the ceiling for an APNG. Nothing is written and no output directory is created. An animation at exactly the ceiling converts every frame.
- `--page all` to one PDF refuses the whole PDF with the same error and leaves no output.
- A file with a single frame is never refused by this check.
- TIFF pages and the pictures of an ICO or ICNS file are not composited, so the ceiling does not apply to them.

The check of `--page all` to separate files uses the frame count and the canvas that the run already reads, so it adds no pass over the file. GIF and WebP frame counts come from the frame descriptors, without compositing, so they are not subject to the ceiling. An APNG frame count decodes each frame, so it is subject to the ceiling when a conversion counts the frames. Every conversion counts them except `--page N` to an image format. An APNG whose frames × canvas area is above the ceiling is therefore refused without `--page` and for every PDF, while a GIF or WebP still gives its first frame. `inspect` uses the same decoder, but for an APNG above the ceiling it reports the frame count that the file declares instead of refusing. The preview of the desktop app uses the same decoder too.

### TIFF pages

The pages of a TIFF are the entries of the primary Image File Directory (IFD) chain of the file, and only those. Embedded preview thumbnails are not pages.

A page whose directory lists the same tag id twice is refused, and the message names the tag: `'dup.tif' isn't valid — expected TIFF: its directory lists tag 256 twice`. The TIFF specification requires sorted, unique tags, and libtiff refuses such a page too. The check reads only the tag ids of the directory of that page, before any decoding. The other pages of the file still convert with `--page all`, and the pages of such a file can still be counted. A file whose directories repeat no tag is not affected.

### Animated WebP frames

Each frame is the canvas that the animation decoder of libwebp shows at that point, which is how browsers and Pillow display the animation:

- A frame marked for disposal is cleared to transparent black before the next frame is drawn.
- Alpha blending copies fully opaque pixels unchanged.
- A file whose header declares no alpha channel yields opaque frames.

The [architecture notes](../../../architecture/notes.md#animated-webp-compositing) explain the compositing rules.

### GIF input

The GIF rules below come from two parts of Iqleb. A streaming filter repairs the block structure of the file before the `gif` crate reads it, and Iqleb's own reader places and composes the frames.

#### GIF canvas

The canvas of a GIF is the union of its logical screen and the rectangle (offset plus size) of every frame, so no frame pixel is cut off.

- A GIF whose frames all lie inside the logical screen keeps the screen size. The specification requires this, and nearly every file satisfies it.
- A frame that reaches past the screen, as ImageMagick writes with `-page +10+5`, or a screen smaller than its frames, widens the canvas to the right and below. This is the size that Chromium and Pillow show.
- The area outside every frame is fully transparent. A target without alpha shows it the way it shows any other transparent pixel.
- `inspect`, a conversion of a single frame, `--page N` and `--page all` use the same size for every frame, because the frame rectangles are read in one pass over the file before the first pixel is decoded.

A GIF that declares a 0×0 logical screen is read at the size of its frames, like any other screen smaller than its frames. When the screen and every frame are empty, the GIF is refused for `inspect` and every target alike with `'name.gif' isn't valid — expected GIF: the logical screen is empty`, and no output file is created.

#### GIF with no image

A GIF whose header, logical screen and optional global color table are followed only by extension blocks (comment, graphic control, plain text, application) and the trailer holds no frames. Iqleb refuses it, as Pillow does, and creates no output file.

| Where | Message |
|---|---|
| `inspect`, `--verify`, and `convert` to every target, with or without `--page all`, from a file or a batch | `'name.gif' isn't valid — expected GIF: the file holds no image` |
| `convert -` from standard input (`inspect` has no standard input mode) | `standard input isn't valid — expected GIF: the file holds no image` |

The error kind is `invalid-data`, with exit code 1 and the tag `image-damaged`. The sentence is Iqleb's own, so it carries no text of the decoder library. It is chosen when the trailer is read before any image descriptor, not from the message of the library.

#### GIF cut before its end

| Content | Result |
|---|---|
| The file ends before its trailer and holds no complete frame | Refused: `the file is truncated or empty` |
| The file ends inside a frame or another block, or between a graphic control extension and its frame | Refused with the same wording, except for `--page N` to an image format |
| The file holds at least one complete frame and ends at the end of a block, without the trailer | Converts with the complete frames |

`--page N` to an image format decodes frames only up to frame N, so a frame that is complete before the cut still converts. `inspect`, a conversion without `--page`, `--page all` and every conversion to PDF read all frames and refuse the file. See [GIF without its end](limits-and-memory.md#gif-without-its-end).

#### Unregistered extension labels

An extension block delimits itself: a label, then length-prefixed sub-blocks and a zero terminator. The GIF89a specification tells a decoder to skip a label that it does not recognize. The `gif` crate refuses every label other than plain text (`0x01`), graphic control (`0xF9`), comment (`0xFE`) and application (`0xFF`).

The filter therefore rewrites the label of an unregistered extension to the comment label, which has the same layout, so the crate skips the block. To find the labels it walks the block structure:

1. The header, the logical screen descriptor and the global color table.
2. The extension blocks.
3. The image descriptors, with their local color tables and image data sub-blocks.

The filter holds a few bytes of state. It skips image data and sub-block contents by length, without inspecting them, and for this rule it changes only label bytes. It stops at a byte that does not fit the header, at a file that is not a GIF, or at the trailer, and leaves everything after that point untouched. Therefore:

- A file that is malformed before an unknown block is refused for that earlier problem.
- A file cut inside an unknown block is refused as truncated.
- A malformed structure after an unknown block is reported as that later problem, not as the unknown label.

All reading of GIF files uses the filter: frames, still-image decoding and header reads. Decoding from memory, as for a GIF picture inside an SVG file or a presentation, does not use it, so none of the repairs in this section applies there. See [Embedded pictures](#embedded-pictures) for SVG files.

#### Bytes between blocks

Between two blocks, a byte that is not an extension introducer (`0x21`), an image separator (`0x2C`) or the trailer (`0x3B`) is dropped by the filter, one byte at a time, until the next introducer. Pillow does the same, and ImageMagick 6 resynchronizes the same way.

Pillow's `Tests/images/test_extents_transparency.gif`, for example, has a second `GIF89a` header, with its own screen descriptor and color table, between its two frames. It converts to two frames.

A damaged GIF can therefore convert with fewer frames. Changing the `0x2C` that starts a frame to `0x00` makes the filter drop the header and data of that frame up to the next block, so a file with two frames reads as one frame, as in Pillow and ImageMagick.

Dropped bytes are not interpreted. A stray `0x2C` or `0x21` among them starts a block, which the later bytes of the file then confirm or refuse.

A conversion that dropped such bytes carries the `gifBytesSkipped` note, which names how many bytes the filter dropped in the part of the file that the conversion read. A GIF with none, and `inspect`, give no note. The note is a loss, so `--fail-on-loss` refuses the conversion. See [Notes](../../notes.md).

| Conversion | Where the note appears |
|---|---|
| A single frame | On that conversion |
| `--page all` to separate files | On each file, with the bytes dropped up to the point that the run had read for that frame. A frame read before the first dropped byte has no note, and `--fail-on-loss` refuses only the files that have it |
| `--page all` to PDF | Once, on the PDF |
| `--combine` into an ICO or ICNS file | Once for each GIF that dropped bytes, on the icon |

The desktop app shows the note in its notice list.

#### Missing color tables

A GIF whose logical screen descriptor declares no global color table gets a table of 256 entries in which entry *n* is the gray level *n*. The filter writes it after the screen descriptor. A frame without a local table then reads each index as that gray, the palette that Pillow falls back to. Without the table, the `gif` crate refuses such a frame with `no color table available for current frame`.

- A frame with a local table, and a GIF with a global table, are not affected.
- A transparent index of the GIF still applies to the gray table.
- `Tests/images/no_palette.gif` and `no_palette_after_rgb.gif` in Pillow's repository convert, and a pixel of index 0 is opaque black, as Pillow reads it.

#### Interlaced GIF frames

An interlaced frame is read with one request for the whole frame, like a non-interlaced one. Iqleb then puts its rows back in order by filling the four passes: every 8th row from 0, every 8th from 4, every 4th from 2, and every 2nd from 1.

The reason is the `gif` 0.14 crate. It asks its LZW decoder for one row at a time and refuses a valid file with a color table of 2 to 4 colors as `image truncated` when one request consumes input without emitting a pixel. A GIF cut inside its pixel data is still refused, with the truncation wording of a non-interlaced one.

### Animated PNG frames

An APNG is read as multi-frame when it carries an `acTL` animation chunk. A PNG without one is a single frame. A default image that is not part of the animation is not counted as a frame. Writing PNG output always produces a still image.

#### Composition

Iqleb reads the rectangle of each frame through the APNG decoder of the `image` crate with blend and dispose forced to source and none, and composes the canvas itself as the APNG specification describes. The decoder's own composition differs: it restores a `dispose_op` 2 (previous) frame from the canvas as it was before the disposal of the preceding frame, which brings back pixels that a preceding `dispose_op` 1 (background) frame cleared.

- A `dispose_op` 2 frame restores the canvas to what it held before that frame was drawn. On the first frame it clears like `dispose_op` 1.
- A `blend_op` 1 (over) frame copies its pixel unchanged onto a canvas pixel whose alpha is 0, so a partially transparent color survives exactly. Over any other canvas pixel it applies the formula of the specification in integer arithmetic and rounds each result to the nearest level.
- The composition keeps one canvas and a snapshot of the rectangle of the current frame, so its memory does not grow with the frame count.

#### 16-bit APNG

Frames are decoded as 8-bit RGBA, so the 16-bit samples of an APNG are reduced to 8 bits. Iqleb keeps the high byte of every sample (`sample >> 8`), so `0x80FF` becomes `0x80` and `0xFFFF` becomes `0xFF`. This is the reduction that the strip-16 option of libpng and the RGB and RGBA modes of Pillow apply.

The APNG decoder of the `image` crate refuses 16-bit color types. For a 16-bit APNG (gray, gray with alpha, RGB or RGBA) Iqleb does the following:

1. It walks the chunks itself and wraps the compressed data of each frame in a one-frame PNG. That PNG has the size of the frame and the bit depth, color type, interlace method and `tRNS` chunk of the file.
2. It decodes that still through the `image` crate and reduces the samples.
3. It sends the reduced rectangles through the same canvas composition, so dispose and blend behave as for 8-bit files.

A conversion without `--page` writes frame 0 as composed, never the default image on its own. A 16-bit APNG therefore converts to 8 bits whatever its target, whether it is animated or a single frame, and with or without a separate default image. `--page N` and `--page all` do the same.

Two cases keep the 16-bit samples:

- `inspect` without `--page` reads the default image on its own and reports its 16-bit color type. No conversion of the file does this.
- A plain 16-bit PNG without an `acTL` chunk is not an APNG. It converts to PNG or TIFF at 16 bits and is verified as `sample-exact`, one of the two [verification levels](encoding-and-color.md#verification-levels---verify).

Because the sample depth is reduced, `--lossless` refuses a 16-bit APNG before anything is written, for PDF output as for every image format. The error kind and exit code are those that a 16-bit PNG gets for BMP or WebP (`no-lossless-mode`). The detail tag is `lossless-apng-read-at-8-bit`, and the wording is its own, because the loss is in Iqleb's reader and not in the encoder. The message names the target and the color type of the file. For a PNG target and an RGBA file it is:

`Lossless output (--lossless on the command line) isn't available for PNG: Iqleb reads a 16-bit animated PNG (Rgba16) at 8 bits, so exact sample preservation can't be kept for any target.`

Without `--lossless` the file converts at 8 bits, for PDF output too. `--verify` of a converted 16-bit APNG reports the level `structural`, never `sample-exact`.

#### Interlaced APNG

The `png` crate deinterlaces every frame with the size in `IHDR`. An Adam7-interlaced APNG (interlace method 1) therefore takes the same route as a 16-bit APNG, for every color type and bit depth. Each frame is decoded as a one-frame PNG with its own `fcTL` size that carries the `PLTE` and `tRNS` of the file, so a frame smaller than the canvas deinterlaces to the pixels that were stored. A non-interlaced 8-bit file takes the direct route.

#### Damaged APNG files

These files are refused as an invalid PNG:

- A frame whose rectangle is empty or lies outside the canvas
- A chunk whose checksum is wrong
- An `fcTL` or `fdAT` chunk that is out of sequence

These files are refused the same way, with `damaged animation control chunk`, by `convert`, `--verify`, `inspect` and every `--page` value. Pillow refuses them too. They are not converted as one still frame:

- A PNG whose `acTL` chunk has a wrong length, checksum or frame count
- A PNG with `fcTL` or `fdAT` chunks but no valid `acTL`
- An `acTL` whose frame count differs from the number of `fcTL` chunks

The checksum of any other ancillary chunk follows the rule of the `image` crate: the chunk is ignored.

### Implementation and tests: multi-page and animated images (`--page`)

The ceilings are defined once, in `iqleb-core`, and the command line and the desktop app share them.

| Name | Purpose |
|---|---|
| `MAX_FANOUT_OUTPUTS`, `check_fanout_size` | The ceiling of 10,000 files |
| `MAX_FANOUT_OUTPUT_BYTES`, `iqleb_core::check_fanout_bytes` | The ceiling of 32 GiB of planned output |
| `fanout_bytes_message` | The sentence of the byte refusal |
| `convert_frames` | The desktop command behind "Convert every frame" |
| `IQLEB_FANOUT_TEST_MAX_OUTPUTS`, `IQLEB_FANOUT_TEST_MAX_OUTPUT_BYTES` | Environment variables that lower the two ceilings for tests, in debug builds only |

A test converts one page of each TIFF channel layout and depth, and one RGBA animation frame, to BMP and asserts that the plan equals the file size.

## Static SVG (beta)

A `.svg` file converts to PNG and to PDF, and to no other format. Both routes are [beta](../../beta-routes.md#svg-to-png). Iqleb draws the file once as a static picture at a fixed size. It does not edit the drawing, run it, animate it or lay out text.

The conversion runs in the Iqleb process, in pure Rust. It makes no network request, reads no file but the input, uses no host font and starts no helper.

### What is drawn

- Shapes, and paths with curves and arcs.
- Solid, linear gradient and radial gradient fills, and patterns.
- Strokes with caps, joins, miter limits and dashes.
- Fill opacity and group opacity, groups and transforms.
- `use` and `symbol` within the file.
- Clip paths, masks and filters.
- CSS in `<style>`.
- [Embedded pictures](#embedded-pictures) of four kinds.

The pictures in `scripts/fixtures/svg` cover each of these except CSS and embedded GIF and WebP pictures. Anything else `resvg` 0.51.0 draws is drawn as `resvg` draws it and is not separately verified.

The pixels are 8-bit RGBA in sRGB with straight (not premultiplied) alpha. Nothing is drawn behind the picture, so pixels the drawing does not cover are fully transparent.

The same file with the same settings gives the same bytes every time: no clock, random source, host font or locale takes part.

### What is left out, with a note

These parts are not run or drawn. The picture is the static drawing without them:

- Scripts and event-handler attributes (`onload` and the rest).
- Animation elements (`animate`, `animateColor`, `animateTransform`, `animateMotion`, `set` and `discard`).
- `foreignObject` content.

An [`svgFeaturesIgnored`](../../notes.md) note names the kinds. It is a loss note, so `--fail-on-loss` refuses the conversion.

### What is refused

Nothing is written when a file holds one of these:

| Content | Details |
|---|---|
| Text | `<text>`, `<tspan>`, `<textPath>` and `<tref>`. Convert the text to outlines or paths in the drawing program that made the file. |
| A picture outside the embedded subset | An `<image>` whose `href` or `xlink:href` is not a `data:image/png`, `jpeg`, `gif` or `webp` URI with `;base64,` data: a local path, `file:`, `http:`, `#id`, or `data:image/svg+xml` and so every nested SVG picture. |
| `<feImage>` | Refused whatever it points to. |
| Any other reference outside the file | An `href` that is not a fragment (the link on an `<a>` is not a reference), a `url(...)` that is not `#id`, and `@import`. |
| A `<!DOCTYPE>`, with or without entities | Remove the block. |
| A missing size | See [SVG size](#svg-size). |
| A file that is not an SVG | A root element that is not `<svg>` in the SVG namespace, and a file that is not UTF-8 or not well-formed XML. |
| A drawing beyond a limit | See [SVG limits](#svg-limits). |

A `.svgz` file is not recognized.

SVG text is not supported because the renderer's text support needs two crates with no release in over five years, which the [dependency policy](../../../engineering/dependency-policy.md#choosing-a-dependency) does not admit. Support can be reconsidered if the policy makes an exception for them, a renderer release drops them, or a user asks for SVG text.

Repeated and animated embedded pictures are also not supported; see [Embedded pictures](#embedded-pictures).

### SVG size

The size is read from the root `<svg>`:

- `width` and `height` in absolute units (`px`, `in`, `cm`, `mm`, `pt`, `pc`, or no unit) are converted at 96 CSS pixels per inch.
- A missing `width` or `height` follows from the other and the `viewBox` aspect ratio.
- A percentage is that share of the `viewBox` size.
- With neither `width` nor `height`, the picture is the `viewBox` size.
- An SVG with neither a usable `viewBox` nor an absolute `width` and `height` is refused, never defaulted to 100 × 100.

The picture is `ceil(width) × ceil(height)` pixels with the drawing at the top left: a `1.5in × 1in` file is 144 × 96, and a `10.2 × 3.5` file is 11 × 4. The `viewBox` and `preserveAspectRatio` place the drawing inside that size as the SVG specification says.

The PNG records 96 dpi (3,780 pixels per meter).

### Raster size (`--svg-size`)

`--svg-size SIZE` draws the picture at another size. It applies to an SVG input only, on the PNG route and both PDF routes. Without it, the picture is the SVG's own size at 96 dpi. `SIZE` is one of these:

| Form | Examples | Range |
|---|---|---|
| A scale | `2x`, `1.5x` | `0.125x` to `64x`, at most three decimals |
| A target width or height in pixels | `800w`, `600h` | Up to 32,768 |

A target width or height fixes that side and scales the other to keep the aspect ratio. When it implies a scale below 0.125 or above 64, it is refused with the scale it came to.

The renderer draws the drawing at the new scale. No rendered picture is ever resampled, so edges stay sharp and nothing is added to or removed from the drawing.

The picture is `ceil(width × scale) × ceil(height × scale)` pixels: `1.5x` of an `11 × 3` file is `17 × 5`. A target width or height is exactly that many pixels.

The recorded resolution is `96 × scale` dpi: `2x` records 192 dpi, and `800w` of a 400 px wide file records 192 dpi too.

#### Effect on vector PDF pages

On the `vector` PDF route the page and the vector drawing are the SVG's own, unchanged and never rasterized. The setting sets the resolution of the [parts placed as pictures](#parts-placed-as-pictures), which otherwise are drawn at twice the page size.

The setting is checked at the scaled size, without the fallback to a lower resolution that the default makes. Too large a setting is therefore refused rather than ignored.

#### Where the setting is refused

The setting is refused for any input that is not an SVG, before anything is written. The message is `a raster size applies only to SVG input`; the plan and batch checks of the command line say `--svg-size only applies to SVG input, not <FORMAT> input.` A `--combine` run with the setting needs every input to be an SVG.

In the desktop app the Picture size field appears for an SVG converted to PNG or PDF and takes the same text. It is sent only with a single SVG, never with a folder or several files.

### Embedded pictures

An `<image>` whose `href` is `data:image/png;base64,...`, `image/jpeg`, `image/gif` or `image/webp` is drawn where the element places it. `x`, `y`, `width`, `height`, `preserveAspectRatio`, `opacity`, transforms, clip paths and masks apply as for any element.

Each picture is decoded before the drawing starts, with the size and memory checks of a standalone image file:

- The URI must be strictly `data:image/<kind>;base64,` followed by base64. Percent-escapes and other alphabets are refused.
- The data must start with the signature of the kind it names, so a PNG labeled `image/jpeg` is refused.
- The declared size is checked against the [32,768 px axis limit](limits-and-memory.md#dimension-limits) and the [decoder memory limit](limits-and-memory.md#decoder-memory-limit) before anything is allocated.
- A truncated or corrupt picture is refused rather than drawn blank.
- A GIF is read without the filter that repairs the block structure of a standalone GIF. A GIF that needs the repair to reach its first frame is refused here, although the same file converts on its own. This concerns an [unregistered extension](#unregistered-extension-labels) or [stray bytes](#bytes-between-blocks) before the first frame, and a first frame with [no color table](#missing-color-tables).

A refusal names `an embedded picture`.

Network, files and fonts stay unused. A reference that is not a data URI is refused before the renderer sees it, and the renderer's own resolvers refuse anything that gets past that.

#### How the pixels are treated

The decoded pixels are re-encoded as an 8-bit RGBA PNG for the renderer, so a JPEG's EXIF orientation is applied and a 16-bit picture is reduced to 8 bits.

An embedded ICC profile is not applied. The pixel values are drawn as stored, as in every other conversion that never converts to sRGB. The SVG's output carries no profile, so nothing is noted.

#### Animated and repeated pictures

An animated picture (a GIF with more than one frame, an animated WebP, an APNG) is refused, not drawn as its first frame.

A GIF is the exception when its second frame can be reached only with the repair that embedded pictures do not get. Its frames are counted up to the first block that cannot be read, so it is not recognized as animated and is drawn as its first frame, without a note. This concerns an unregistered extension or stray bytes between the first two frames, and a second frame with no color table.

A picture that `<use>`, `<symbol>` or `<marker>` would repeat is refused, so that the number of decoded pictures never depends on how often a drawing repeats them. This applies when:

- The picture, or an element holding it, has an `id` that some `<use>` names.
- The picture sits inside a `<symbol>` or `<marker>`.

A picture placed once, even one with an `id`, is drawn.

#### Embedded picture limits

Each limit is checked before the data is decoded:

| Limit | Value | Refusal |
|---|---|---|
| Pictures per file | 32 | `it embeds more than 32 pictures` |
| `href` text across all pictures | 8 MiB | `its embedded pictures hold more than 8.0 MiB of data` |
| Pixels across all pictures | 32 Mpx (33,554,432 pixels) | `its embedded pictures hold more than ... pixels in all` |
| Memory to decode one picture | Two full decoded copies of it, within the [decoder limit](limits-and-memory.md#decoder-memory-limit) | `an embedded picture of ... pixels needs ... to decode, above the ... limit` |

The re-encoded pictures and the largest decoded one are added to the working memory in [SVG limits](#svg-limits).

### PDF output

`--svg-pdf <vector|image>` chooses between two routes. The default is `vector`.

| Route | What the page holds | `document.fidelity` in the report |
|---|---|---|
| `vector` | The drawing as PDF paths, in one form XObject per page, so lines, curves, fills, gradients and clips stay sharp at any zoom. Some parts are [placed as pictures](#parts-placed-as-pictures). | `vector-pages`, or `image-pages` when nothing on the page is drawn as paths |
| `image` | The rendered pixels as a lossless image. This PDF is raster, not vector: lines do not stay sharp when it is enlarged. | `image-pages` |

One combined PDF that holds both kinds of page is reported as `vector-and-image-pages`. Neither route writes selectable text; text is refused as for PNG.

#### Page geometry

Page geometry is the same for both routes and follows [Images to PDF](#images-to-pdf) for a picture of 96 dpi. With `--page-size original` each pixel is 0.75 pt, so a 160 × 120 px SVG gives a 120 × 90 pt page. `a4`, `letter` and `--margin` apply as for any image.

With `--svg-size` the picture is `96 × scale` dpi, so the page is still the SVG's own size and only the picture inside it has more pixels. `a4` and `letter` place it exactly as they place the unscaled one: centered at the SVG's own size, or scaled down to fit and never enlarged.

### Vector PDF

#### Parts drawn as PDF content

- Paths (lines, curves, arcs, closed or open) with fill and stroke, fill rule, stroke width, caps, joins, miter limit, dashes and paint order.
- Fill and stroke opacity (`ca` and `CA` graphics states).
- Solid colors.
- Linear and radial gradients with `pad` spread and opaque stops, as axial and radial shadings with a stitched function. A gradient used twice is written once.
- Groups and transforms.
- Group opacity, `isolation` and the 16 blend modes with a PDF name, as a transparency-group form XObject drawn through a graphics state.
- A `clip-path` of one shape, nested clip paths included.

Color is `DeviceRGB`, as for the `image` route. There is no ICC profile, no CMYK and no overprint.

#### Parts placed as pictures

These elements are each drawn as a picture, in place:

- Filters, masks and patterns.
- Gradients with `reflect` or `repeat` spread or with a stop opacity.
- Clip paths of several shapes, or whose shapes carry their own clip.
- `miter-clip` joins.
- Any shape or transform with a number beyond 1,000,000 user units.
- [Embedded pictures](#embedded-pictures).

The renderer of the PNG route draws the part of the element inside the page at 192 dpi, or at 96 dpi when the working-memory and work estimates in [SVG limits](#svg-limits) at twice the size would pass their limits. [`--svg-size`](#effect-on-vector-pdf-pages) sets another resolution. The picture is placed where the element is, in the same stacking order, and stays sharp only to its own resolution.

The conversion carries one [`svgRasterisedInPlace`](../../notes.md) note that counts the parts and names the kinds in `key`. It is not a loss, so `--fail-on-loss` does not refuse it.

#### Fallback to one picture

The whole file falls back to the `image` route, with an `svgRasterisedInPlace` note whose `key` is `picture`, when the drawing has:

- A blend mode PDF has no name for (`plus-lighter`).
- A blend mode on an element that is itself placed as a picture.
- More than 2,000 pictures.
- More than 50,000 PDF objects.
- More than 64 MiB of uncompressed content.
- Pictures needing more than the [decoder limit](limits-and-memory.md#decoder-memory-limit).
- Pictures whose [estimated work](#estimated-work), counted together, passes the limit.

#### Differences between viewers

Viewers differ on the hairline appearance of very thin strokes and on shading edges, so a vector page matches Chromium within the tolerance of `scripts/verify-svg-render.py`, not pixel for pixel.

### SVG limits

Each limit is checked before the pixels are allocated:

| Limit | Value | Refusal |
|---|---|---|
| File size | 16 MiB | `it is larger than the 16.0 MiB Iqleb reads for an SVG` |
| XML nodes | 200,000 | `it has more than 200,000 XML nodes` |
| Elements once `use` is resolved, and nesting | 1,000,000 elements, 1,024 levels | `it has more than 1,000,000 elements once <use> references are resolved, or is nested more than 1,024 levels deep` |
| Picture size | 32,768 px on a side, and 1 GiB at 4 bytes a pixel, of the scaled picture when `--svg-size` is set | The `needs more memory` wording of every other image |
| Memory of the drawing | What its shapes are estimated to need, within the [decoder limit](limits-and-memory.md#decoder-memory-limit) | `the drawing requires N MiB` |
| Working memory | The most bytes of picture, layers, pattern tiles, clip and mask buffers, filter buffers and decoded embedded pictures held at once, plus the embedded pictures' re-encoded bytes, within the [decoder limit](limits-and-memory.md#decoder-memory-limit) | `holds up to N full-size layers at once` |
| Reach of a fill, stroke, mask or embedded picture | 1,048,576 pixels from the origin of the picture or layer it is drawn on, in either direction. Some drawings are refused the same way even when a transform brings them back into range | `a shape reaches further than 1,048,576 pixels` |
| Estimated work | 30 seconds | `an estimated N seconds` |
| Reading work | 30 seconds, estimated before the drawing is read and counted again while it is read | `reading it would take longer` |

#### Working memory

In the working-memory message, `N` is the peak memory divided by the bytes of the picture, rounded up. Each surface counts at the size it is allocated at, so a small pattern tile costs little and a filter region larger than the picture costs more. A dashed stroke adds 500 bytes per dash while it is estimated.

With `--svg-size` the sizes and the filter radii are those of the scaled picture, and the working memory, the reach and the estimated work are checked at the scaled size before the picture is allocated. The embedded pictures' bytes do not depend on the scale.

#### Estimated work

The estimate adds these costs, in nanoseconds, each time the drawing reaches them:

| Kind | What is counted | Cost |
|---|---|---|
| Elements and layers | Each element and filter primitive | 1,000 |
| Elements and layers | Each pixel of a layer or pattern tile | 10 |
| Elements and layers | Each pixel of a clip or mask buffer | 4 |
| Paint | Each pixel of the area a fill or stroke covers, for a color | 2 |
| Paint | The same, for a gradient | 2, plus one for each full 8 stops |
| Paint | The same, for a pattern | 70 |
| Paint | Each gradient stop | 20, or 20,000 with `linearRGB` interpolation |
| Paths | Each segment of a fill | 20 |
| Paths | Each segment of a stroke, and each entry of its dash array | 200 |
| Paths | Each dash | 200 |
| Paths | For a fill, or a stroke wider than one pixel: each pixel row that an edge of the fill or of the stroke's outline crosses | 250 |
| Paths | For a fill, or a stroke wider than one pixel: each time two edges change places from one row to the next | 40 |
| Paths | For a fill, or a stroke wider than one pixel: each pair of an edge that starts and an edge present in the same row (starts capped at four per row) | 40 |
| Paths | For a stroke one pixel wide or thinner, in place of the three outline rows: each straight piece (a curve counts as eight) | 100, plus 4 times the paint cost per pixel for each pixel along its longer axis; in all at least 250 per pixel row crossed |
| Filters | Each pixel of the filtered layer, for a blur or drop shadow | 200 |
| Filters | The same, for a morphology of radius `r` | `(2r + 1)²` |
| Filters | The same, for turbulence | 80 per octave |
| Filters | The same, for a convolution matrix | 8 per cell |
| Filters | The same, for any other primitive | 60 |
| Filters | Each input of a merge, in addition | 1 per pixel of the layer, and 1 per pixel row for each column up to the number of inputs |
| Filters | Each table value of a component transfer, in addition | 20 |
| Filters | Each matrix value of a convolution, in addition | 20 |
| Embedded pictures | Each source pixel, once, for decoding and re-encoding | 60 |
| Embedded pictures | Each source pixel, each time the picture is drawn | 20 |
| Embedded pictures | Each pixel of the area the picture covers, each time it is drawn | 20 |

The rates are an estimate, not a promise of wall-clock time.

In the vector PDF route the parts placed as pictures share one such account, and a drawing whose parts pass it is placed as one picture.

### Cancellation and failure

- The PNG render and the `image` route run on their own thread, which the conversion polls every 20 ms. Canceling the render returns at once, and nothing is published. The thread stops at its next step in the background, and its picture is discarded.
- Canceling also stops the work estimate at its next step.
- The `vector` route builds the drawing on its own thread too and checks for cancellation before each element. It returns after at most the one element, or the one picture in place, being drawn, and nothing is published.

The output is written to a temporary file and published only when complete. A refusal, a cancellation or a failed write leaves the source and any existing destination as they were.

### What has not been exercised

Builds for systems other than Linux and the desktop and file-manager menus have not been exercised with SVG files.

### Implementation and tests: Static SVG (beta)

`usvg` 0.51.0, from [a pinned fork](../../../engineering/dependency-policy.md#usvg-comes-from-a-fork), reads the file. `iqleb-image` draws the tree with `tiny-skia` and `filtra`, in a walk ported from `resvg` 0.51.0 (`iqleb-image/src/svg/render.rs`). The reasons and conditions for this choice are in [image codec backends](../../../architecture/decisions/image-codec-backends.md).

The walk runs twice. The first pass allocates no picture: it adds up the estimated work and memory in [SVG limits](#svg-limits), and refuses. The second pass draws, and does not repeat the analysis of path shapes. `resvg` itself is used only by the tests, which compare the two byte for byte.

The vector PDF route is written in-house on the same `usvg` tree that the PNG route builds. It shares the object and stream writer with [Images to PDF](#images-to-pdf) and adds no dependency.

`scripts/verify-svg-render.py` checks the output against independent renderers. They are for development only; none of them is a dependency. For the pictures in `scripts/fixtures/svg`, the script:

- Converts each to PNG and to PDF with the built command line, draws the same SVG in headless Chromium and compares them.
- Extracts the `image` route's picture with `pdfimages` and compares it with the PNG.
- Renders both PDFs with pdfium and poppler, and compares the `vector` route's render in each against Chromium within the PNG tolerance.
- Renders the vector pages that hold no picture in place at 800% to check that their edges stay sharp.
- Repeats every fixture at `--svg-size 2x`. It compares the PNG with Chromium at device scale 2 and checks that it records 192 dpi, compares the `image` PDF's picture with that PNG, and checks that the page of both PDFs is unchanged.

## Photoshop composite (beta)

A `.psd` or `.psb` file converts to every image target and to PDF. Every route is [beta](../../beta-routes.md#psd-to-png).

Iqleb reads only the flattened composite image that Photoshop stores when a file is saved with Maximize Compatibility on. It does not interpret layers, masks, adjustment layers, smart objects, text layers or effects. It never flattens layers itself, so the picture is exactly the composite that the writer stored.

A file without a composite is refused with `it holds no flattened composite image; re-save it in Photoshop with Maximize Compatibility on`, and nothing is written. That is a file whose version information says it has no real composite (`hasRealMergedData` is 0), or one that ends before its image data.

### What is read from the file

- The 26-byte header.
- The palette of an indexed image.
- Four image resources: 1039, the ICC profile; 1047, the transparent palette entry; 1057, the version information that says whether the composite is real; and 1058, the EXIF data, read only to tell whether it holds camera data.
- The layer count.
- The image data.

Every other resource and every layer record is stepped over by its declared length without being read.

A PSB (version 2) is read with its 8-byte section and block lengths and its 4-byte row lengths. Its larger size limit, 300,000 pixels a side, is still held to the picture limits in [Photoshop limits](#photoshop-limits).

The image data can use these compressions. Any other value is refused by number.

| Compression | Details |
|---|---|
| Raw | Stored samples |
| PackBits RLE | Row lengths of 2 bytes in a PSD and 4 bytes in a PSB |
| ZIP | No prediction |
| ZIP with prediction | Byte deltas at 8 bits, big-endian 16-bit word deltas at 16 bits |

### Color modes

| Mode | Depths | Decoded as |
|---|---|---|
| Grayscale | 8, 16 | Grayscale, or Grayscale-Alpha with merged transparency |
| Indexed | 8 | 8-bit RGB through the palette, or RGBA when resource 1047 names a transparent entry |
| RGB | 8, 16 | RGB, or RGBA with merged transparency |
| CMYK | 8, 16 | RGB at the same depth, or RGBA with merged transparency, with a [`colorModeConverted`](../../notes.md) note |
| Bitmap, Lab, duotone, multichannel | any | Refused by name |
| Any mode at 32 bits | 32 | Refused: `it holds 32-bit floating-point samples` |

Lab, duotone and multichannel need a color engine that Iqleb does not ship, so they are refused with `save a copy in RGB mode`. Bitmap mode is not read either: the refusal is `it is a bitmap (1-bit) image` and suggests no other mode. A copy saved in grayscale or RGB mode, at 8 or 16 bits, is read.

#### CMYK conversion

Photoshop stores CMYK samples inverted: the maximum value is no ink. Each color channel is multiplied by the black channel with the fixed formula that the TIFF reader uses for CMYK: `R = C' × K' / max`, and the same for G and B. The formula works on the stored samples and rounds down, and `max` is 255 or 65,535.

No color engine is used and the embedded CMYK profile is not applied. The profile is not carried either, because it does not describe RGB pixels.

The conversion adds the `colorModeConverted` note, a loss note that `--fail-on-loss` refuses. `--combine` into an ICO or ICNS file reports it once for each such input.

### Transparency and extra channels

Extra channels beyond the color channels are kept as alpha only when the file says that its first extra channel is the merged transparency. It says so by a negative layer count in the layer information or in an `Lr16`, `Lr32` or `Layr` block. Other extra channels (saved selections and spot channels) are dropped without a note.

Photoshop blends the colors of a transparent composite with white. Iqleb undoes that blend, as ImageMagick does. A pixel of alpha `a` (0 < a < max) has each color `c` written as `(c − (max − a)) × max / a`, clamped to 0 to `max`. Fully transparent and fully opaque pixels keep their stored colors.

### Profile and metadata

- An RGB, grayscale or indexed composite carries its ICC profile by the rules in [Color profiles](encoding-and-color.md#color-profiles).
- Resolution resources are not applied, so the output records no DPI.
- An EXIF resource that holds camera data gives the `cameraDataNotCarried` note; see [Metadata stripping](encoding-and-color.md#metadata-stripping---strip-metadata).
- XMP, IPTC, thumbnails and paths are not read.

### Photoshop limits

Each limit is checked before the pixels are allocated, except the compressed rows, which are checked as they are read.

| Limit | Value | Refusal |
|---|---|---|
| Channels | 1 to 56 | `it declares N channels` |
| Picture size | 32,768 px on a side, and 1 GiB at 4 bytes a pixel | the `needs more memory` wording of every other image |
| Working memory | Width × height × (decoded channels × bytes per sample + output channels × 3), within the [decoder limit](limits-and-memory.md#decoder-memory-limit) | the `needs more memory` wording |
| Section and block lengths | Each fits inside the section or file that holds it | `its <section> runs past the end of what holds it` |
| Resources | ICC profiles and EXIF data over 1 MiB are skipped; resources that Iqleb does not use are skipped unread | None |
| Compressed rows | The row-length table and every row fit in the file, and every row decodes to exactly one row | `a compressed row ...`, or `its row length table runs past the end of the file` |

A truncated file is refused with `it ends early` or `its image data ends early`. Damaged or truncated ZIP data is refused with `its ZIP image data is damaged or ends early`. A file whose bytes are another image format is refused as a wrong extension, naming that format.

### Agreement with other programs

The reader is tested on composites written by ImageMagick 6.9.12 and GIMP 2.10.36: RGB at 8 and 16 bits with and without alpha, grayscale, indexed, CMYK with and without a profile, raw, RLE, and RGB with a profile.

- Every sample is within 1 level of ImageMagick's reading of the same file.
- The 8-bit transparent GIMP file comes back within 8 levels of the picture that GIMP saved wherever alpha is at least 16. The white blend loses precision at low alpha.

Programs differ on the white blend:

- GIMP writes the transparent composite blended with white, as Photoshop does.
- ImageMagick 6.9.12 writes it unblended but undoes the blend when it reads. Its own transparent files therefore do not come back as saved, in ImageMagick or in Iqleb.
- Pillow 12.3 reads the stored colors without undoing the blend.

### Not tested for Photoshop files

- Files written by Photoshop and by Affinity.
- ZIP data written by a real application. The ZIP paths are covered by files built for the tests.
- Builds for systems other than Linux.
- The desktop and file-manager menus.

### Implementation and tests: Photoshop composite (beta)

The reader is written in-house in `iqleb-image/src/psd/`, with no Photoshop library. ZIP image data is inflated with `flate2`, which the workspace also uses elsewhere.

`iqleb-image/tests/support/psd/` holds the composites written by ImageMagick and GIMP, each with the PNG that ImageMagick decodes from it. `iqleb-image/tests/psd_writers.rs` asserts both tolerances in [Agreement with other programs](#agreement-with-other-programs).

## Camera RAW preview (beta)

A camera RAW file (`.dng`, `.cr2`, `.cr3`, `.nef`, `.nrw`, `.pef` or `.srw`) converts to every image target and to PDF. Every route is [beta](../../beta-routes.md#raw-to-png).

Iqleb reads the camera's own embedded JPEG preview and nothing else. The conversion note says "the camera's embedded preview, not the sensor data; no demosaic or colour processing by Iqleb". Iqleb does not decode sensor data, so there is no demosaic, white balance, color matrix or tone step.

The preview bytes are read from the file unchanged and decoded by the same JPEG reader as any `.jpg`, so the output is exactly what that decoder gives for the camera's own JPEG.

The reasons for this design and the measurement behind the registered containers are in [the decision record](../../../architecture/decisions/camera-raw-embedded-preview.md).

### Registered containers

| Container | Where the preview is |
|---|---|
| DNG, CR2, NEF, NRW, PEF, SRW (TIFF family) | `JPEGInterchangeFormat` or a JPEG strip, in the first-directory chain and its `SubIFDs` |
| CR3 | The full-size JPEG track in `moov` |

ARW, RW2 and RAF are not registered, because fewer than half of the measured models carry a full-size preview. ORF is not registered either, and the measurement does not cover it. A `.arw`, `.rw2`, `.raf` or `.orf` file is refused by name; see [Refused files](#refused-files).

The measurement covers the raw.pixls.us corpus as listed on 2026-10-27 (1,631 files, 819 models in the ten containers). ARW, RW2 and RAF were measured again on 2026-12-24 on the CC0 files of that corpus. The table gives the share of models with a full-size preview among the models that carry a preview.

| Container | Models with a full-size preview |
|---|---:|
| NRW, PEF, SRW, CR3 | 100 % |
| NEF | 96 % |
| CR2 | 64 % |
| DNG | 57 % |
| ARW | 16 % |
| RW2 | 9 % |
| RAF | 0 % |

### DNG patent license

The license requires this sentence in the documentation:

This product includes DNG technology under license by Adobe.

Adobe's DNG patent license is royalty-free and nonexclusive, covers the Essential Claims only, and applies solely to reading and writing files that comply with the DNG specification. It requires that sentence in the source and the documentation, and it gives no warranty of noninfringement. Adobe may revoke it for a licensee who, or whose affiliate, brings a patent action against Adobe or its affiliates related to reading or writing such files. Iqleb only reads the embedded preview.

The terms were read on 2027-01-01 on [Adobe's own page](https://helpx.adobe.com/camera-raw/desktop/dng-and-file-formats/digital-negative.html), which has the sentence used here. The `PATENTS` file of the [DNG SDK in Android](https://android.googlesource.com/platform/external/dng_sdk/+/refs/heads/main/PATENTS) has the same terms, but ends the sentence with "Adobe Systems Incorporated".

The third-party notices include the sentence from [`bundled-notices.md`](../../../legal/bundled-notices.md).

### Which preview is used

The largest embedded JPEG is used, and never a thumbnail. It must cover the picture that the camera recorded: each side must be at least 95 % of the recorded side, which allows for the masked sensor border that the camera crops. A smaller preview would be a silent resize, so it is refused.

The recorded picture size is the first of these that the file holds:

1. EXIF `PixelXDimension` and `PixelYDimension`
2. The DNG `DefaultCropSize`
3. The DNG `ActiveArea`
4. The size in the raw directory, or the largest track of a CR3

### Refused files

These refusals name the model and end with `export a JPEG or TIFF from your RAW tool`:

| Case | Message after `the <model>` |
|---|---|
| Largest preview does not cover the picture | `stores a 1616 × 1080 preview of a 6000 × 4000 picture, and serving it would silently resize the photo` |
| No JPEG preview | `carries no embedded JPEG preview` |
| No recorded picture size | `doesn't record its picture size, so a full-size preview can't be told from a thumbnail` |
| Nikon High Efficiency NEF | `stores its sensor data as Nikon High Efficiency NEF (TicoRAW), which Iqleb doesn't read` |

A file that is not a TIFF or a CR3 for its extension, or whose directories loop, run past the file or hold too much, is refused as `isn't a valid camera RAW file`.

A `.arw`, `.rw2`, `.raf` or `.orf` file is refused by name with one reason: turning the sensor data into a picture means editing it, which Iqleb never does. A `.crw` file or one with another unregistered RAW extension is refused as an unrecognized extension. Both messages also say that the file is a camera RAW container whose preview Iqleb does not read, and advise `export a JPEG or TIFF from your RAW tool`.

### Orientation of the preview

The container's orientation (tag 274 of the first directory, or `CMT1` in a CR3) turns a preview that has none of its own, by the same code as a JPEG's tag. A preview's own orientation other than 1 wins. The header reports the stored size and `reoriented`.

### Color of the preview

An ICC profile in the preview is carried by the rules in [Color profiles](encoding-and-color.md#color-profiles).

A preview can declare a color space other than sRGB (EXIF `ColorSpace` 65535, or interoperability index `R03`) and carry no profile. It is then converted unchanged, with no profile attached, and a `rawPreviewColourUntagged` note says that its colors can look muted in viewers that assume sRGB.

### Notes on every conversion

Every conversion carries `rawPreviewOnly`, a loss note that `--fail-on-loss` refuses; see [Notes](../../notes.md). `--combine` into an ICO or ICNS file reports this note and `rawPreviewColourUntagged` once for each such input. Every conversion also carries `cameraDataNotCarried` when the container or the preview names the camera, a date or a place, as almost every camera RAW file does.

### Camera RAW limits

Each limit is checked before the memory is allocated.

| Limit | Value |
|---|---|
| File size | At most 1 GiB |
| Preview size | At most 128 MiB |
| Directories | At most 32, each visited once |
| Entries | At most 1,024 in a directory and 8,192 in all |
| Directory nesting | 3 levels below the first directory; deeper directories are not followed |
| Boxes in a CR3 | At most 256, nested at most 6 deep |
| Offsets | Every offset plus length is inside the file |

The preview is then held to the JPEG [decoder limit](limits-and-memory.md#decoder-memory-limit).

### Not tested for camera RAW files

- Systems other than Linux.
- The desktop notices and menus on a real desktop.
- Files saved by a camera that the corpus does not hold.

### Implementation and tests: Camera RAW preview (beta)

The reader is written in-house in `iqleb-image/src/raw_preview/`, with no RAW library. The DNG license sentence is also a comment in `iqleb-image/src/raw_preview/tiff.rs`, the TIFF-family reader that locates the DNG preview.

`iqleb-image/tests/support/raw_corpus.tsv` pins 25 corpus files: size, SHA-256, preview offset, length and size, orientation, and expected result. `iqleb-image/tests/raw_preview_corpus.rs` runs them when `IQLEB_RAW_CORPUS` names a folder with each file stored as `<sha256>.<extension>`:

```sh
cargo test -p iqleb-image --test integration -- raw_preview_corpus:: --ignored
```

The archive's list gives all of them as CC0 (read on 2026-12-24; the site did not answer on 2027-01-01). None is an NRW file. The archive's `robots.txt` closes its file folders to scripts, so do not fetch the files with a script: open each address in the last column in a browser, and check the SHA-256 before you store the file.

The corpus test asserts the header size, that the decoded pixels equal a decode of the pinned preview bytes (turned by the container orientation), and that files with a reduced or missing preview, High Efficiency files and non-TIFF files are refused, each with the text for its case. Synthetic containers cover the locators, tolerance, orientation and color cases, and every limit.

## Images to PDF

Every image format in [Supported formats](../images.md#supported-formats) converts to PDF: `iqleb convert photo.jpg --to pdf`, or `-o photo.pdf`. Iqleb places the image on a page as it is. It never resamples, recompresses lossily, crops or edits the image.

The command-line options are listed in the [command-line reference](../../cli.md#images-to-pdf).

### Pages

| Input | Pages |
|---|---|
| Still image | One |
| Multipage TIFF | One for each TIFF page, in file order |
| Animation (GIF, WebP, APNG) | The first frame, with a note, as for other targets |
| ICO or ICNS file with several pictures | The first picture, with the same note |

`--page all` puts every frame of an animation, or every picture of an ICO or ICNS file, on its own page of the one PDF instead of writing a separate file for each. An icon with six sizes therefore gives one page by default and six pages with `--page all`. `--page N` picks one frame, picture or page.

### Combining images

With `--combine -o album.pdf`, several images become one PDF. The pages follow the order of the inputs, and each input gives the pages in the table under [Pages](#pages): one for an image or an animation, and all pages of a TIFF. `--page` applies to every input:

- `--page all` adds every frame of each animation and every picture of each ICO or ICNS file.
- `--page N` takes frame or page N of each input. An input that has no such frame or page fails the whole PDF.

These rules apply to `--combine`:

- `-o` must name a `.pdf` file. `--combine` can also write one icon file instead of a PDF; see [ICO and ICNS](encoding-and-color.md#ico-and-icns).
- `--combine` refuses `--to` other than `pdf`, `ico` or `icns`, piping through standard input or output, `--output-compression`, `--output-dir`, `--source-root`, `--split-rows`, `--split-by`, `--verify` and `--max-size`.
- A combined file is all-or-nothing: one unreadable input fails the whole PDF and leaves no output.

### Page size and margin

`--page-size original|a4|letter` sets the page size. The default is `original`.

- `original` sizes each page from the image's declared resolution, so a 40×20 px image at 96 dpi gives a 30×15 pt page. A resolution outside 10 to 10,000 dpi, or none, counts as 96 dpi. A page side is kept between 3 pt and 14,400 pt (200 inches, the PDF limit); a larger image is scaled down to fit.
- `a4` and `letter` use portrait pages for tall or square images and landscape pages for wide ones. Each image is centered, scaled down to fit inside the margins and never scaled up.

`--margin <MM>`, 0 to 50 and 0 by default, is white space on every side of the image, in millimeters. With `original` the page grows by the margin.

The EXIF orientation is applied, so the page shows the image the way a viewer does. A rotated image with different horizontal and vertical resolutions swaps them with its axes.

### SVG pages

A static SVG becomes a vector page by default. With `--svg-pdf image` it becomes a page that holds its pixels like any other picture at 96 dpi, or at `96 × scale` with `--svg-size`, so the page keeps the SVG's own size. The notes of the SVG are carried onto the PDF. See [Static SVG](#static-svg-beta).

### How pixels are stored

An 8-bit grayscale or color JPEG coded with Huffman tables (baseline, extended or progressive) is embedded as its compressed stream, without decoding. A few color JPEGs whose markers would make viewers show other colors are decoded instead; see [JPEG color space](jpeg-bmp-and-tiff.md#jpeg-color-space).

- The embedded stream leaves out the Exif data, the other application segments and the comments. The JFIF and Adobe segments stay, except that a file with RGB component ids gets a single Adobe segment of its own.
- The orientation is applied by the page's drawing transform. An 8-bit file with an unusual sampling layout is therefore embedded unchanged and left to the viewer.

A CMYK JPEG is decoded like any other image. A 12-bit or arithmetic-coded JPEG is refused as an unsupported variant; see [JPEG variants Iqleb reads](jpeg-bmp-and-tiff.md#jpeg-variants-iqleb-reads).

Every other image is stored losslessly with Flate as 8-bit or 16-bit Grayscale or RGB, keeping its sample depth. Transparency becomes a soft mask only when some pixel uses it. Floating-point TIFF samples become 16-bit, and are refused under `--lossless`.

### Color profile and metadata

An embedded ICC profile is written as the image's color space when the profile's color space (gray or RGB) matches the image's. Otherwise the image is written in the device color space, and a note says that the profile was dropped and colors may shift.

No EXIF, XMP or camera data is written, with or without `--strip-metadata`. A PDF made from pictures that hold camera data says so once; see [Metadata stripping](encoding-and-color.md#metadata-stripping---strip-metadata).

### PDF limits

- A PDF holds at most 10,000 pages, the same ceiling as for the files that one input can be split into. A larger input or combination is refused before any image is decoded, with the detail tag `pdf-too-many-pages`.
- A PDF larger than 9,999,999,999 bytes, the most that its cross-reference table can address, is refused with the detail tag `pdf-output-too-large`.

The PDF is written to a temporary file and published only once complete, so a failure or cancellation leaves no partial file.

### Conversion report

`--json` reports a `document` object with `pages`, the page count, and `fidelity`. The text line ends with the page count and the same information in words.

| Pages in the PDF | `fidelity` | End of the text line |
|---|---|---|
| Pictures only | `image-pages` | `(N pages; one image per page)` |
| Vector drawings only | `vector-pages` | `(N pages; vector drawing)` |
| Both | `vector-and-image-pages` | `(N pages; vector drawing and images)` |

A combined result lists every input, in page order, in `inputs`.

### Desktop app and file managers

The desktop app offers the page size and the margin.

For an animated GIF, WebP or APNG, and for an ICO or ICNS file with several pictures, it offers "Put every frame in the PDF, one per page". A multipage TIFF always gets one page for each TIFF page, so with PDF as the target it shows neither that box nor the notice that only the first is converted.

For two or more images it offers the switch "One PDF for all pictures", with a page for each picture in the order listed and the same choice for every frame of an animation and every picture of an ICO or ICNS file. The combined file is written in the saving folder, by default next to the first image, as `<name>-combined.pdf`.

The Windows Explorer menu and the Linux file-manager actions offer "to PDF" for each image. Only the desktop app and the command line combine several images.
