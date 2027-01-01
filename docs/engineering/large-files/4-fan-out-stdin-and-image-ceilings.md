# Large files: fan-out, staged standard input and image ceilings

This page explains how Iqleb keeps three kinds of work within bounds: converting every sheet of a workbook in one run, converting standard input, and decoding and encoding images. It also records the heap caps of the wide-table tests.

## Fan-out over many sheets

`--sheet all` runs one conversion job per sheet. Opening the workbook again in every job would parse the ZIP central directory (several times), the `xl/workbook.xml` sheet list and the relationship part each time. Each open costs time proportional to the sheet count, so the whole fan-out would cost time proportional to its square. Most of that is system time, because the ZIP reader seeks and reads once per entry on every open.

`iqleb_core::share_archives` avoids this. For the length of one fan-out it keeps the parsed ZIP index of a workbook open and stores these next to it:

- the sheet list
- the sheet-to-part map
- the workbook flags
- the shared-string table
- the styles table

Jobs read through positional reads on one shared handle, so they stay concurrent.

| One-cell sheets | Workbook opened by every job | Shared ZIP index |
| ---: | ---: | ---: |
| 500 | 1.4 s | 0.1 s |
| 1,000 | 5.1 s | 0.3 s |
| 2,000 | 18 s | 0.6 s |
| 4,000 | 70 s | 2.2 s |

The shared figures are for a build that still ran the five steps of the next section in every job.

### Work that runs once per input

Five more steps cost time proportional to the sheet count, which is not small at several thousand sheets. They also run once per input and are shared:

| Step | What is kept |
| --- | --- |
| Scanning the central directory for the zip-bomb ceiling | The verdict, after a success only |
| Comparing every local entry name with the central directory | The verdict, after a success only |
| Scanning the workbook parts for element depth | The verdict, after a success only |
| Lowercasing the entry names to sniff the format | The sniffed format |
| Providing the sheet list to each job | One shared allocation instead of a clone per job |

Because only a successful verdict is kept, every job refuses a package that fails one of the first three checks.

With these steps shared, the time of a fan-out is linear in the sheet count.

### Which workbooks a run shares

The CLI shares a workbook in two cases:

- The run splits it into two sheets or more.
- Reading its sheet list finds UTF-16 parts.

It shares a SQLite database when the run splits it into 64 tables or more.

