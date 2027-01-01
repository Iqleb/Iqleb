# Image formats

This page lists the image formats that Iqleb reads and writes, states how an image is converted, and links to the detailed pages. Those pages cover the pixel data, sample depth, lossless mode, animation and limits of the formats.

## Supported formats

"Lossless mode" says which decoded samples the format accepts as output under `--lossless`. The option is off by default, and with it a conversion that cannot keep every sample exactly is refused. [Lossless mode and sample depth preservation](images/encoding-and-color.md#lossless-mode-and-sample-depth-preservation) lists the layouts of each image format, [How pixels are stored](images/decoders-and-beta-formats.md#how-pixels-are-stored) gives those of PDF, and [Conversions without `--lossless`](images/encoding-and-color.md#conversions-without---lossless) says what changes when the option is not given.

"Pages and animation" says how many pictures Iqleb reads from a file and writes to one. Iqleb writes no animation and no multi-page TIFF.

| Format | Extensions | Direction | Lossless mode | Pages and animation | Tier |
|---|---|---|---|---|---|
| PNG | `.png` | Read and write | 8-bit and 16-bit samples; a 16-bit animated PNG is refused as input for every target | Reads one frame, or multiple frames from an animated PNG (APNG); writes one | Stable |
| JPEG | `.jpg`, `.jpeg`, `.jfif` | Read and write | Not available: `--lossless` is refused | Single frame | Stable |
| BMP | `.bmp` | Read and write | 8-bit grayscale, RGB and RGBA | Single frame | Stable |
| TIFF | `.tif`, `.tiff` | Read and write | 8-bit and 16-bit grayscale, RGB and RGBA; floating-point RGB and RGBA | Reads multiple pages; writes one | Stable |
| WebP | `.webp` | Read and write | 8-bit samples | Reads multiple frames; writes one | Stable |
| GIF | `.gif` | Read and write | Not available: `--lossless` is refused | Reads multiple frames; writes one | Stable |
| TGA | `.tga` | Read and write | 8-bit grayscale, RGB and RGBA | Single frame | Stable |
| PNM | `.pgm`, `.ppm`, `.pnm`, `.pam`; `.pbm` is read only | Read and write | 8-bit and 16-bit samples | Single frame | Stable |
| QOI | `.qoi` | Read and write | 8-bit RGB and RGBA | Single frame | Stable |
| [ICO](images/encoding-and-color.md#ico-and-icns) | `.ico` | Read and write, within the [size rule](#icon-sizes) | 8-bit and 16-bit samples | Reads multiple images, and every entry is a frame; writes one, or several with `--combine` | Stable |
| [ICNS](images/encoding-and-color.md#ico-and-icns) | `.icns` | Read and write, within the [size rule](#icon-sizes) | 8-bit and 16-bit samples | Reads multiple images, and every entry is a frame; writes one, or several with `--combine` | Stable |
| [SVG](images/decoders-and-beta-formats.md#static-svg-beta) | `.svg` | Read-only, to PNG and PDF | Not applicable | One static picture | Beta |
| [Photoshop](images/decoders-and-beta-formats.md#photoshop-composite-beta) | `.psd`, `.psb` | Read-only: the flattened composite, to every image output and PDF | Not applicable | One picture | Beta |
| [Camera RAW](images/decoders-and-beta-formats.md#camera-raw-preview-beta) | `.dng`, `.cr2`, `.cr3`, `.nef`, `.nrw`, `.pef`, `.srw` | Read-only: the camera's embedded full-size preview, to every image output and PDF | Not applicable | One picture | Beta |
| [PDF](images/decoders-and-beta-formats.md#images-to-pdf) | `.pdf` | Write-only, from every other format in this table | 8-bit and 16-bit samples | One page per image, TIFF page or, with `--page all`, animation frame | Stable; beta from SVG, Photoshop and Camera RAW |

Tier is the maturity of the listed conversions. It is declared for each route in `core-formats/src/matrix.rs`; see [Beta routes](../beta-routes.md).

### Default output format

Without `--to`, the extension of the `-o` path selects the format; a path that ends in `.jfif` selects JPEG. Without `--to` and `-o`, every image converts to PNG, so a `.png` input needs `--to` with another format, an explicit destination or `--page all`; see [Converting an image to its own format](#converting-an-image-to-its-own-format).

When Iqleb chooses the name, a JPEG ends in `.jpg`.

### Icon sizes

An ICO holds images up to 256 px wide and 256 px tall. An ICNS holds only square images of exactly 16, 32, 64, 128, 256, 512 or 1024 px. Iqleb does not resize, so an image of any other size is refused and nothing is written; see [Size rule](images/encoding-and-color.md#size-rule).

### Formats that are not converted

Iqleb does not convert HEIC and HEIF (`.heic`, `.heif`), AVIF, JPEG XL or JPEG 2000. [Formats Iqleb does not convert](unsupported-and-beta.md#images-and-pictures) gives the reasons.

An add-on that you install yourself can lift the refusal for HEIC and HEIF, on the systems where add-ons run. Iqleb has no add-on to offer. See [What an add-on can lift](unsupported-and-beta.md#what-an-add-on-can-lift) and [Convert and inspect with an add-on](../add-ons/convert.md).

### Camera RAW preview (beta)

Iqleb converts the JPEG preview that the camera embedded in a Camera RAW file, never the sensor data. Files with the extensions `.arw`, `.rw2`, `.raf` and `.orf` are refused by name. See [Camera RAW preview (beta)](images/decoders-and-beta-formats.md#camera-raw-preview-beta).

### WebP patent risk

Iqleb both reads and writes WebP. Google's royalty-free patent grant covers its own `libwebp`, not the independent `image-webp` crate that Iqleb uses, so a residual patent risk remains. The risk is accepted; it is not a legal clearance. The [decision record on the WebP patent risk](../../architecture/decisions/image-codec-backends.md#webp-kept-both-ways-residual-patent-risk-accepted) gives the details, and [Legal notices](../../legal/README.md) says what such statements mean for your use.

## How images convert

Tabular data passes through Apache Arrow. Images do not: they decode directly into pixel buffers in memory and are encoded again in the destination format. PDF output can differ; for example, a JPEG can be embedded in the PDF unchanged, without re-encoding. See [Images to PDF](images/decoders-and-beta-formats.md#images-to-pdf).

[Image limits and memory](images/limits-and-memory.md) describes how much memory the pixel buffers may take.

Iqleb converts formats only. It does not resize, crop, filter or color-grade images.

### Images with several frames or pages

A file with several frames, pages or icon entries converts to one picture by default: the first one, with a note that says so. A TIFF with five pages therefore gives one PNG. `--page <INDEX>`, counted from 0, picks another, and `--page all` writes each one to its own numbered file.

PDF output differs: every page of a TIFF becomes a PDF page without `--page`, and `--page all` puts every frame in the one PDF. See [Multi-page and animated images](images/decoders-and-beta-formats.md#multi-page-and-animated-images---page).

### Converting an image to its own format

An image that converts to its own format, such as `image.png --to png` or `photo.jpg --to jpg`, needs an explicit destination unless `--page all` is given:

- For a single input, give `-o`, or `--output-dir` with another folder.
- For a batch, give `--output-dir` with another folder.

Without a destination the conversion is refused, and `--quality`, `--png-preset` and `--lossless` do not lift the refusal. `--page all` needs no destination, because it writes numbered files such as `image-1.png` beside the input.

With a destination, the options apply and the image is re-encoded into a second file. See [Target selection](../cli.md#target-selection---to).

## Pages

| Page | Covers |
|---|---|
| [Limits and memory](images/limits-and-memory.md) | Decoder memory limit and the charge of each format, working memory of the encoders, damaged and misnamed files, and dimension limits |
| [JPEG, BMP and TIFF](images/jpeg-bmp-and-tiff.md) | Reading JPEG, including JPEG variants, color spaces and damaged files; reading BMP; reading and writing TIFF |
| [Encoding and color](images/encoding-and-color.md) | TGA, PNM, QOI, ICO and ICNS, lossless mode and sample depth, verification levels, transparency and color in JPEG and GIF, color profiles, quality, PNG presets, and EXIF, DPI and orientation |
| [Multi-page images, beta formats and PDF output](images/decoders-and-beta-formats.md) | Multi-page and animated images with `--page`, static SVG, Photoshop PSD and PSB, Camera RAW previews, and images to PDF |
