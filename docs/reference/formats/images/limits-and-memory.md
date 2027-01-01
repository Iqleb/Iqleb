# Image limits and memory

This page describes how much memory Iqleb may use to read and write an image, which images it refuses because they are too large, damaged, cut short or named wrongly, and what the refusals say.

An image that is too large to read or to hold in memory is refused with the error kind `needs-memory`, and a damaged, cut or misnamed one with `invalid-data`. An image whose size the target format cannot hold is also refused with `invalid-data`; see [WebP output](#webp-output) and [Icon sizes](../images.md#icon-sizes). A zero-byte file has the kind `empty-input`. The command line exits with code 1 in each case; see [Exit codes](../../cli/execution-and-planning.md#exit-codes).

## Decoder memory limit

Iqleb reads the dimensions from the header before it allocates pixel memory, which protects against memory exhaustion. It then works out what decoding needs, called the charge, and refuses an image whose charge is above the decoder memory limit. The charge differs by format; see [Decoder charge by format](#decoder-charge-by-format).

The limit applies to every raster format: PNG, JPEG, BMP, WebP, TIFF, GIF, TGA, PNM, QOI, ICO, ICNS, APNG and animated WebP. It is one third of the memory budget, never above 1 GiB, and it has no minimum. The memory budget of a conversion is its share of the memory cap, and the whole cap when it runs alone. The cap is `IQLEB_MEMORY_BUDGET_MB`, or else a quarter of the memory available and at least 64 MiB; see [Conversion memory](../tabular/parquet-arrow.md#conversion-memory). The check of an encoder uses the whole cap instead, except for GIF output, which has a fixed limit of 512 MiB; see [Output working memory](#output-working-memory).

| Memory budget | Decoder limit |
|---|---|
| `IQLEB_MEMORY_BUDGET_MB=300` | 100 MiB |
| 1.5 GiB | 512 MiB |
| `IQLEB_MEMORY_BUDGET_MB=1800` | 600 MiB |
| 3 GiB or more | 1 GiB |

- At the default budget of a machine with 16 GB free, the limit is 1 GiB.
- A header that declares more than 1 GiB at 4 bytes per pixel (268 megapixels, more than 16,384 × 16,384) is refused whatever the budget.
- The library used on its own, without a budget, has a limit of 512 MiB.

### Why the limit is a third of the budget

The multiple of 3 is above every peak of resident memory (RSS) measured for the formats whose charge needs no further factor; see [Decoder charge by format](#decoder-charge-by-format). For example:

- A TIFF holds the decoded image twice while it converts. Its peak is 2.25 times the decoded size in this example, and at most 2.35 times the charge over the 48 sample layouts measured: 1,348 MB for a 100-megapixel 16-bit RGB image that decodes to 600 MB.
- A GIF holds what it is charged for. Its peak is 1.05 times the charge: 1,004 MB for an 80-megapixel canvas charged 960 MB.

A conversion that fits the limit therefore peaks below the budget when the budget is about 300 MB or more.

Below about 300 MB, a fixed process overhead of tens of megabytes weighs on the peak of an image that the limit admits. As the budget falls, a 16-bit PNG, then a JPEG, a WebP and a BMP, can peak at the budget. There, set `IQLEB_MEMORY_BUDGET_MB` to the value that the refusal advises, not to the smallest value that is not refused.

### Address-space limits for decoding

On Linux, a process under an address-space limit (`ulimit -v`) takes that limit minus 256 MiB as its budget when that is smaller. For example, `ulimit -v 2000000` leaves a decoder limit of 565.7 MiB. The 256 MiB are kept because the virtual peak of a conversion is at most 2.25 times its charge plus about 190 MB. Measured virtual peaks are 732 MB for a 40-megapixel 16-bit RGB TIFF in strips, and 1,267 MB for a 12,000 × 12,000 deflate-compressed RGBA TIFF.

One rule for all formats avoids aborts, and it has two costs:

- Under an address-space limit of 400 MB to 1 GB, it refuses somewhat more than the conversion needs.
- A GIF is held to the same multiple of 3 as a TIFF although it measures 1.05, so a GIF of 30 to 40 megapixels is refused at a budget of 1024 MB.

Each of these files is refused, or reported as truncated, without an abort under `ulimit -v 4000000`:

- a TIFF whose strips declare more bytes than the file holds;
- a header that declares 32,768 × 32,768;
- a TIFF of 300 pages that each declare 16,000 × 16,000;
- a GIF of 500 frames on a 10,000 × 10,000 canvas.

The address-space limit is read from `/proc/self/limits`, on Linux only. macOS and Windows have no such read: a process under an address-space or job-object memory limit there is held to the budget alone, and can still abort on an image that the budget admits.

### Refusal messages

The refusal says that the file `needs more memory` than is safe to use. It names what the image needs and the limit in MiB, and then what helps. For a 9,000 × 9,000 16-bit RGBA PNG at a budget of 600 MiB it contains:

`decoding it needs 947.6 MiB of working memory, above the 200.0 MiB limit; IQLEB_MEMORY_BUDGET_MB=2843 or more would allow it`

For a page of a TIFF, the message says `decoding this page needs` instead of `decoding it needs`.

| Situation | Advice in the message |
|---|---|
| The budget is too small | `IQLEB_MEMORY_BUDGET_MB=<n> or more would allow it` |
| The address-space limit is too small | `raising the address-space limit (ulimit -v) to <n> KiB or more would allow it`; never `IQLEB_MEMORY_BUDGET_MB` |
| Both are too small | `IQLEB_MEMORY_BUDGET_MB=<n> together with an address-space limit (ulimit -v) of <n> KiB or more would allow it` |
| The charge is above 1 GiB | `no setting raises it above 1.0 GiB, so only a smaller image fits` |
| The decoded size of a TIFF fits, but its largest strip does not | The advice for the budget or the address-space limit, followed by `, or re-saving it in strips of a few rows would fit` |
| The same, and the TIFF needs more than 1 GiB | `no setting raises it above 1.0 GiB, but re-saving it in strips of a few rows would fit` |

For a single file, the advised `ulimit -v` is 3 times what the image needs plus 256 MiB, in KiB. The advised budget uses the same charge as the refusal. For each of 32 TIFF sample layouts, a test converts at the advised `IQLEB_MEMORY_BUDGET_MB` and is refused at one less.

### Several files at once

`--jobs N` divides the memory cap between the files that convert at once, so the decoder limit of each file is a third of its share. A batch can therefore refuse to decode an image that converts alone. The check of an encoder uses the whole cap, which is not divided, or the fixed 512 MiB for GIF output. `--jobs` divides an address-space limit between the files as it divides the cap, so a batch of large images under `ulimit -v 4000000` is refused with the message instead of ending in an abort.

A batch runs `min(N, files, CPUs)` jobs, and fewer when the cap holds less than 640 MiB for each, so the number of jobs can rise with the cap. Under `--jobs N`, the advised `IQLEB_MEMORY_BUDGET_MB` is a budget at which the batch converts, and so does every larger one. It starts from the share that the file needs, which is three times its decoder charge:

| Share the file needs | Advised budget |
|---|---|
| At most 640 MiB | The share |
| More than 640 MiB | The share times `min(N, files, CPUs)`: the jobs that an unlimited budget runs, not the jobs of the refused run |

The advised budget also covers the encoder that runs next:

- It is never below the charge of that encoder, for the color type that the decoder reports. This covers PNG, BMP, TIFF and WebP targets; see [Output working memory](#output-working-memory).
- The refusal of an encoder in turn advises at least the budget that decoding the same image needs under the same rule.
- The charge of the next encoder is not known for a frame decoded ahead under `--page all`, for a TIFF page in a [layout that Iqleb decodes itself](#tiff-layouts-that-iqleb-decodes-itself), or for PSD, QOI, ICO and ICNS input. There the advice covers the decoder alone.

For example, four 8,000 × 8,000 24-bit BMPs converted to PNG with `--jobs 4` need a share of 660 MiB and an encoder charge of 915.5 MiB. At `IQLEB_MEMORY_BUDGET_MB=640` the refusal advises:

| CPUs | Advised `IQLEB_MEMORY_BUDGET_MB` |
|---|---|
| 4 or more | 2640 |
| 2 | 1320 |
| 1 | 916 |

The advised value can be above the smallest budget that converts. On four CPUs, 916 converts that batch with one job, but 1280 runs two jobs with a share of 640 MiB and is refused, so advising 916 "or more" would be false. `--jobs 1` converts in less.

Under `--jobs`, the advised `ulimit -v` is the figure for a single file times the number of files converting at once. When the budget is too small as well, it is the single-file figure times the multiplier of the advised budget: 1 for a share of at most 640 MiB, otherwise `min(N, files, CPUs)`.

### What `inspect` reports for a refused image

`iqleb inspect` decodes an image under the same limit as a conversion. When the decoder memory limit refuses the image, the answer depends on the format:

| Format | `inspect` of a file above the limit |
|---|---|
| PNG, JPEG, WebP, BMP, TIFF, GIF, APNG, animated WebP, TGA and PNM | Reports format, size and color from the header |
| QOI, ICO, ICNS and PSD | Gives the same refusal as a conversion |

For an animated file, `inspect` also reports the frame count without decoding the frames, for example for a GIF of 500 full-size frames. A conversion of the same file still gives the refusal.

With `--sheet`, which selects a frame counted from 0, `inspect` of a GIF, APNG or animated WebP above the limit gives the same refusal as a conversion for every frame after the first. `--sheet 0` reports from the header.

An image that the [size limits of the header](#input-images) refuse, such as one above 32,768 px on an axis or above 1 GiB at 4 bytes per pixel, is refused by `inspect` in every format.

### Measured peak memory

Peak RSS of `convert` to PNG at the 1 GiB limit, in MB:

| Megapixels | RGB8, one strip | RGB8, 16-row strips | RGB16, one strip | RGB16, 16-row strips | Gray8, 16-row strips | GIF, 8-bit palette |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 10 | 70 | 70 | 147 | 146 | 32 | 137 |
| 20 | 127 | 125 | 280 | 280 | 51 | 260 |
| 30 | 184 | 184 | 414 | 414 | 70 | 384 |
| 40 | 242 | 242 | 547 | 547 | 89 | 508 |
| 50 | 299 | 299 | 681 | 681 | 108 | 632 |
| 60 | 356 | 356 | 813 | 814 | 127 | 756 |
| 70 | 413 | 413 | 948 | 948 | 146 | 880 |
| 80 | 470 | 471 | 1081 | 1081 | 164 | 1004 |
| 90 | 528 | 527 | refused | 1213 | 184 | refused |
| 100 | 585 | 585 | refused | 1348 | 203 | refused |

The columns with strips are TIFF files. Three further measurements:

- A 7,360 × 4,912 16-bit RGB TIFF written as one strip converts and inspects at a peak of 496 MB.
- An 8,000 × 8,000 8-bit RGB TIFF in one strip converts at 379 MB.
- An 8,000 × 6,000 GIF converts at 608 MB.

### Implementation and tests: decoder memory limit

- `iqleb-image/src/guard.rs` holds the limit and the advice. `DECODE_PEAK_MULTIPLE` is the multiple of 3.
- Every decode entry point clears the share recorded for the previous file on its thread, so the refusal of an encoder never uses the decoder charge of another file.
- `cli/tests/address_space_budget.rs` is the child-process test of the address-space limit on Linux.
- `cli/tests/image_other_decoder_limits.rs` covers batches under `--jobs` and under `ulimit -v`.
- `cli/tests/image_decoder_layout_advice.rs` checks the advised budget for each TIFF sample layout.
- `cli/tests/image_jobs_advice.rs` converts batches of four BMPs and of four TIFFs at the advised budget and is refused at 4 MB less. It covers a batch held to one job by its budget, more jobs at the advised budget, and the PNG encoder as the refusing stage.

## Decoder charge by format

Every format has the same [decoder memory limit](#decoder-memory-limit). What differs is the charge compared with it. One rule chooses the charge, from the peak RSS of `convert` to PNG divided by the decoded size:

- A format whose peak is at most 3 times its charge is charged its decoded size, or for an animation the figure in its own section. TIFF, GIF, APNG and animated WebP are charged this way, and a TIFF also for its largest strip or tile.
- A format whose peak is higher is charged its decoded size times its multiple over 3, rounded up to the byte. Each multiple is above the largest one measured. PNG, JPEG, still WebP and BMP are charged this way.

| Format (decoded bytes per pixel) | Peak ÷ decoded size, single job | `--jobs 4`, per file | Charge |
| --- | --- | --- | --- |
| PNG, 8-bit, all color types, Adam7 (1 to 4) | 3.4 to 3.75 | 3.0 to 3.2 | 4.0 / 3 of the decoded size |
| PNG, 16-bit, all color types, Adam7 (2 to 8) | 4.4 to 4.56 | 3.8 to 4.0 | 4.6 / 3 of the decoded size |
| JPEG, baseline and progressive, gray, 4:2:0 and 4:4:4 (1 or 3) | 3.36 to 3.75 | 3.1 to 3.2 | 3.9 / 3 of the decoded size |
| WebP, still, lossy, lossy with alpha, lossless (3 or 4) | 1.8 to 3.8 | 2.9 to 3.0 | 3.9 / 3 of the decoded size |
| BMP, 24 and 32 bits (3) | 3.42 to 3.49 | 3.0 to 3.1 | 3.6 / 3 of the decoded size |
| APNG, 8-bit, gray, RGB, RGBA (16 + decoded bytes per canvas pixel) | 0.82 to 0.86 | 0.78 to 0.80 | the figure in the first column |
| APNG, 16-bit, gray, RGB, RGBA (16 or 18 per canvas pixel) | 1.78 to 1.84 | 1.46 to 1.63 | the figure in the first column |
| Animated WebP (12 per canvas pixel, 15 with a lossy alpha frame) | 0.97 to 1.05 | 0.70 to 0.73 | the figure in the first column |

For an APNG and an animated WebP, the peak is divided by the figure in the first column.

These formats have a charge but no measured multiple on this page:

| Format | Charge |
|---|---|
| TGA, PNM | The decoded size |
| QOI | The decoded size: 3 bytes per pixel for RGB, 4 for RGBA |
| Bitmap in an ICO | 4 bytes per pixel |
| PNG in an ICO or ICNS | The charge of a PNG of the same color type |
| PSD | The working memory in [Photoshop limits](decoders-and-beta-formats.md#photoshop-limits) |

The decoded size of a BMP is width × height × the bytes of its decoded color type. That is 3 for a 24-bit and for a 32-bit BMP, because the unused alpha byte is dropped.

### How the multiples were measured

- The measurements use a release build without an address-space limit, and cover every color type and depth that Iqleb reads.
- The images hold uniformly random pixels, written in code or with Pillow. Random pixels are the worst case, because the PNG that is written back holds as much as the decoded image. Flat or structured content does not, so a measurement on such content reads lower.
- The multiple falls with size, because a fixed overhead of tens of megabytes weighs less on a large image. The figures are for images of 30 megapixels and larger, where a limit of a few hundred megabytes puts them.
- `--jobs 4` gives the peak RSS of one process converting four files, divided by four.
- An APNG or an animated WebP of 100 megapixels is charged more than 1 GiB (2.0 GB for RGBA8 and 1.6 GB for RGBA16 as an APNG, 1.2 GB as a WebP) and is refused whatever the budget. The largest canvases that fit were measured instead.

### Largest still images at a limit of 512 MiB

A limit of 512 MiB is that of a 1.5 GiB budget, and that of the library without a budget. One pixel more each way than the largest square is refused.

| Format | Largest decoded size | Largest square that converts |
|---|---|---|
| PNG, 16-bit | 334 MiB | 6,615 × 6,615 (RGBA) |
| JPEG | 394 MiB | 11,732 × 11,732 |
| WebP, still | 394 MiB | 10,160 × 10,160 (RGBA) |
| BMP | 427 MiB | 12,211 × 12,211 (24-bit) |

At the same limit, an 8-bit PNG converts up to 384 MiB decoded.

With a budget, the same boundary holds at the charge. For a 1,000 × 1,000 JPEG, WebP or 16-bit RGBA PNG, a budget of three times the charge converts, and three bytes less is refused.

At a limit of 1 GiB, a JPEG of 14,000 × 14,000 (560.8 MiB decoded, charged 729.0 MiB) converts.

### GIF input

A GIF is charged for three things:

- 4 bytes per canvas pixel that are reserved for the decoder;
- 4 bytes per canvas pixel for the previous canvas;
- 4 bytes per pixel of the largest frame.

A frame that covers the canvas is therefore charged 12 bytes per canvas pixel in all. A smaller frame is charged 8 bytes per canvas pixel plus its own pixels.

| Largest frame | At 512 MiB | At 1 GiB |
|---|---|---|
| Covers the canvas | About 44.7 megapixels: 6,688 × 6,688 converts, 6,689 × 6,689 is refused | Up to 89.5 megapixels |
| Much smaller than the canvas, such as 1 × 1 | Up to 8,191 × 8,191 (about 67.1 megapixels) | Up to 134.2 megapixels |

- A 7,000 × 7,000 canvas that holds one 1 × 1 frame converts at 512 MiB. An 8,192 × 8,192 canvas is refused even with such a frame, because the pixels of the frame count too.
- An interlaced frame has no further charge: decoding in `inspect` and `convert`, and the header read before a conversion, hold it to the same limit. Above the limit, `inspect` reports from the header; see [What `inspect` reports for a refused image](#what-inspect-reports-for-a-refused-image). Its frame buffer and its deinterlaced copy are covered by the share for the previous canvas.
- The charge comes from the frame descriptors, before any frame is decoded.
- A canvas above the limit is refused with the `needs more memory` message, never with `isn't valid`.

Frames are counted by walking the frame descriptors, without decoding or compositing pixels. A small file with thousands of tiny frames on a large canvas is counted in milliseconds, and only a conversion that selects frames decodes them.

### APNG

The APNG decoder holds a reserved copy of the canvas, the composed canvas and each frame while it is decoded. A canvas is refused when it has more pixels than the decoder limit divided by the bytes per canvas pixel:

| APNG | Bytes per canvas pixel | Largest canvas at 512 MiB |
|---|---|---|
| 8-bit gray | 17 | 31.6 megapixels |
| 8-bit gray with alpha | 18 | 29.8 megapixels |
| 8-bit RGB | 19 | 28.3 megapixels |
| 8-bit RGBA | 20 | 26.8 megapixels (5,182 × 5,182) |
| 16-bit gray, gray with alpha and RGBA | 16 | 33.6 megapixels (5,792 × 5,792) |
| 16-bit RGB | 18 | 29.8 megapixels (5,461 × 5,461) |

For an 8-bit APNG, the figure is 16 plus the decoded bytes per pixel. Iqleb decodes each frame of a 16-bit APNG at 16 bits, widens it and reduces it to 8 bits. `inspect` and `convert` both check a 16-bit canvas before any frame is decoded. Above the limit, `convert` refuses it and `inspect` reports from the header; see [What `inspect` reports for a refused image](#what-inspect-reports-for-a-refused-image). At 512 MiB, a 5,000 × 5,000 16-bit RGBA canvas converts.

An APNG above the limit gets the same `needs more memory` message as a GIF, never `isn't valid`.

Unlike for a GIF, `convert` and `inspect` count the frames of an APNG by decoding each frame. When the limit refuses the canvas, `inspect` reports the count that the file declares.

### Animated WebP

`inspect` and `convert` both check an animated WebP before its frame decoder is built. Above the limit, `convert` refuses it and `inspect` reports from the header; see [What `inspect` reports for a refused image](#what-inspect-reports-for-a-refused-image). The charge is the measured peak of the canvas, the composed frame and the decoded frame:

| Animated WebP | Bytes per canvas pixel | Largest canvas at 512 MiB |
|---|---|---|
| No frame is lossy with an alpha chunk | 12 | About 44.7 megapixels (6,688 × 6,688) |
| A frame is lossy with an alpha chunk | 15 | About 35.8 megapixels (5,982 × 5,982) |

A 140-byte animation with an 11,585 × 11,585 canvas is therefore refused at 512 MiB. At 12 bytes per canvas pixel, its charge is 1,536 MiB, three times that limit.

Frames are counted by walking the chunks, without decoding. With `--page all --jobs N`, an animated WebP runs at most `floor(limit / charge)` workers at once, which is one for a canvas above half the limit. The output is the same as with `--jobs 1`.

### TIFF

A TIFF is charged its decoded size plus its largest strip or tile as stored in the file. The decoded size is width × height × bytes per decoded pixel: 3 for 8-bit RGB, 6 for 16-bit RGB. The strip or tile must fit in what the decoded size leaves free, so the way the file is stored matters:

| RGB TIFF | 8-bit at 512 MiB | 16-bit at 512 MiB | 8-bit at 1 GiB | 16-bit at 1 GiB |
|---|---|---|---|---|
| Strips of a few rows | 179 megapixels | 89.5 megapixels | 268 megapixels | 179 megapixels |
| One uncompressed strip | 89.5 megapixels | 44.7 megapixels | 179 megapixels | 89.5 megapixels |

A file in strips of a few rows needs only its decoded size, and the same picture in one uncompressed strip needs double. A compressed strip needs less. The figure of 268 megapixels is the [largest size a header may declare](#decoder-memory-limit), which applies before the charge does.

#### TIFF layouts that Iqleb decodes itself

Iqleb decodes some sample layouts itself. A page in one of them is charged what that decoding holds at once. In this table, B is the number of bits per sample:

| Layout | Charge in bits per pixel |
|---|---|
| Palette | B (the index) + 24 |
| Packed gray | B + 8 |
| Integer gray | B + 16, or B + 8 when B is 8 |
| Gray with alpha | 2 × B |
| RGBA with associated alpha | 4 × B, or 8 × B when stored in planes |
| RGB with extra samples | (samples + kept samples) × B |
| CMYK with extra samples | (samples + 3) × B |
| Floating-point gray, RGB and RGBA | The larger of two figures: the samples together with their copy widened to 32 bits, and the 32-bit rebuilt pixel (128 bits for gray and RGBA, 96 for RGB) |
| Floating-point RGB with extra samples | The larger of (samples + kept samples) × B and the kept samples together with their widened copy |
| JPEG-compressed 8-bit YCbCr | 48 |

For RGB with extra samples, integer or floating-point, the kept samples are the three colors, and the first extra sample when it is alpha. Floating-point samples that already have 32 bits are not widened, and count once.

### Tests of the decoder charge

- `iqleb-image/tests/decoder_limit_at_charge.rs` checks the largest squares at 512 MiB and one pixel more each way.
- `iqleb-image/tests/decoder_limit_edges.rs` checks the boundary at the charge with a budget.

## Output working memory

After an image is decoded and before the encoder allocates its own buffers, Iqleb charges the memory that writing it takes and refuses an image whose charge is above the limit. The charge is counted in bytes per pixel and includes the decoded image.

| Target | What is charged | Limit |
|---|---|---|
| WebP, PNG, BMP, TIFF | The charge in the [table by layout](#bytes-per-pixel-by-target-and-layout) | The whole memory cap |
| JPEG with `--max-size` | The decoded image and the [search buffers](#jpeg-with---max-size) | The whole memory cap |
| GIF | The charge in the [table by layout](#bytes-per-pixel-by-target-and-layout) | 512 MiB, whatever the memory cap |
| JPEG without `--max-size`, and every other target | Nothing | Only the [decoder memory limit](#decoder-memory-limit) applies |

The refusal has the same `needs more memory` message, error kind (`needs-memory`) and exit code (1) as a canvas that is too large to decode, and no file is written. For example:

- `writing a 8192×4096 L8 image as WebP needs 288.0 MiB of working memory, above the 200.0 MiB limit; IQLEB_MEMORY_BUDGET_MB=288 or more would allow it`
- `writing a 4096×2048 Rgb8 image as PNG needs 120.0 MiB of working memory, above the 100.0 MiB limit; IQLEB_MEMORY_BUDGET_MB=120 or more would allow it`

The refusal for GIF names no setting, because none raises its limit; see [GIF output](#gif-output).

The rules common to all charged targets are:

- An image whose charge is exactly at the limit converts, and one byte above is refused.
- The image is decoded first, so a refused run still peaks at the decoded image, and a canvas above the limit is decoded before it is refused.
- With `--page all`, each frame is charged on its own, because each is encoded on its own.
- The check does not change the output of an image that fits: its bytes are the same whatever the limit.

### The memory budget as the limit

For WebP, PNG, BMP, TIFF and JPEG with `--max-size`, the limit is the whole memory cap; see [Decoder memory limit](#decoder-memory-limit) for its value.

- It is not a third of the cap. The charge is the encoder's own peak, and the decoder's multiple of 3 does not apply to it.
- It is not one job's share of the cap. A job whose charge fits the whole cap is admitted, and the scheduler runs it alone or beside as many jobs as the cap holds. This check of the encoder therefore admits under `--jobs N` what it admits for a single job, and the jobs run one after another when they cannot share the cap. The decoder limit can still refuse an image under `--jobs`; see [Several files at once](#several-files-at-once).
- The library used on its own, without a budget, keeps 512 MiB.

### Address-space limits for encoding

On Linux an address-space limit (`ulimit -v`) adds a second check for WebP, PNG, BMP, TIFF and JPEG with `--max-size`: the charge must fit in that limit minus 256 MiB. If it does not, the image is refused and the message advises raising `ulimit -v`. `--jobs` divides the limit between the files that convert at once before the 256 MiB are subtracted. GIF output has no such check.

WebP adds an allowance for the encoder's output buffer to the charge in this check: a byte per channel and one more per pixel. Incompressible pixels make that buffer large enough to abort the process when only the charge fits in the address-space limit. With the allowance, Iqleb refuses such an image before the process can abort.

The output size is not known before encoding, so the allowance assumes that the output could be incompressible. Under an address-space limit, an image whose charge fits but whose charge plus allowance does not is refused before encoding even when it would have compressed well. For a single file, the advised `ulimit -v` value converts it.

For each layout, the limits that refuse an image only because of the allowance run from the charge plus 256 MiB up to the charge plus the allowance plus 256 MiB. The width of that band is the channel count of the decoded layout plus one, and is the same at 16 bits and for floating point:

| Decoded layout | Allowance in bytes per pixel |
|---|---|
| Gray | 2 |
| Gray with alpha | 3 |
| RGB | 4 |
| RGBA | 5 |

The allowance is the resident growth of an incompressible image and a lower one would let the process abort. Without an address-space limit the allowance does not apply, and every image that the budget check admits converts.

The PNG charge already covers the compressed output of incompressible pixels, so PNG has no separate allowance. BMP, TIFF and JPEG with `--max-size` have none either.

### Bytes per pixel by target and layout

The PNG, BMP, TIFF, WebP and GIF columns are charges, in bytes per pixel with the decoded image included. The JPEG column is a measurement, not a charge: a JPEG encode without `--max-size` streams its pixels and stays at the decoded image, so it is held to the decoder limit's reservation only.

| Decoded layout | PNG charge | JPEG | BMP charge | TIFF charge | WebP charge | GIF charge |
|---|---|---|---|---|---|---|
| 8-bit gray | 5 | 1 | 1 | 1 | 9 | 6 |
| 8-bit gray with alpha | 9 | 2 | 6 | 6 | 10 | 7 |
| 8-bit RGB | 15 | 3 | 3 | 3 | 11 | 8 |
| 8-bit RGBA | 23 | 4 | 4 | 4 | 8 | 9 |
| 16-bit gray | 11 | 2 | 3 | 2 | 10 | 7 |
| 16-bit gray with alpha | 27 | 4 | 8 | 12 | 12 | 9 |
| 16-bit RGB | 38 | 6 | 9 | 6 | 14 | 11 |
| 16-bit RGBA | 42 | 8 | 12 | 8 | 16 | 13 |
| 32-bit float RGB | 50 | 12 | 15 | 12 | 20 | 17 |
| 32-bit float RGBA | 58 | 16 | 20 | 16 | 24 | 21 |

A floating-point image that holds a NaN is held twice, which adds its own bytes per pixel again. TIFF is the exception, because it writes the floating-point samples as they are.

The peaks were measured by encoding one image of 2,048 × 2,048 pixels with a counting allocator, the decoded image included and the output discarded. Each figure is the worst of zero pixels, uniform noise, noise with noisy alpha, a gradient, a four-color image and a tiled pattern.

### WebP

WebP has only a lossless encoder; there is no lossy WebP output. Writing WebP holds the decoded image, an 8-bit RGBA copy of it (none for an 8-bit RGBA image) and the encoder's own copy of that RGBA data. The charge is therefore the bytes per pixel of the decoded color type, plus 4 unless it is 8-bit RGBA, plus 4.

The encoder also builds its whole output in memory before the first byte reaches the file, as up to three times the output size while that buffer grows. That part is not charged, because it follows the size of the compressed output and so of the file, and a small file cannot make it large.

- For flat pixels the output buffer is a few kilobytes, so the allocator-measured peak of the encode is the charge to within a byte per pixel. The resident peak of a whole conversion is that plus the process baseline of about 12 MiB, which made it 1.005 to 1.24 times the charge across the layouts and source formats measured.
- For incompressible pixels the peak is above the charge by that buffer: at most 12 bytes per pixel counted by the allocator, and about one byte per channel resident.

### PNG

The PNG charge is a bound that does not depend on the pixels. The encoder holds its compressed output and its filter and compression buffers, so incompressible pixels cost the most and flat ones almost nothing. The charge is the worst measured over flat, gradient and uniform-noise images at every [`--png-preset`](encoding-and-color.md#png-encoding-presets---png-preset), in square, wide and tall shapes, rounded up.

### BMP and TIFF

BMP and TIFF are charged the decoded bytes per pixel plus the converted copy that they make first. An image in gray with alpha is expanded to RGBA, and BMP also narrows 16-bit and floating-point samples to 8 bits. A layout with no converted copy is charged only its decoded bytes, so this check never refuses such a layout when the decoder admitted it.

### JPEG with `--max-size`

Writing a JPEG with [`--max-size`](encoding-and-color.md#target-file-size-for-jpeg---max-size) searches for the largest quality that fits by encoding again and again into a buffer that it keeps. Whatever the layout, it is charged the decoded bytes per pixel plus the smaller of:

- 13 bytes per pixel
- five times the `--max-size` limit

The second figure covers the buffer that holds the best output and the buffer under construction, each possibly twice its content while it grows.

### GIF output

Writing GIF holds the decoded image, one 8-bit RGBA copy of it for the quantizer (an RGB image is expanded to RGBA too) and an index buffer of 1 byte per pixel. The charge is therefore the bytes per pixel of the decoded color type plus 5.

The encoded bytes are written to the file as the encoder produces them, so the output is not held a second time, and the peak is the quantizer's, not the output stage's. The quantizer's fixed tables add about 0.8 MB to the measured peak whatever the size, so the charge is the peak to within that constant. An incompressible RGB or RGBA image of 2,048 × 2,048 pixels measures 5.19 bytes per pixel above the decoded image with the counting allocator.

An image above the 512 MiB limit is refused with a message that ends, for example:

`writing a 32768×8192 L8 image as GIF needs 1.5 GiB of working memory`

It gives no `IQLEB_MEMORY_BUDGET_MB` or `ulimit -v` value, because no setting raises this limit. Only a smaller image, or another target, fits.

The limit is reached at these sizes, and an image at the limit converts:

| Decoded layout | Megapixels |
|---|---|
| 8-bit gray | 89.5 |
| 8-bit gray with alpha | 76.7 |
| 8-bit RGB | 67.1 (8,192 × 8,192) |
| 8-bit RGBA | 59.7 |
| 16-bit RGB | 48.8 |
| 16-bit RGBA | 41.3 |
| 32-bit float RGBA | 25.6 |

### What the scheduler reserves

The header does not name the color type, so for PNG, WebP, BMP and TIFF the scheduler reserves the charge of floating-point RGBA, the largest of all layouts, for each header pixel. Jobs for these targets whose encodes cannot fit the memory cap together therefore do not run together. Every other target keeps the decode estimate.

| Target | Bytes reserved per header pixel |
|---|---|
| PNG | 58 |
| WebP | 24 |
| BMP | 20 |
| TIFF | 16 |
| JPEG and every other target | 4 |

A JPEG job keeps the decode estimate because its `--max-size` charge is checked by the encoder only.

## Damaged and misnamed files

An image file that is empty, cut short, damaged or named wrongly is refused with a sentence that says which.

| File | Refusal |
|---|---|
| Zero bytes long | `empty-input` (`contains no data to convert`), like every other zero-byte input |
| Ends before its decoder has what it needs | `'photo.bmp' isn't valid — expected BMP: the file is truncated or empty` |
| Complete, but the decoder cannot read it | `'photo.png' isn't valid — expected PNG: the PNG data is damaged` |
| A PNG critical chunk with a wrong checksum | `'photo.png' isn't valid — expected PNG: the checksum (CRC) of the IDAT chunk does not match its data; the file is damaged` |
| Holds another image format | `'photo.jpg' isn't valid — expected JPEG: the file holds WebP data; rename it to .webp` |

### Damaged files

A complete file that the decoder cannot read is refused with one sentence per format family, whatever the decoder says. The sentence holds the format's name, such as PNG, JPEG, GIF, BMP, WebP or TIFF, and the detail tag is `image-damaged`. The decoder's own text is never shown. A bit-flipped LZW strip, a damaged Huffman table, a bad chunk length and a damaged complete WebP all use this sentence and tag.

The sentences that Iqleb's own checks write keep their text, without the decoder's `Format error decoding <format>:` prefix, and take the same tag:

- the truncation wording, `the file is truncated or empty`
- the sentence for an image with a width or height of 0
- the sentence for a [multi-scan sequential JPEG](jpeg-bmp-and-tiff.md#multi-scan-sequential-jpeg)
- a TIFF directory that lists a tag twice
- a GIF whose logical screen is empty
- a BMP whose pixel data starts inside its tables

An error of the operating system stays a read failure.

### Truncated files

Besides an end of file that the decoder reports, these files are refused with the truncation wording:

- a JPEG cut inside its quantization or Huffman tables
- a JPEG with no end-of-image marker
- an animated WebP shorter than its RIFF size
- a WebP whose RIFF size is larger than the file and whose decoder reports `Corrupt bitstream` or `An expected chunk was missing`
- a TIFF page whose decoder reports corrupt data (`invalid code in LZW stream`) while a strip or tile is declared past the end of the file
- a JPEG-compressed TIFF page whose strip or tile is declared past the end of the file

The WebP and TIFF cases need the file itself, because their decoders report a cut file and a damaged one with the same text. A JPEG-compressed TIFF page is refused even though its decoder reports no error, because that decoder fills the missing rows with mid-gray. The other TIFF compressions are decided by their decoder, so a cut inside tile padding or after the last byte that a strip needs still converts.

A JPEG cut inside the two length bytes of an `APPn` segment (a few cut points in the first 25 bytes of a file) is refused as `the JPEG data is damaged`. A damaged complete file reports it identically, and the two are not told apart.

The completeness of a JPEG cannot be proven, so a JPEG without its end marker is refused, not converted with a note.

### Files that lack only their end

A PNG or BMP that lacks only its end is accepted, because every pixel is present and the last bytes of the file prove that nothing but the end is missing. A GIF follows the same rule at block boundaries. `convert` and `inspect` read such a file like a complete one and add no note about the missing end.

| Format | Accepted when it lacks only |
|---|---|
| PNG | Its `IEND` chunk, or the rest of an `IEND` that it ends inside |
| BMP | The 1 to 3 padding bytes of its last row |
| GIF | Its trailer byte |

For PNG and BMP, the decoder first reports the end of the file. Iqleb then supplies the missing end bytes in memory and decodes again, so a complete file pays nothing. The pixels equal what libpng and Pillow read.

#### PNG and BMP

A PNG qualifies only when the file ends in one of two places, and the image data must then be complete for its `IHDR`:

- on a chunk boundary after an `IDAT` or `fdAT` chunk
- inside an `IEND` whose bytes so far are correct

An animated PNG follows the same rule for its last frame.

These files are refused as truncated:

- a PNG cut inside an `IDAT` chunk
- a PNG cut between `IDAT` chunks before the zlib stream ended
- a PNG cut inside `IHDR`
- a BMP that lacks any pixel byte
- an RLE BMP cut before its end-of-bitmap code

#### GIF without its end

A GIF is accepted without its trailer byte only when both conditions hold:

- the file ends exactly between two blocks, after at least one complete frame
- no graphic control extension is waiting for its image or for a plain text extension

An end after a frame's last data sub-block, or after a comment or application extension that follows a frame, therefore still reads every complete frame.

A graphic control extension can apply to an image or to a plain text extension, so a complete plain text extension after it satisfies it. One followed by a comment, application or unregistered extension still waits.

A GIF that ends anywhere else after the first frame is refused as truncated by `inspect` and by `convert`, and the frames before the end are not read as a shorter animation. The exception is `--page N` to an image format, which reads only up to frame N; see [GIF cut before its end](decoders-and-beta-formats.md#gif-cut-before-its-end). The refusal covers an end in any of these places:

- inside a graphic control, comment or application extension
- inside an image descriptor or a local color table
- inside a data sub-block length or the pixel data
- right after a graphic control extension

### PNG checksums

A PNG whose critical chunk (`IHDR`, `IDAT` and the other critical chunks) has a stored checksum that does not match its data is refused as `invalid-data`. The sentence names the chunk. `convert`, `inspect`, `--page all`, `--verify` and standard input behave alike. The detail tag is `image-chunk-checksum` (field `chunk`), so the desktop app words the refusal in its own languages instead of showing decoder text.

A wrong checksum in an ancillary chunk (`tEXt`, `pHYs`, `gAMA`) still converts.

The zlib checksum (Adler-32) that ends the compressed `IDAT` (and APNG `fdAT`) stream is verified for every PNG: interlaced, 16-bit, palette and animated alike. A mismatch is refused as `invalid-data` with `the PNG data is damaged` and the detail tag `image-damaged`, which matches libpng and Pillow. PDF `/FlateDecode` image and content streams skip the Adler-32 check on purpose.

Any other damaged chunk header (a wrong chunk length, an unrecognized critical chunk, a chunk before `IHDR`) is refused as `the PNG data is damaged` with the tag `image-damaged`, like every other decoder failure. The decoder's own description of a chunk (`ChunkType {` and its fields) is never shown.

### Mismatched extensions

The extension chooses the decoder, never the content. When decoding fails and the file's first 16 bytes are the signature of a different image format, the refusal names the real format. The signatures known are PNG, JPEG, GIF, BMP, TIFF including BigTIFF, WebP, PNM, QOI, ICO and ICNS.

The check reads those bytes only after a decode has failed, so valid files cost nothing. A file with no known signature keeps the plain `isn't valid — expected JPEG` refusal. From standard input the hint reads `pass --from webp`.

Iqleb does not decode by signature: renaming the file is the way forward.

## Dimension limits

### Input images

Every input image is read only up to 32,768 px on each axis, in every frame or page. This covers PNG, JPEG, BMP, TIFF, WebP, GIF, TGA, PNM, QOI, ICO and ICNS, and also PSD and the preview of a camera RAW file. An image of exactly 32,768 px still converts.

Iqleb reads the dimensions from the header, without decoding a pixel, and refuses a larger image whatever its pixel count:

`'strip.png' is 40,000 px wide; Iqleb reads images at most 32,768 px wide and tall`

The sentence says `tall` when the height is the one over, and names the width first when both are. `convert`, `inspect`, `--verify`, `--page all` and the desktop preview give the same message. It is a `needs-memory` refusal with exit code 1, like a refusal by the memory limits.

A PNG or BMP is checked from the dimensions that its first bytes declare, before the decoder opens it. A width or height past the decoder's own ceiling therefore gets this message too, not the decoder's wording: a BMP above 65,535 px stored bottom-up or top-down, or a PNG declaring 2,147,483,647 px.

An image within both axes is refused with the memory wording instead when one of these holds:

- It declares more than 1 GiB of RGBA8 pixels.
- It needs more than the [decoder memory limit](#decoder-memory-limit).

### A width or height of 0

A BMP, QOI, PNG or TIFF with a width or height of 0 is refused as invalid data, exit code 1, and so is a GIF whose canvas is empty. It is not a memory refusal. A BMP is refused from its first bytes:

`'w0.bmp' isn't valid — expected BMP: it declares a width of 0 px (0×4)`

The sentence says `height` when the height is the zero one, and names the width first when both are 0. `convert`, `inspect` and the desktop preview behave alike. A negative height is a top-down BMP, not an empty one.

The other four formats give this detail:

| Format | Detail of the refusal |
|---|---|
| QOI | The same sentence as for a BMP, with `expected QOI` |
| PNG | `the PNG data is damaged` |
| TIFF | `the TIFF data is damaged` |
| GIF | `the logical screen is empty`, only when the frames do not widen the canvas: a GIF canvas grows to cover its frames |

### WebP output

WebP output is limited to 16,383 px on each side. Iqleb reads the input header before decoding and refuses a larger image:

`'panorama.jpg' isn't valid — expected an image at most 16,383 px wide and tall to write as WebP: it is 20000×2000 px`

A TIFF's header is read through the same page reader that decodes it, so palette, 2-bit and 4-bit grayscale and YCbCr pages get the check too.

## Implementation and tests

- `iqleb-image/tests/gif_encode_memory.rs` measures the peak of the GIF encoder with the counting allocator and compares it with the charge. `iqleb-image/tests/gif_encode_limit_ignores_budget.rs` checks that a larger memory budget does not raise the 512 MiB limit.
- `iqleb_image::decode_failure_text` and `iqleb_image::damaged_text` give the truncation wording to an end-of-file I/O error, to the GIF decoder's `Unexpected End of File` and to the JPEG decoder's `Not enough bytes` read error. They match on the error type where the crate exposes one, and on the decoder's stable sentence for JPEG, whose error type is not a direct dependency.
- The WebP and TIFF cases that need the file itself are decided where the failure is built.