A run shares at most 64 workbooks, so a run over many small inputs holds no extra file handles. Workbooks of 64 sheets or more are offered their slots first, so a run over many small workbooks still shares the wide ones. On Linux, a low open-file limit further reduces how many workbooks a CLI run shares; see [How many workbooks a run shares](../../reference/formats/tabular/workbook-limits.md#how-many-workbooks-a-run-shares).

### UTF-16 workbooks

A UTF-16 package is transcoded into a temporary UTF-8 copy. The copy made while the sheet list is read is kept for the run, and every sheet job shares it, whatever the sheet count. Measured on 4 CPUs with sheets of 4,000 rows:

| Sheets | Package transcoded by every job | Shared copy |
| ---: | ---: | ---: |
| 30 | 2.5 s | 0.5 s |
| 60 | 9.2 s | 0.8 s |
| 63 | 9.8 s | 0.9 s |

The copies live in the temporary directory until the run ends. There is at most one per shared workbook, so the disk held is bounded by 64 transcoded packages.

Reading the sheet list of a UTF-8 workbook finds no UTF-16 part, so no copy is kept.

### The desktop app

The desktop "All sheets" action and the SQLite "all tables" route share their input too. `convert_planned` calls `share_archives(&[])`, whose empty list creates a guard that holds no file yet. It then registers the input through that guard (a SQLite database also through `share_sqlite`) when the number of parts reaches the same thresholds as in the CLI:

- A workbook is shared when it has two parts or more.
- A SQLite database is shared when it has 64 parts or more.

The guard lives on the run's stack. The shared index, the stored sheet list and the transcoded copy are therefore released when the run ends, whether by success, error, cancellation or a panicking job.

The registry is keyed by path and holds only what the run itself shared, so two windows that convert different workbooks do not see each other's state.

Measured on 4 CPUs in the test profile:

| Workbook | Unshared | Shared |
| --- | ---: | ---: |
| 1,500 two-row sheets | about 79 s | 3 s |
| 100 sheets, UTF-16 | 204 s | 12 s |

### Which formats share the zip index

The registry holds the parsed ZIP index of any ZIP package. `.xlsx`, `.xlsm`, `.xlsb` and `.ods` workbooks of two sheets or more all register one, whatever their sheet count. For workbooks, the 64-part threshold only orders the slots.

Checked by parsing each format with 1, 63, 64 and 200 parts: the ZIP is parsed 5 to 7 times per run for 63 parts and more, whatever the count, against 10 to 15 times for one part.

Reading through the shared index differs by format:

| Format | Reads its parts through the shared index |
| --- | --- |
| `.xlsx`, `.xlsm` | Every job: sheet list, sheet-to-part map, flags, relationships, shared strings and styles |
| `.ods` | The manifest check for encryption; the parsed workbook is shared as for `.xlsb` |
| `.xlsb` | None: the normalizing rewrite and the calamine parse run once for the run and are shared as a whole workbook |
| `.xls` | None: it is not a ZIP and never registers an index; the parsed workbook is shared as for `.xlsb` |

An `.xlsx` whose ZIP index cannot be parsed registers no index either, so each job opens the file itself.

### Calling `share_archives` from a library

A library caller of `iqleb_core::share_archives` owns the returned guard and must drop it when its conversions end. The registry is global to the process and keyed by the exact path it was given:

- A second spelling of the same file, such as `book.xlsx` against its absolute path, does not share.
- An entry stays, with its open file handle, until the guard that registered it is dropped.

### The zip expansion check

The ZIP expansion check sums the declared uncompressed sizes of the entries that the ZIP library lists, the same entries the reader opens.

The library cannot list a workbook whose central directory is truncated, but the check is not skipped for it. It sums the uncompressed sizes of the records it can read, and refuses the workbook when that partial total passes the ceiling.

### A file that disappears during a run

A file that disappears between the sheet list and the sheet read is reported as an I/O error that names the file, as for any other read of a missing file. It is not reported as a read error.

### Counting ZIP parses in tests

The test hook behind the CLI test is `iqleb_core::archive_parses`, a hidden function that counts how often a path was parsed as a ZIP. It exists only in builds with debug assertions, so a release build carries no counter. A run that installs the guard parses a 64-sheet workbook a fixed few times. A run that does not install it parses the workbook once per job.

## Staged standard input

A pipe has no length to check in advance and no path to open. `iqleb convert -` therefore copies standard input to a temporary file and converts that file.

### The staging budget

The copy has a staging budget of 32 GiB per job, the same ceiling that applies to the declared total of an `.xlsx` archive. The budget is counted as the copy runs, not taken from a snapshot of the free space before it. A stream that reveals its size only as it arrives is therefore refused at the limit, not after it fills the disk. The refusal names the limit and the byte units.

`IQLEB_STDIN_STAGE_MAX_BYTES` overrides the budget with a positive byte count. A zero or unparseable value is refused with exit `2` and `error: IQLEB_STDIN_STAGE_MAX_BYTES must be a whole number of bytes greater than zero (got '0').`, as described under [Environment Variables](../../reference/cli/execution-and-planning.md#environment-variables).

### The temporary folder

Staging needs a writable system temporary folder (`TMPDIR`, or on Windows `TMP`, then `TEMP`). The copy is refused when that folder is missing, is not a folder, is read-only or fills up. The refusal names the folder and the operating system's reason. It tells the user to free space, make the folder writable or point `TMPDIR` at another folder, in the same words as the `.xlsx` temporary-folder refusal, or to pass the file as a path:

```
couldn't write standard input's temporary copy in the temporary directory
/nonexistent: No such file or directory (os error 2). Free space there, make it
writable, or point TMPDIR (TMP on Windows) at another folder, then try again.
Or pass the file as a path instead of standard input.
```

### Read and write failures

A failure to read standard input has its own message, `could not read standard input`. A failure to write the temporary copy is reported as the refusal above, with the operating system's own cause.

The copy is a loop and not a single `std::io::copy` for this reason. `std::io::copy` does not say which side failed, so a full disk would be reported as a problem with the pipe.

### Cleanup after a refusal

Any refusal, such as a stream over the budget, a closed pipe or a full disk, removes the partly written temporary file before it returns. The conversion has not opened its destination yet, so a refused staging leaves no output behind.

An interrupt (Ctrl+C, or SIGINT, SIGTERM or SIGHUP) is a refusal too. The copy loop checks for it before each chunk, and every 100 ms while it waits for one, so a pipe that sends nothing does not delay the stop.

Two cases differ:

- An interrupt that arrives after the last check, as standard input ends, is refused by the conversion that follows.
- The 100 ms check needs a separate thread that reads standard input. If that thread cannot be started, the loop notices an interrupt only when the next chunk arrives or standard input ends.

The file is removed in every case.

Only a hard kill, such as SIGKILL or a second Ctrl+C, skips the cleanup. The staged file is in the system temporary directory and is reclaimed with it.

## The image decode ceiling

The memory an image needs has almost nothing to do with its size on disk. The pixels are compressed, but the dimensions are a pair of integers in a header a few dozen bytes in, and the decoder believes them. A 57-byte PNG that declares 64000×64000 asks for a 16 GB buffer before a single scanline is read. This is the image family's version of the [decompression bomb](2-resource-admission-and-expansion-ceiling.md#the-expansion-ceiling-on-compressed-text), and it needs no compression trick at all.

Iqleb therefore checks an image from its header and refuses one that is too large with the `needs-memory` kind:

```
'panorama.png' needs more memory to convert than is safe to use — its header
declares 20000×20000 pixels (~1.5 GiB decoded) — above the 1.0 GiB safety
limit. Convert a smaller image instead.
```

Three limits apply together:

| Limit | Value | Checked against |
| --- | --- | --- |
| Pixel budget | 1 GiB | `width × height × 4` |
| Axis limit | 32768 pixels per axis | The width and height in the header |
| Decoder working memory | A third of the memory budget, up to 1 GiB; 512 MiB at a budget of 1.5 GiB. See [The image decoder limit](#the-image-decoder-limit) | The buffer the decoder needs |

The same guard checks the size of every image Iqleb reads. Unlike the workbook ceiling, no format escapes it.

### The pixel budget

The 4 in `width × height × 4` is RGBA8, the widest layout. The color type that the file declares is not consulted, because it is one more number the file chooses, and a grayscale claim costs nothing to write.

For scale, a 24-megapixel photograph is about 96 MB in RGBA8, an order of magnitude inside the limit.

### The axis limit

The axis limit is checked from the header before the codec decodes anything. It is past any real photograph or scan, and past the 16384 texture limit that most software treats as the practical maximum. It is strict: it refuses a 40000×1 strip whose pixel count would have been fine.

Because such a strip is no memory problem, this refusal does not use the memory wording. It names the file, the axis and the limit, for example `'strip.png' is 40,000 px wide; Iqleb reads images at most 32,768 px wide and tall`. It is still a `needs-memory` refusal, with the same kind and exit code.

The declared width and height of a PNG or BMP are read before the decoder opens the file. The decoders refuse some sizes on their own first: the BMP decoder at 65,535 px on a bottom-up image, and the PNG decoder at an absurd declared size. Reading the header first keeps the sentence and the kind the same, whichever limit would have tripped.

### Decoder working memory

This limit is charged against the buffer the decoder needs, which uses the file's real color type. It therefore stops a real allocation, where the pixel budget stops a declared one. Its refusal uses the `needs more memory` wording of the pixel budget.

### Memory used to encode

The three limits bound the decoded image. The encode that follows has its own charge, which is checked before the encoder allocates:

| Target | Charge checked against |
| --- | --- |
| WebP, PNG, BMP, TIFF, and JPEG with `--max-size` | The whole memory cap |
| GIF | The fixed 512 MiB working-memory limit, whatever the cap |

A target is charged when its encode peaks above twice the size of the decoded image in at least one color type. A JPEG without `--max-size` is not charged, because its encoder streams the pixels and the peak stays at the decoded image. The charges per color type are in [Bytes per pixel by target and layout](../../reference/formats/images/limits-and-memory.md#bytes-per-pixel-by-target-and-layout).

#### WebP output

Lossless WebP output is written as RGBA8 whatever the input layout, and the `image-webp` encoder makes its own RGBA8 copy of whatever it is given.

- An RGBA8 image is handed to the encoder without a further copy, so its encode adds 4 bytes per pixel.
- Any other layout is converted to RGBA8 once first. An 8-bit grayscale image holds its 1-byte buffer plus two 4-byte copies, about 9 bytes per pixel, at the encoder's peak. That is about 2.25 GiB of pixel buffers for a 16384×16384 grayscale image.

Encoding the native layout would avoid the first copy. Iqleb does not do that, because it changes the WebP bitstream and the color type that a later decode reports. Only a change in `image-webp` could lower the encoder's own peak.

Before it encodes, `encode` charges the image this working set (`webp_encode_bytes`):

- the decoded bytes per pixel
- plus 4 for the RGBA8 copy, unless the image is already RGBA8
- plus 4 for the encoder's own copy

That is 9 bytes per pixel for 8-bit gray, 11 for RGB and 8 for RGBA8. An image whose charge is above the whole memory cap is refused.

Under an address-space limit (`ulimit -v`), the check also requires an allowance for the encoder's output buffer to fit. This refuses some images that would have compressed well; see [Address-space limits for encoding](../../reference/formats/images/limits-and-memory.md#address-space-limits-for-encoding).

The scheduler reserves one charge per WebP job from the header, whatever the layout: 24 bytes per pixel. This is the floating-point RGBA charge, because the header does not name the color type. It has these effects:

- A reservation is never below the charge, so `-j N` cannot stack two such encodes inside a budget that holds only one.
- Several large gray or RGB WebP jobs run one after another. A batch can take up to about twice the wall time of a fixed reservation, at a lower peak.
- A single job larger than the budget is clamped to the budget in admission. The encode check refuses it when its charge is above the budget.

#### PNG, BMP, TIFF and capped JPEG output

PNG, BMP and TIFF output is charged the same way, as is a JPEG written with `--max-size`. `png_encode_bytes`, `bmp_encode_bytes`, `tiff_encode_bytes` and `capped_jpeg_encode_bytes` give the decoded bytes per pixel plus the encoder's working set.

- The PNG working set is a bound over incompressible pixels, because the encoder holds its compressed output.
- The capped JPEG buffers are bounded by both the pixel count and the `--max-size` limit.

For PNG, BMP and TIFF jobs the scheduler reserves the target's floating-point RGBA charge for each header pixel. Large batches of those targets therefore run fewer jobs at once, at a lower peak.

#### GIF output

GIF output is held to the 512 MiB working-memory limit before it is encoded, and is not only admitted against the budget. Like WebP, a GIF over its limit is refused before it is encoded, even when it would run alone. Unlike WebP, its limit is fixed and does not follow the memory budget.

The encoder quantizes the one RGBA8 buffer it owns in place. Besides the decoded image it holds that RGBA8 copy (4 bytes per pixel) and an index buffer (1 byte per pixel). The charge (`gif_encode_bytes`) is therefore `width × height × (source bytes per pixel + 5)`, with the source counted twice when a floating-point image holds a NaN. `encode` refuses an image whose charge is above the limit before any of those buffers exist.

Quantizing in place is what keeps the peak low. The alternative, which Iqleb does not use, copies the RGBA8 buffer a second time and, for transparency, builds an RGB copy and a second RGBA copy. The table compares the two:

| Layout | Iqleb's charge, bytes per pixel | Peak with the extra copies, bytes per pixel |
| --- | ---: | ---: |
| 8-bit gray | 6 | 10 (2,572 MiB for a 32,768 × 8,192 canvas) |
| 16-bit gray | 7 | 11 |
| RGBA8 | 9 | 13 |
| Transparent 16-bit RGBA | 13 | 20 |

`iqleb-image/tests/gif_encode_bytes.rs` pins the length and an FNV-1a hash of the GIF written for ten generated images:

- opaque RGB
- RGBA with fewer than 256 opaque colors (1,582 bytes)
- RGBA with transparent pixels and more than 256 opaque colors
- RGBA quantized without transparent pixels
- gray with alpha
- 16-bit RGBA
- four palette and bucket cases

An image with more colors than the palette holds (256, or 255 beside transparent pixels) is quantized by median cut, so five of the first six values depend on that quantizer. The value of the RGBA image with fewer than 256 opaque colors does not. In-place quantization writes the same bytes as quantizing a copy. An upgrade of the quantizer or of the `gif` crate legitimately changes the values: regenerate them then.

### Animations

An animation is budgeted against its logical canvas. Every frame is that size once it is composited, so one memory check covers all of them. Two checks keep a frame from being larger than the checked canvas:

- Iqleb composites WebP frames itself and refuses a frame rectangle that reaches outside the canvas.
- A lossy WebP bitstream also states its own size, and the decoder allocates that size before it compares it with the frame's rectangle or a still's canvas. Iqleb reads the size first and refuses one that differs.

#### Time to reach a frame

The canvas check bounds the memory of a frame, not the time. Reaching frame N composites every frame before it, so the work is also capped at 1,000,000,000 pixel copies (`MAX_ANIMATION_PIXEL_COPIES`), counted as (N + 1) × canvas. See [Animation Cost Ceiling](../../reference/formats/images/decoders-and-beta-formats.md#multi-page-and-animated-images---page).

Counting the frames of a GIF or WebP does not decode it: `inspect` reads frame descriptors and chunks without compositing pixels. Only an APNG frame count decodes each frame.

#### Converting every frame

Converting every frame, with `--page all` or in the desktop app, decodes the animation only once more. The worker that claims the animation decodes it in order. It hands each composited frame to an idle worker that waits on a rendezvous channel, or converts the frame itself when no worker is waiting.

Frame N therefore never decodes the frames before it again, and memory stays flat: at most one decoder and one frame per worker, under the ceilings above.

If that decode stops early, the remaining frames are converted one at a time. They report the same errors a single `--page N` would.

#### Animated WebP

An animated WebP is charged for its decode before its frame decoder is built, because the canvas, the composed frame and the frame being decoded are all live at once. Measured on a release build with a 2-frame animation:

| Case | Peak, bytes per canvas pixel |
| --- | ---: |
| Lossless frame | about 8.2 |
| Lossy frame | 11.5 |
| Lossy frame with an `ALPH` alpha chunk | 14.8 |
| `inspect`, which decodes the first frame through the `image` crate | 10 to 12 |

The rest of the memory of a conversion is the output encoder.

Iqleb charges 12 bytes per pixel, or 15 when any frame is lossy with alpha, against the decoder limit (`animated_webp_decode_bytes`). At a decoder limit of 512 MiB it refuses these canvases:

| Animation | Refused above |
| --- | --- |
| No lossy frame with alpha | 44.7 megapixels (6,688 × 6,688) |
| A lossy frame with alpha | 35.8 megapixels (5,982 × 5,982) |

`convert` refuses such a file with the `needs more memory` message, before any pixel is allocated, so a refused file stays small in memory. `inspect` [reports it from the header](#what-inspect-does-when-the-limit-refuses).

#### How many frames run at once

`--page all --jobs N` fans the frames of one file out to N workers, and each holds a decoded frame while it converts it. The number of workers is limited by what fits together, and is never below one:

| Input | Workers at most |
| --- | --- |
| Animated WebP, APNG | `floor(decoder limit / charge)`, where the decoder limit is a third of the budget (512 MiB at a budget of 1.5 GiB) |
| GIF, multi-page TIFF | `budget / (24 bytes × pixels)` |

The fan-out peak therefore stays within the budget. A canvas that fits only once is decoded and converted serially. The output files, their bytes and their order are the same as with `--jobs 1`.

Other files in the same batch run under that limit too while such a file is in it.

### Multi-page TIFF

The pages of a multi-page TIFF are independent primary image-file directories. Iqleb walks the whole directory chain to count them. It applies the same dimension check to every page, from the width and height in the page's directory, so a valid first page cannot hide an unsafe or broken later one.

Counting neither allocates page pixels nor needs a decoder for a page's color layout or compression. A page that Iqleb can't decode is still counted, and only converting that page fails. This holds even when that page is the first and its directory can't be parsed.

Selecting page N walks the chain to page N and decodes only that page, under the decoder-memory limit.

`--page all` walks the chain once. The worker that claims the TIFF decodes each page in order from its own directory and hands it on through the same rendezvous channel as the frames of an animation. Page N therefore never walks the pages before it again. A page that can't be decoded is handed on as its own error, and the walk continues. The whole document is never held in memory: there is at most one decoded page per worker, under the same limits.

### Metadata that is not carried across

An image conversion does not carry EXIF metadata across. The rotation tag is applied to the pixels, so a photo shot in portrait is written the right way up and not on its side. The resolution is carried to the formats that can store it; see [Resolution (DPI)](../../reference/formats/images/encoding-and-color.md#resolution-dpi). Everything else in the block is left behind, GPS coordinates and camera serial numbers included. No flag turns that off.

### Thumbnails of many images at once

A thumbnail decodes the whole image before it scales it to 512 px, so a 12-megapixel photo costs about 33 MiB while it is decoded. The 1.0 GiB ceiling applies to each decode, so it does not bound several at once. Two limits keep the preview's memory independent of how many images are selected:

- The desktop frontend sends thumbnail requests through one module-level queue (`src/requestQueue.ts`). The queue keeps at most four `image_thumbnail` calls outstanding, and drops a row's request if the row unmounts before it starts. Rows keep their `key` when the order changes, so reordering does not request anything again.
- The `image_thumbnail` command takes one of four permits (`src-tauri/src/commands/permits.rs`) before it decodes, so a caller that asks for many at once cannot cause the same burst.

Measured with a throwaway release test that calls `iqleb_core::image_thumbnail` on 4000 x 3000 JPEGs from a pool of worker threads (Linux, 4 logical CPUs, peak `VmHWM`):

| Images | 4 workers | One thread per image |
| ---: | ---: | ---: |
| 24 | 170 MiB | 814 MiB |
| 120 | 171 MiB | 2674 MiB |

## Wide-table heap caps in `large_smoke`

`core/tests/large_smoke.rs` converts these tables and asserts that the tracked heap peak stays under a cap:

- one-row CSVs of 16,384 and 70,000 columns
- a gzip wide CSV
- a wide CSV to Parquet
- 20,000 integer columns

The 70,000-column test has its own cap of 160 MiB. The others keep a shared cap of 128 MiB.

### Why the 70,000-column test has its own cap

That test peaks at 125.97 MiB in most runs, and up to about 133 MiB in a few percent of them. The higher peak is more frequent with fewer or busier CPUs (50 runs each under `taskset -c 0`, `0-1`, `0-2` and `0-3`, idle and with the CPUs busy).

The variation comes from the pipeline and is not a leak. Two threads overlap by design:

- The reader thread decodes the one batch and reaches its peak when the batch is rebuilt as strict text.
- The writer thread, on the test thread, creates the Arrow IPC stream writer while the reader is still decoding. That encodes the 70,000-field schema into a 4 MiB buffer and a 3.6 MB message, about 7.5 MiB together, freed again once the schema is written.

Normally the writer's allocation is made and freed while the reader holds 65 to 97 MB. When the scheduler starts the writer late, the allocation lands on the reader's peak and adds up to 7.5 MiB.

The worst case is therefore the sum: 126 MiB plus 7.5 MiB is about 133.5 MiB. A cap of 160 MiB leaves 20% above that, and still fails a regression of more than 27% in the wide-column read or write path.

### The other tests

The other wide tests peak at 33, 71 and 84 MiB, far from 128 MiB, so they keep the shared cap. The cap catches only large growth there: the 84 MiB test fails once its peak grows by more than 44 MiB, about 52%.

## The image decoder limit

The decoder of every image format is limited to one third of the memory budget, capped at 1 GiB, with no minimum. The budget is `IQLEB_MEMORY_BUDGET_MB`, or else a quarter of the available memory.

The decoder gets the budget of the conversion that runs it. Under `--jobs N` that is the memory share of the file, one Nth of the budget. An address-space limit is divided the same way.

The limit is checked before the pixel buffer is allocated. A header that declares more than the limit is refused before a byte of pixels is allocated, whatever the file size. The header check of a TIFF reserves only its own share and leaves the decoder the whole limit.

### What is charged against the limit

| Input | Charge |
| --- | --- |
| 8-bit PNG | Decoded size × 4.0 / 3 |
| 16-bit PNG | Decoded size × 4.6 / 3 |
| JPEG, still WebP | Decoded size × 3.9 / 3 |
| BMP | Decoded size × 3.6 / 3 |
| APNG, animated WebP | The measured bytes per canvas pixel, without a further multiple |
| TIFF | Decoded size and the largest strip or tile of the file |
| GIF | Decoded size and the canvas copies the composer holds: 12 bytes per canvas pixel when a frame covers it |
| PSD | The channels it needs at their sample size, plus 3 bytes per pixel for each channel of the output color |
| Any other raster format | Decoded size |

A PNG, JPEG, still WebP and BMP peak at 3.4 to 4.6 times their decoded size on incompressible content, above the 3 that the rule allows. Each is therefore charged the decoded size times a multiple over 3 that is above the largest measured one (`charged_bytes`). An APNG measures 1.8 at most and an animated WebP 1.05, so they are charged as measured. The measurements are in [Decoder charge by format](../../reference/formats/images/limits-and-memory.md#decoder-charge-by-format).

A TIFF page in a layout that Iqleb decodes itself is charged the bytes which that decoding holds at once, not its stored color type. These layouts are palette, packed or integer gray, gray with alpha, associated alpha, extra samples and floating point. A 32-bit float gray page is 16 bytes per pixel, and a palette page 4. The figure and the advised value in the refusal come from that charge, so they match what the decoder checks.

### Why the limit is a third of the budget

The multiple of 3 is a bound above the measured peak RSS over the limit's charge. Among the formats whose charge needs no further factor, the worst case is that of a TIFF; see [Why the limit is a third of the budget](../../reference/formats/images/limits-and-memory.md#why-the-limit-is-a-third-of-the-budget):

- A TIFF holds its decoded image twice while it converts: at most 2.35 times the charge over the sample layouts measured, and 2.25 times the decoded size, 1,348 MB, for 100 megapixels of 16-bit RGB.
- A GIF holds 1.05 times its charge: 1,004 MB for an 80 megapixel canvas.

The formats that peak above 3 times their decoded size (PNG, JPEG, still WebP and BMP) do not raise the multiple. Their charge is larger than the decoded size instead, as [What is charged against the limit](#what-is-charged-against-the-limit) describes, so that their peak stays within 3 times the charge.

A conversion that fits the limit therefore peaks below the budget, at a budget of about 300 MB or more. A fixed limit of 512 MiB would admit more images at a small budget, but with a peak above that budget.

Below about 300 MB, a fixed process overhead of tens of megabytes weighs on the peak of an image that the limit admits. As the budget falls, a 16-bit PNG, then a JPEG, a WebP and a BMP can peak at the budget. Set `IQLEB_MEMORY_BUDGET_MB` to the advised value there, not to the smallest value that is not refused.

### Under an address-space limit

Under an address-space limit (`ulimit -v`, read from `/proc/self/limits` on Linux), the budget is the smaller of the memory share and that limit minus 256 MiB (`ADDRESS_SPACE_OVERHEAD_BYTES`). A limit of 2,000,000 KB leaves a decoder limit of 565.7 MiB.

The virtual peak is at most 2.25 times the charge plus about 190 MB: 732 MB for a 40 megapixel 16-bit RGB TIFF in strips, and 1,267 MB for a 12,000 × 12,000 deflate RGBA TIFF.

### The cap of 1 GiB

The cap is the header limit: 16,384 × 16,384 pixels at 4 bytes each. Two buffers of that size, plus a strip, fit in the 4 GB address space that `ulimit -v 4000000` leaves.

Crafted files are checked under that limit. These are refused or reported as truncated without an abort:

- a TIFF that declares a 4 GB strip in a file of 200 bytes
- a TIFF of 300 pages that each declare 16,000 × 16,000
- a TIFF that declares 32,768 × 32,768
- a GIF of 500 frames on a 10,000 × 10,000 canvas

### What the refusal advises

The refusal gives the figure the file needs and the limit in MiB, and then one of these endings:

| Case | Advice |
| --- | --- |
| The budget is short, and raising it helps | `IQLEB_MEMORY_BUDGET_MB=<n> or more would allow it` |
| The address-space limit is short, the budget is not | Raise `ulimit -v` to `3 × needed + 256 MiB` (in KiB); `IQLEB_MEMORY_BUDGET_MB` is not mentioned |
| Both are short | Both values |
| The file needs more than the 1 GiB cap, and re-saving a TIFF in smaller strips does not help | `no setting raises it above 1.0 GiB, so only a smaller image fits` |

For a TIFF the figure counts the largest strip, so re-saving the file in strips of a few rows brings it down to the decoded size. When that would fit, the refusal says so, also above the 1 GiB cap: `no setting raises it above 1.0 GiB, but re-saving it in strips of a few rows would fit`.

Under `--jobs N` both limits are shares of one file, so a decoder refusal multiplies its advice to give every file its share:

- The advised `ulimit -v` is multiplied by the number of files that convert at once. The 256 MiB overhead applies to each share.
- The advised budget is the share the file needs, three times its decode charge, multiplied by a job count. When that share is above 640 MiB (`FILE_FLOOR`), the count is the smallest of N, the number of files and the number of CPUs, which is what an unlimited budget runs. Otherwise the count is 1. `ResourceArbiter::map` runs fewer jobs while the budget holds less than `FILE_FLOOR` for each, so the count of the refused run is too low for a larger budget.
- When the budget is short too, that job count multiplies the advised `ulimit -v` in place of the number of files that convert at once.

The advised value names a budget at which both the decode and the encode run:

- The advice of a decoder refusal is at least the encode charge of the target.
- The advice of an encoder refusal is at least the decode share last charged on its thread.

### What `inspect` does when the limit refuses

`inspect` decodes the first page or frame to report its color. When the limit refuses that, `inspect` reads the size and color from the header instead, and maps each TIFF layout to the color it would decode to. `convert` still gives the refusal. For QOI, ICO, ICNS and PSD, and for a frame after the first of an animation, `inspect` gives the refusal too; see [What `inspect` reports for a refused image](../../reference/formats/images/limits-and-memory.md#what-inspect-reports-for-a-refused-image).

## Implementation

| Part | Where |
| --- | --- |
| Image limits, charges and refusal advice | `iqleb-image/src/guard.rs` |
| One third of the budget, capped at 1 GiB | `budgeted_alloc_bytes` in `iqleb-image/src/guard.rs` |
| Handing the decoder the budget of its conversion | `bind_decode_budget` in `core/src/image.rs` |
| Reading the address-space limit | `core/src/address_space.rs` |
| Address-space limit, bound next to the budget source | `set_address_space_source` in `iqleb-image/src/guard.rs` |
| Number of files that convert at once | `set_concurrent_files_source`, fed from `concurrent_files()` |
| Job count for the advised budget | `set_advised_files_source`, fed from `advised_files()` in `core/src/convert/resources.rs` |
| Smallest share for which a further job starts, 640 MiB | `FILE_FLOOR` in `core/src/convert/resources.rs` |
| Encode charge of the target | `set_encode_target_source`, fed from the output format of the job's allocation |
| Decode share last charged on a thread | `note_decode_charge` |
| Header summary for a refused `inspect` | `inspect_summary` in `iqleb-image/src/decode/inspect.rs` |
