# Camera RAW: read the embedded preview, never the sensor data

This record states what Iqleb reads from a camera RAW file, which RAW containers it registers and why. It is accepted. The corpus was measured on 2026-10-27, and ARW, RW2 and RAF again on 2026-12-24, with the same decision.

## Decision

- Decoding camera sensor data stays unsupported: demosaic, white balance, a color matrix and a tone curve are fixed edits, not conversion ([product boundary](../product-boundaries.md)).
- A camera RAW file registers as one Image-family, input-only format, `camera RAW` (`raw`). Iqleb reads the largest embedded JPEG preview and nothing else, as a beta route to every image target and PDF ([Camera RAW Preview](../../reference/formats/images/decoders-and-beta-formats.md#camera-raw-preview-beta)).
- Registered containers are the ones whose models mostly carry a full-size preview, measured below: DNG, CR2, CR3, NEF, NRW, PEF and SRW.
- ARW, RW2 and RAF are not registered. A `.arw`, `.rw2` or `.raf` file is refused by name with the advice to export a JPEG or TIFF.
- Every file is checked on its own: a preview that does not cover the picture is refused, whatever the registered container says.
- The reader is in-house: about 1,000 lines of safe Rust and no crate. Rule 1 of the [dependency policy](../../engineering/dependency-policy.md#choosing-a-dependency) applies, so `Cargo.lock` and `deny.toml` do not change.

## Measurement

The corpus is the [raw.pixls.us](https://raw.pixls.us/) archive as listed on 2026-10-27: 2,020 files from 1,035 camera folders. Of these, 1,631 files carry one of the ten containers in scope (1,553 are CC0 and 78 are CC BY-NC-SA 4.0).

A script read each file by HTTP range requests: headers, directories and the first 128 KB of each candidate preview, never the sensor data. It recorded, per file, every embedded JPEG and the size the file says its picture has.

### Picture size

The size a preview must cover is the first of:

1. The EXIF `PixelXDimension` and `PixelYDimension` of the first directory.
2. The DNG `DefaultCropSize`.
3. The DNG `ActiveArea`.
4. The largest directory whose photometric interpretation is a color filter array or linear raw.

For a CR3 file, the size is `PixelXDimension` and `PixelYDimension` in the `CMT2` box, else the largest size that a track declares.

A preview covers the picture when each of its sides, longer with longer and shorter with shorter, is at least 95 % of the picture's. The tolerance is the masked border of a sensor, which the camera crops out of its own JPEG. Every full-size preview in the corpus is 96.1 % or more of the picture on the rule's sides, and the sizes that are clearly reduced are 52.8 % or less (Sony 1616 × 1080 of 6000 × 4000 is 27 %).

The run of 2026-10-27 recorded sixteen files between 55 % and 95 %: Nikon medium and small NEF (D6, D500, D850, Z 6, Z 7), the Coolpix E5400, Sony and Canon crop or size modes, and the Pentax Q and Ricoh GR II. They are refused, which is the cost of never guessing. That list names no Panasonic or Fujifilm file. The re-measurement below finds 26 RW2 and 59 RAF files in the same range, and one ARW file, and none between 95 % and 96.1 %.

### Share per container

This table counts models on 2026-10-27. A model counts as full-size when at least one of its files is. The [re-measurement](#re-measurement-of-2026-12-24) replaces the ARW, RW2 and RAF rows.

| Container | Files | Models | Models with a preview | Full-size | Share | Registered |
|---|---:|---:|---:|---:|---:|---|
| NEF (Nikon) | 277 | 88 | 80 | 77 | 96 % | yes |
| NRW (Nikon Coolpix) | 12 | 12 | 12 | 12 | 100 % | yes |
| PEF (Pentax) | 42 | 32 | 32 | 32 | 100 % | yes |
| SRW (Samsung) | 27 | 22 | 22 | 22 | 100 % | yes |
| CR3 (Canon, JPEG track) | 110 | 30 | 29 | 29 | 100 % | yes |
| CR2 (Canon) | 142 | 106 | 102 | 65 | 64 % | yes |
| DNG | 262 | 222 | 87 | 50 | 57 % | yes |
| ARW (Sony) | 206 | 107 | 107 | 16 | 15 % | no |
| RW2 (Panasonic) | 402 | 113 | 113 | 1 | 1 % | no |
| RAF (Fujifilm) | 151 | 87 | 87 | 0 | 0 % | no |

A container registers when more than half of the models that carry a preview carry a full-size one. DNG is above the line only among models that carry a preview: 135 of 222 DNG models (most phones and cinema cameras) carry none and are refused by name as having no preview.

### Condition for not adding the format

Camera RAW is not registered when most current bodies embed only reduced-size previews.

- Across all ten containers, 304 of 671 models (45 %) carry a full-size preview; across the seven registered containers, 287 of 364 (79 %).
- Among the models that carry a preview, most Canon, Nikon and DNG models and all Pentax PEF and Samsung SRW models are full-size. Most Sony and Panasonic models and all Fujifilm models are not.

Neither Canon nor Nikon, the two largest makers, is mostly reduced, so the format is registered. This is a judgment on the condition.

### Re-measurement of 2026-12-24

ARW, RW2 and RAF were read again, this time from the CC0 files only and with more preview locations. The archive had not changed since 2026-10-27.

| Container | CC0 files | Models | Models with a preview | Full-size | Share | Registered |
|---|---:|---:|---:|---:|---:|---|
| ARW (Sony) | 197 | 98 | 98 | 16 | 16 % | no |
| RW2 (Panasonic) | 367 | 106 | 106 | 10 | 9 % | no |
| RAF (Fujifilm) | 143 | 79 | 79 | 0 | 0 % | no |

None meets the rule, so all three stay unregistered.

The RW2 count of 2026-10-27 leaves out tag 0x127, where nine Panasonic bodies since the DC-GH6 store a full-size JPEG. With them, 313 of the 671 models in the [condition above](#condition-for-not-adding-the-format) (47 %) carry a full-size preview. That does not change its judgment.

The method, the license filter, the check against exiftool and the table per model are in [Camera RAW Preview Measurement](../../engineering/camera-raw-preview-measurement.md). The same script on PEF and SRW agrees with the first table: every model is full-size.

### CR3

The `PRVW` box is the obvious place to look for a CR3 preview, and it is not read. Every one of the 30 CR3 models holds a 1620 × 1080 picture there, below the picture size, so the box alone would register nothing.

A CR3 also stores a full-size JPEG as the first sample of a `CRAW` track in `moov` (6720 × 4480 on the EOS R, equal to the 6720 × 4480 in the `CMT2` Exif box). That JPEG is the largest embedded preview, so the reader takes it: 29 of 30 models carry one in at least one file.

The corpus has EOS R5 Mark II and R8 files whose `CRAW` tracks are not JPEG, and such a file is refused as having no preview. The refusal is per file, not per model: a file of either model that has the JPEG track converts.

## Containers and tags

| Container | Located by |
|---|---|
| DNG, CR2, NEF, NRW, PEF, SRW (TIFF) | `JPEGInterchangeFormat` and `JPEGInterchangeFormatLength` in any directory, or a single strip with `Compression` 6 or 7 whose photometric interpretation is not a color filter array or linear raw. Directories are the first-directory chain and every `SubIFDs` entry. |
| CR3 (ISOBMFF) | `ftyp` brand `crx `; in `moov`, the Canon `uuid` box holds `CMT1` (make, model, orientation) and `CMT2` (picture size); each `trak` with one sample (`stsz`, `stco` or `co64`) that starts with a JPEG header is a candidate. |

In both, a candidate must start with a JPEG header whose frame is SOF0, SOF1 or SOF2. The largest by pixels wins, and the first wins a tie.

The model in a refusal is the `Model` tag, else the `Make` tag, else `<EXT> file`.

## Refusals

Each of these refusals names the model and ends with `export a JPEG or TIFF from your RAW tool`:

| Case | Wording after `the <model>` |
|---|---|
| Largest preview does not cover the picture | `stores a W × H preview of a W × H picture, and serving it would silently resize the photo` |
| No JPEG candidate | `carries no embedded JPEG preview` |
| No recorded picture size | `doesn't record its picture size, so a full-size preview can't be told from a thumbnail` |
| Nikon High Efficiency NEF | `stores its sensor data as Nikon High Efficiency NEF (TicoRAW), which Iqleb doesn't read` |

A High Efficiency NEF is refused even when it carries a full-size preview, as the pinned Z 9 file does (8256 × 5504). The reader checks for it before it compares sizes.

High Efficiency NEF cannot be told from lossless NEF by `Compression` (both are 34713), and Nikon's maker note carries no flag in these bodies. The raw strip of every High Efficiency file in the corpus starts with `FF 10 FF 50` and the text `CONTACT_INTOPIX_` (the intoPIX TicoRAW stream), and no other file does: all 18 High Efficiency files of the Z 5 II, Z 6 III, Z 50 II and Z f in the [233-file check](#tests-and-what-was-not-exercised) carry it, and none of the 115 full-size files there do. The reader looks for `INTOPIX` in the first 48 bytes of the raw strip of any color filter array directory.

Damaged containers are refused as `isn't a valid camera RAW file`. The cases are:

- no TIFF header, or a CR3 without the `crx ` brand or a `moov` box;
- a directory, box or preview outside the file;
- a directory loop;
- too many directories, entries or boxes;
- boxes that nest too deeply.

A file whose bytes are another format, such as a JPEG named `.dng`, is refused this way too: the corpus holds two.

## Orientation

Previews in the corpus are stored unrotated: 600 of the 610 full-size previews examined carry no Exif at all. The camera's orientation is in the container's first directory (tag 274) or, for CR3, in `CMT1`.

- The container's value is applied to the preview, by the same code that applies a JPEG's own tag.
- When the preview carries its own Orientation other than 1, that wins, because it describes those pixels. A preview value of 1 defers to the container.
- An out-of-range value is ignored.

The header reports the stored size and `reoriented`, as for every other image.

## Color

The preview's ICC profile is carried byte for byte by the existing policy. The 610 full-size previews declare their color as follows:

| Previews | Color metadata |
|---:|---|
| 600 | none at all (sRGB by convention) |
| 4 | `ColorSpace` 1 |
| 3 | `ColorSpace` 65535 with a profile |
| 3 (phone DNGs) | `ColorSpace` 65535 without a profile |

An untagged preview is one with EXIF `ColorSpace` 65535 or interoperability index `R03` and no ICC profile. Its pixels are carried unchanged, no profile is attached, and the conversion adds the `rawPreviewColourUntagged` note. No preview in the corpus carries the Adobe RGB interoperability index `R03`, which the reader still treats the same way.

Two alternatives were not chosen:

- Attaching Adobe RGB would be a color decision Iqleb cannot verify. 65535 means only "uncalibrated", and the three corpus files are phones, not Adobe RGB.
- Converting to sRGB would be a color transform the product does not do.

The note is a loss note, so `--fail-on-loss` refuses it.

## Notes

Every RAW conversion adds `rawPreviewOnly` ("Read the camera's embedded preview, not the sensor data; no demosaic or colour processing by Iqleb."). It is a loss note: the sensor data is not carried into the output, so `--fail-on-loss` refuses a RAW conversion, as it refuses every other conversion that drops what the source held. The desktop app shows this note and `rawPreviewColourUntagged` in every locale it ships.

## Limits

All are checked before the memory they would use is allocated. The input size and preview size refusals also end with `export a JPEG or TIFF from your RAW tool`.

| Limit | Value | Refusal |
|---|---|---|
| Input size | 1 GiB | `it is N bytes, above the 1073741824 byte limit` |
| Preview size | 128 MiB | `stores a preview of N bytes, above the 134217728 byte limit` |
| Directory depth below the first directory | 3 | deeper directories are not followed |
| Directories | 32 | `it has more than 32 directories` |
| Entries per directory, and in all | 1,024 and 8,192 | `its directories hold too many entries` |
| Boxes (CR3) | 256, nesting depth 6 | `it has more than 256 boxes`, `its boxes nest too deeply` |
| Visited offsets | each directory once | `its directories loop back on themselves` |
| Every offset plus length | inside the file (or the box that holds it) | `a directory runs past the end of the file` |

The Exif directory is read without entering the visited set, because some writers (Blackmagic) reuse it as the next directory. It is a leaf and is never followed.

The decoded picture is charged to the JPEG decoder limit and memory budget like any JPEG.

## Not read, and rechecks

ARW, RW2 and RAF stay unregistered until a re-measurement shows the majority rule met. The last one is of 2026-12-24. The reader support that each one needs is as follows; the RW2 and RAF parts are not built:

- ARW needs no new reader: its previews and picture size are located by the tags above.
- RW2 needs the 0x55 header, the preview tags 0x2E and 0x127, and the sensor borders (tags 4 to 7) as the picture size. The Exif size must not be used: the DC-GH5M2 records the size of its preview there.
- RAF needs a header reader.

The `PRVW` box, Fujifilm and Sony maker-note previews, Pentax `PreviewImageStart`, and Olympus `ORF` are not read.

Decoding of sensor data reopens only when both of these hold:

- The [product boundaries](../product-boundaries.md) are amended so that a fixed, documented develop pipeline without user parameters, its tone curve included, counts as conversion.
- A library qualifies under the [dependency policy](../../engineering/dependency-policy.md#choosing-a-dependency): it has a release history with no open advisory, and a verified patent statement for each vendor codec that it would carry.

The refusal is due for a recheck on 2027-04-25.

## Tests and what was not exercised

- The reader is in `iqleb-image/src/raw_preview/`.
- 25 pinned files run in `iqleb-image/tests/raw_preview_corpus.rs`. The test is ignored by default; how to get the files is described in the [format reference](../../reference/formats/images/decoders-and-beta-formats.md#camera-raw-preview-beta). The files are listed in `iqleb-image/tests/support/raw_corpus.tsv` (size and SHA-256 per file).
- A check of all 233 registered-container files of 14 MB or less agreed with the measurement on every file: 115 full-size files convert to their pinned preview size, 49 reduced and 49 no-preview files are refused by name, 18 are High Efficiency, and 2 are not TIFF files.
- Hostile synthetic containers (loops, counts and offsets past the file end, deep nesting, overflowing offset plus length, truncation) are tests in `iqleb-image/tests/raw_preview_refusals.rs` and `raw_preview_cr3.rs`, and `raw_preview` seeds the `raw_preview_decode` fuzz target.
- Not exercised: builds on systems other than Linux, the desktop notices and file-manager menus on a real desktop, files larger than 14 MB beyond the pinned files, and any file the corpus does not hold (for example Hasselblad 3FR, Phase One IIQ and Leica RWL, which are not registered).
