# Camera RAW preview measurement

This page records the size of the JPEG previews embedded in Sony ARW, Panasonic RW2 and Fujifilm RAF files, per container and per model. The files come from the public archive [raw.pixls.us](https://raw.pixls.us/).

The measurement answers one question: do most models of a container store a full-size preview? Iqleb registers a camera RAW container only when more than half of the models that carry a preview carry a full-size one. The rule and its reasons are in [Camera RAW: read the embedded preview, never the sensor data](../architecture/decisions/camera-raw-embedded-preview.md).

## Run of 2026-12-24

ARW, RW2 and RAF do not meet the rule, so they are not registered. PEF and SRW are registered containers, read by the same script as a control.

| Container | CC0 files | Models | Models with a preview | Full-size | Share | Meets the rule (more than half) |
|---|---:|---:|---:|---:|---:|---|
| ARW (Sony) | 197 | 98 | 98 | 16 | 16 % | no |
| RW2 (Panasonic) | 367 | 106 | 106 | 10 | 9 % | no |
| RAF (Fujifilm) | 143 | 79 | 79 | 0 | 0 % | no |
| PEF (Pentax), control | 40 | 30 | 30 | 30 | 100 % | yes |
| SRW (Samsung), control | 24 | 19 | 19 | 19 | 100 % | yes |

A model is one camera folder of the archive. It counts as full-size when at least one of its files has a full-size preview.

## Findings per container

### ARW previews

- A full-size preview is always in the third directory (IFD2).
- It covers the picture in all 78 files that have one, including the M and S sizes and the APS-C crop.
- No ARW file holds a JPEG in its maker note.
- In 19 files a strip is a lossless JPEG (SOF3) of 512 × 512 tiles. That is sensor data, not a candidate.

### RW2 previews

- The full-size preview is in tag 0x127, in 28 files of nine bodies.
- The high-resolution composites of these bodies (eight files) have no full-size preview.
- The tenth model, DMC-LX7, stores a 1920-pixel preview. It covers the picture only in the four files of a reduced sensor size.

The picture size in the Exif of an RW2 file is unsafe to use. The first directory's Exif of the DC-GH5M2 records 1920 × 1440, the size of its preview, for a 5184 × 3888 picture. The rule for registered containers, which reads the Exif size first, would call that preview full-size. One other RW2 file records a size there: 8672 × 8672 for an 11552 × 8672 composite of the DC-GH6.

### RAF previews

- The largest preview is 4416 × 2944 on the 26 and 40 megapixel X bodies, and 4000 × 3000 on the GFX bodies.
- The nearest to full size is 88 %, on a 1.25× crop of the X-M5.
- Twelve older models, such as the FinePix S3Pro and S9500, record a size more than 2.6 times as wide as it is high, which is not the shape of the picture. Their previews are 1600 pixels wide or less, under half the recorded long side.

## Method

### Files read

A script made the measurement. It is not in the repository; this section describes what it read and how it compared sizes. It read only the files named in the archive's own list, from `/download/data/`, and followed no links.

| Item | Source |
|---|---|
| License | the repository list at `https://raw.pixls.us/json/getrepository.php?set=all` |
| Path | `https://raw.pixls.us/data/filelist.sha256`, joined to the license by SHA-256 |

It read each file by HTTP range requests, one at a time with a pause: the first 256 KB, the directories, and as much of each JPEG as its frame header needs. Only the files of the [exiftool check](#check-against-exiftool) were read whole.

The site's `robots.txt` disallows `/data/` and `/download/`, the paths this run read, for every user agent. The site's front page offers git LFS and git-annex mirrors, which this run did not use; `robots.txt` disallows their paths too. Do not repeat the run this way: ask the maintainers of the archive first.

### Full-size rule

A candidate is a JPEG with an SOF0, SOF1 or SOF2 frame. The largest candidate by pixels is compared with the picture size. It is full-size when each of its sides, longer with longer and shorter with shorter, is at least 95 % of the picture's. The decision record gives the [reason for the tolerance](../architecture/decisions/camera-raw-embedded-preview.md#measurement).

| Container | JPEG locations read | Picture size |
|---|---|---|
| ARW | `JPEGInterchangeFormat` (513) in the first-directory chain and every `SubIFDs` entry; a single JPEG strip; the maker note's preview (0x2001) | EXIF `PixelXDimension` and `PixelYDimension` |
| RW2 | `JpgFromRaw` (0x2E) and `JpgFromRaw2` (0x127) in the first directory; the thumbnail, the multi-picture index and the maker note of the Exif inside each JPEG | the sensor borders (tags 4 to 7); the result is the same with `SensorWidth` and `SensorHeight` (tags 2 and 3) |
| RAF | the JPEG at header offset 84; the thumbnail, the multi-picture index and the maker note of its Exif; the directory at header offset 100 | `RawImageCroppedSize` (0x111) of the directory at header offset 92; the result is the same with `RawImageFullSize` (0x100) |
| PEF, SRW | as ARW | EXIF, as in the Iqleb reader |

### Check against exiftool

The check covers 53 files, downloaded whole and matched to the archive's SHA-256:

| Container | Files checked | With a full-size preview |
|---|---:|---:|
| ARW | 16 | 7 |
| RW2 | 16 | 8 |
| RAF | 21 | 0 |

For each file, two conditions had to hold:

- The script agrees with exiftool 12.76 on the size and length of every embedded JPEG and on the picture-size tags.
- A search of the whole file for JPEG headers finds none larger than the script's choice.

All 53 files agree. The check depends on tag 0x127: a script that does not read it fails on the RW2 files that have the tag. All RW2 figures on this page come from a script that reads it.

### Limits of the archive

The archive lists 2,020 files, and the newest was added on 2026-09-15. A camera body with no file in the archive by that date is not checked.

## Difference from 2026-10-27

The decision record also holds a run of 2026-10-27. The archive lists the same 2,020 files in both runs, and no camera was added between them. Both runs count a model as full-size when at least one of its files is. The runs differ in the license filter and in the preview locations read.

| Container | Result compared with 2026-10-27 |
|---|---|
| ARW | No model changed. The full-size count is 16 in both runs; the share is 16 % instead of 15 % because nine models are left out. |
| RW2 | Nine models are full-size here and reduced there: DC-G9M2, DC-GH6, DC-GH7, DC-S1M2, DC-S1M2ES, DC-S1RM2, DC-S5M2, DC-S5M2X and DC-S9. The run of 2026-10-27 did not read tag 0x127, which holds their full-size JPEG. The files were in the archive then. |
| RAF | No model changed. |
| PEF, SRW | No model changed: every model is full-size. |

### License filter

The run of 2026-12-24 reads the CC0 files only. The run of 2026-10-27 counts every listed file, including those under CC BY-NC-SA 4.0. These are 146 of the 2,020 files, and 78 of the 1,631 files in the ten containers of that run.

For ARW, RW2 and RAF, the decision record uses the figures of 2026-12-24. The filter does not change the result for them: if every model it leaves out counted as full-size, the count would be 25 of 107 for ARW, 17 of 113 for RW2 and 8 of 87 for RAF, each under half.

The filter leaves out the files below. The models named have no CC0 file, so they are not in the tables.

| Container | Files left out | Models without a CC0 file |
|---|---:|---|
| ARW | 9 | DSC-RX10M2, DSLR-A300, DSLR-A330, DSLR-A550, DSLR-A580, DSLR-A850, NEX-3, NEX-5R and NEX-7 |
| RW2 | 35 | DMC-FZ72, DMC-G1, DMC-GF3, DMC-GF5, DMC-GX7, DMC-LX5 and DMC-TZ71 |
| RAF | 8 | FinePix E550, FinePix E900, FinePix F600EXR, FinePix F700, FinePix F900EXR, FinePix HS10 HS11, FinePix HS20EXR and FinePix S5600 |
| PEF | 2 | K-m and ist DL2 |
| SRW | 3 | EX2F, NX100 and NX300M |

## How to read the model tables

The cover is the preview side as a share of the picture side, for the pair of sides with the lower share, rounded down.

For a model with several files, the preview, picture and cover are those of the file with the highest cover. That file can be a crop or a reduced size: the X-T5 row is a 6000 × 4000 file, and the other three X-T5 files record 7728 × 5152.

## ARW (Sony)

197 files, 98 models, 16 with a full-size preview.

| Model | Files | Full-size files | Largest preview | Picture | Cover |
|---|---:|---:|---|---|---:|
| DSC-HX95 | 1 | 0 | 1920 × 1080 | 4896 × 2752 | 39 % |
| DSC-HX99 | 1 | 0 | 1920 × 1080 | 4896 × 2752 | 39 % |
| DSC-RX0 | 1 | 0 | 1616 × 1080 | 4800 × 3200 | 33 % |
| DSC-RX0M2 | 1 | 0 | 1920 × 1080 | 4800 × 2704 | 39 % |
| DSC-RX1 | 1 | 0 | 1616 × 1080 | 6000 × 4000 | 26 % |
| DSC-RX10 | 1 | 0 | 1616 × 1080 | 5472 × 3648 | 29 % |
| DSC-RX100 | 1 | 0 | 1616 × 1080 | 5472 × 3648 | 29 % |
| DSC-RX100M2 | 1 | 0 | 1616 × 1080 | 5472 × 3648 | 29 % |
| DSC-RX100M3 | 1 | 0 | 1616 × 1080 | 5472 × 3648 | 29 % |
| DSC-RX100M4 | 1 | 0 | 1616 × 1080 | 5472 × 3648 | 29 % |
| DSC-RX100M5 | 1 | 0 | 1616 × 1080 | 5472 × 3648 | 29 % |
| DSC-RX100M5A | 1 | 0 | 1616 × 1080 | 5472 × 3648 | 29 % |
| DSC-RX100M6 | 4 | 0 | 1920 × 1080 | 5472 × 3080 | 35 % |
| DSC-RX100M7 | 1 | 0 | 1616 × 1080 | 5472 × 3648 | 29 % |
| DSC-RX100M7A | 1 | 0 | 1920 × 1080 | 5472 × 3080 | 35 % |
| DSC-RX10M3 | 1 | 0 | 1616 × 1080 | 5472 × 3648 | 29 % |
| DSC-RX10M4 | 1 | 0 | 1616 × 1080 | 5472 × 3648 | 29 % |
| DSC-RX1R | 1 | 0 | 1616 × 1080 | 6000 × 4000 | 26 % |
| DSC-RX1RM2 | 2 | 0 | 1616 × 1080 | 7952 × 5304 | 20 % |
| DSC-RX1RM3 | 5 | 5 | 9504 × 6336 | 9504 × 6336 | 100 % |
| DSLR-A100 | 1 | 0 | 640 × 480 | 3872 × 2592 | 16 % |
| DSLR-A200 | 1 | 0 | 1616 × 1080 | 3880 × 2600 | 41 % |
| DSLR-A230 | 1 | 0 | 1616 × 1080 | 3880 × 2600 | 41 % |
| DSLR-A290 | 1 | 0 | 1616 × 1080 | 4600 × 3064 | 35 % |
| DSLR-A350 | 1 | 0 | 1616 × 1080 | 4600 × 3064 | 35 % |
| DSLR-A380 | 1 | 0 | 1616 × 1080 | 4600 × 3064 | 35 % |
| DSLR-A390 | 1 | 0 | 1616 × 1080 | 4600 × 3064 | 35 % |
| DSLR-A450 | 1 | 0 | 1616 × 1080 | 4592 × 3056 | 35 % |
| DSLR-A500 | 1 | 0 | 1616 × 1080 | 4272 × 2848 | 37 % |
| DSLR-A560 | 1 | 0 | 1616 × 1080 | 4592 × 3056 | 35 % |
| DSLR-A700 | 1 | 0 | 1616 × 1080 | 4288 × 2856 | 37 % |
| DSLR-A900 | 1 | 0 | 1616 × 1080 | 6080 × 4048 | 26 % |
| ILCA-68 | 1 | 0 | 1616 × 1080 | 6000 × 4000 | 26 % |
| ILCA-77M2 | 1 | 0 | 1616 × 1080 | 6000 × 4000 | 26 % |
| ILCA-99M2 | 1 | 0 | 1616 × 1080 | 7952 × 5304 | 20 % |
| ILCE-1 | 3 | 3 | 8640 × 5760 | 8640 × 5760 | 100 % |
| ILCE-1M2 | 9 | 9 | 8640 × 5760 | 8640 × 5760 | 100 % |
| ILCE-3000 | 1 | 0 | 1616 × 1080 | 5456 × 3632 | 29 % |
| ILCE-3500 | 1 | 0 | 1616 × 1080 | 5456 × 3632 | 29 % |
| ILCE-5000 | 1 | 0 | 1616 × 1080 | 5456 × 3632 | 29 % |
| ILCE-5100 | 1 | 0 | 1616 × 1080 | 6000 × 4000 | 26 % |
| ILCE-6000 | 1 | 0 | 1616 × 1080 | 6000 × 4000 | 26 % |
| ILCE-6001 | 1 | 0 | 1616 × 1080 | 6000 × 4000 | 26 % |
| ILCE-6100 | 1 | 0 | 1616 × 1080 | 6000 × 4000 | 26 % |
| ILCE-6300 | 2 | 0 | 1616 × 1080 | 6000 × 4000 | 26 % |
| ILCE-6400 | 2 | 0 | 1616 × 1080 | 6000 × 4000 | 26 % |
| ILCE-6400A | 2 | 0 | 1616 × 1080 | 6000 × 4000 | 26 % |
| ILCE-6500 | 2 | 0 | 1616 × 1080 | 6000 × 4000 | 26 % |
| ILCE-6600 | 1 | 0 | 1616 × 1080 | 6000 × 4000 | 26 % |
| ILCE-6700 | 2 | 2 | 6192 × 4128 | 6192 × 4128 | 100 % |
| ILCE-7 | 1 | 0 | 1616 × 1080 | 6000 × 4000 | 26 % |
| ILCE-7C | 2 | 0 | 1440 × 1080 | 5328 × 4000 | 27 % |
| ILCE-7CM2 | 5 | 5 | 7008 × 4672 | 7008 × 4672 | 100 % |
| ILCE-7CR | 9 | 9 | 9504 × 6336 | 9504 × 6336 | 100 % |
| ILCE-7M2 | 3 | 0 | 1616 × 1080 | 6000 × 4000 | 26 % |
| ILCE-7M3 | 3 | 0 | 1616 × 1080 | 6000 × 4000 | 26 % |
| ILCE-7M4 | 9 | 9 | 7008 × 4672 | 7008 × 4672 | 100 % |
| ILCE-7M5 | 6 | 6 | 4608 × 3072 | 4608 × 3072 | 100 % |
| ILCE-7R | 1 | 0 | 1616 × 1080 | 7360 × 4912 | 21 % |
| ILCE-7RM2 | 7 | 0 | 1616 × 1080 | 7952 × 5304 | 20 % |
| ILCE-7RM3 | 8 | 0 | 1616 × 1080 | 7952 × 5304 | 20 % |
| ILCE-7RM3A | 2 | 0 | 1920 × 1080 | 7952 × 4472 | 24 % |
| ILCE-7RM4 | 4 | 0 | 1616 × 1080 | 9504 × 6336 | 17 % |
| ILCE-7RM4A | 4 | 0 | 1616 × 1080 | 9504 × 6336 | 17 % |
| ILCE-7RM5 | 9 | 9 | 9504 × 6336 | 9504 × 6336 | 100 % |
| ILCE-7S | 2 | 0 | 1616 × 1080 | 2768 × 1848 | 58 % |
| ILCE-7SM2 | 1 | 0 | 1920 × 1080 | 4240 × 2384 | 45 % |
| ILCE-7SM3 | 2 | 2 | 4240 × 2832 | 4240 × 2832 | 100 % |
| ILCE-9 | 2 | 0 | 1616 × 1080 | 6000 × 4000 | 26 % |
| ILCE-9M2 | 3 | 0 | 1616 × 1080 | 6000 × 4000 | 26 % |
| ILCE-9M3 | 9 | 9 | 6000 × 4000 | 6000 × 4000 | 100 % |
| ILCE-QX1 | 1 | 0 | 1616 × 1080 | 5456 × 3632 | 29 % |
| ILME-FX2 | 5 | 5 | 7008 × 4672 | 7008 × 4672 | 100 % |
| ILME-FX3 | 1 | 1 | 4240 × 2832 | 4240 × 2832 | 100 % |
| ILME-FX30 | 1 | 1 | 6192 × 4128 | 6192 × 4128 | 100 % |
| Hasselblad Lunar | 1 | 0 | 1616 × 1080 | 6000 × 4000 | 26 % |
| NEX-3N | 1 | 0 | 1616 × 1080 | 4912 × 3264 | 32 % |
| NEX-5 | 1 | 0 | 1616 × 1080 | 4592 × 3056 | 35 % |
| NEX-5N | 1 | 0 | 1616 × 1080 | 4912 × 3264 | 32 % |
| NEX-5T | 1 | 0 | 1616 × 1080 | 4912 × 3264 | 32 % |
| NEX-6 | 1 | 0 | 1616 × 1080 | 4912 × 3264 | 32 % |
| NEX-C3 | 1 | 0 | 1616 × 1080 | 4912 × 3264 | 32 % |
| NEX-F3 | 1 | 0 | 1616 × 1080 | 4912 × 3264 | 32 % |
| SLT-A33 | 1 | 0 | 1616 × 1080 | 4592 × 3056 | 35 % |
| SLT-A35 | 1 | 0 | 1616 × 1080 | 4912 × 3264 | 32 % |
| SLT-A37 | 1 | 0 | 1616 × 1080 | 4912 × 3264 | 32 % |
| SLT-A55 | 1 | 0 | 1616 × 1080 | 4928 × 3280 | 32 % |
| SLT-A57 | 1 | 0 | 1616 × 1080 | 4912 × 3264 | 32 % |
| SLT-A58 | 1 | 0 | 1616 × 1080 | 5456 × 3632 | 29 % |
| SLT-A65 | 1 | 0 | 1616 × 1080 | 6000 × 4000 | 26 % |
| SLT-A77 | 1 | 0 | 1616 × 1080 | 6000 × 4000 | 26 % |
| SLT-A99 | 1 | 0 | 1616 × 1080 | 6000 × 4000 | 26 % |
| UMC-R10C | 1 | 0 | 1616 × 1080 | 5456 × 3632 | 29 % |
| ZV-1 | 1 | 0 | 1616 × 1080 | 5472 × 3648 | 29 % |
| ZV-1M2 | 1 | 0 | 1920 × 1080 | 5472 × 3080 | 35 % |
| ZV-E1 | 1 | 1 | 4240 × 2832 | 4240 × 2832 | 100 % |
| ZV-E10 | 1 | 0 | 1920 × 1080 | 6000 × 3376 | 31 % |
| ZV-E10M2 | 2 | 2 | 6192 × 4128 | 6192 × 4128 | 100 % |

## RW2 (Panasonic)

367 files, 106 models, 10 with a full-size preview.

| Model | Files | Full-size files | Largest preview | Picture | Cover |
|---|---:|---:|---|---|---:|
| DC-FZ10002 | 4 | 0 | 1920 × 1280 | 5472 × 3648 | 35 % |
| DC-FZ45 | 1 | 0 | 1920 × 1440 | 4896 × 3672 | 39 % |
| DC-FZ80 | 4 | 0 | 1920 × 1440 | 4896 × 3672 | 39 % |
| DC-FZ82 | 4 | 0 | 1920 × 1440 | 4896 × 3672 | 39 % |
| DC-FZ83 | 4 | 0 | 1920 × 1440 | 4896 × 3672 | 39 % |
| DC-G100 | 4 | 0 | 1920 × 1440 | 5184 × 3888 | 37 % |
| DC-G100D | 1 | 0 | 1920 × 1440 | 5184 × 3888 | 37 % |
| DC-G110 | 4 | 0 | 1920 × 1440 | 5184 × 3888 | 37 % |
| DC-G9 | 7 | 0 | 1920 × 1440 | 5184 × 3888 | 37 % |
| DC-G90 | 1 | 0 | 1920 × 1440 | 5184 × 3888 | 37 % |
| DC-G91 | 1 | 0 | 1920 × 1440 | 5184 × 3888 | 37 % |
| DC-G95 | 4 | 0 | 1920 × 1440 | 5184 × 3888 | 37 % |
| DC-G95D | 1 | 0 | 1920 × 1440 | 5184 × 3888 | 37 % |
| DC-G97 | 1 | 0 | 1920 × 1440 | 5184 × 3888 | 37 % |
| DC-G9M2 | 5 | 4 | 5776 × 4336 | 5776 × 4336 | 100 % |
| DC-GF10 | 4 | 0 | 1920 × 1440 | 4592 × 3448 | 41 % |
| DC-GH5 | 4 | 0 | 1920 × 1440 | 5184 × 3888 | 37 % |
| DC-GH5M2 | 4 | 0 | 1920 × 1440 | 5184 × 3888 | 37 % |
| DC-GH5S | 8 | 0 | 1920 × 1920 | 2752 × 2752 | 69 % |
| DC-GH6 | 5 | 4 | 5776 × 4336 | 5776 × 4336 | 100 % |
| DC-GH7 | 4 | 4 | 5776 × 4336 | 5776 × 4336 | 100 % |
| DC-GX7MK3 | 4 | 0 | 1920 × 1440 | 5184 × 3888 | 37 % |
| DC-GX800 | 4 | 0 | 1920 × 1440 | 4592 × 3448 | 41 % |
| DC-GX850 | 4 | 0 | 1920 × 1440 | 4592 × 3448 | 41 % |
| DC-GX880 | 4 | 0 | 1920 × 1440 | 4592 × 3448 | 41 % |
| DC-GX9 | 4 | 0 | 1920 × 1440 | 5184 × 3888 | 37 % |
| DC-LX100M2 | 4 | 0 | 1920 × 1920 | 3552 × 3552 | 54 % |
| DC-S1 | 1 | 0 | 1920 × 1280 | 6000 × 4000 | 32 % |
| DC-S1H | 1 | 0 | 1920 × 1280 | 6000 × 4000 | 32 % |
| DC-S1M2 | 2 | 1 | 6000 × 4000 | 6000 × 4000 | 100 % |
| DC-S1M2ES | 1 | 1 | 6000 × 4000 | 6000 × 4000 | 100 % |
| DC-S1R | 1 | 0 | 1920 × 1280 | 8368 × 5584 | 22 % |
| DC-S1RM2 | 10 | 9 | 8144 × 5424 | 8144 × 5424 | 100 % |
| DC-S5 | 4 | 0 | 1920 × 1280 | 6000 × 4000 | 32 % |
| DC-S5M2 | 3 | 2 | 6000 × 4000 | 6000 × 4000 | 100 % |
| DC-S5M2X | 3 | 2 | 6000 × 4000 | 6000 × 4000 | 100 % |
| DC-S9 | 3 | 1 | 6000 × 4000 | 6000 × 4000 | 100 % |
| DC-TZ200 | 3 | 0 | 1920 × 1280 | 5472 × 3648 | 35 % |
| DC-TZ200D | 4 | 0 | 1920 × 1280 | 5472 × 3648 | 35 % |
| DC-TZ202 | 4 | 0 | 1920 × 1280 | 5472 × 3648 | 35 % |
| DC-TZ90 | 4 | 0 | 1920 × 1440 | 5184 × 3888 | 37 % |
| DC-TZ91 | 1 | 0 | 1920 × 1440 | 5184 × 3888 | 37 % |
| DC-TZ95 | 1 | 0 | 1920 × 1440 | 5184 × 3888 | 37 % |
| DC-TZ95D | 1 | 0 | 1920 × 1440 | 5184 × 3888 | 37 % |
| DC-TZ96 | 4 | 0 | 1920 × 1440 | 5184 × 3888 | 37 % |
| DC-ZS200D | 4 | 0 | 1920 × 1280 | 5472 × 3648 | 35 % |
| DMC-CM1 | 4 | 0 | 1920 × 1920 | 3648 × 3648 | 52 % |
| DMC-FX150 | 3 | 0 | 1920 × 1440 | 4416 × 3312 | 43 % |
| DMC-FZ100 | 4 | 0 | 1920 × 1920 | 3232 × 3232 | 59 % |
| DMC-FZ1000 | 4 | 0 | 1920 × 1920 | 3648 × 3648 | 52 % |
| DMC-FZ150 | 4 | 0 | 1920 × 1920 | 2992 × 2992 | 64 % |
| DMC-FZ200 | 1 | 0 | 1920 × 1080 | 4000 × 2248 | 48 % |
| DMC-FZ2000 | 4 | 0 | 1920 × 1280 | 5472 × 3648 | 35 % |
| DMC-FZ2500 | 4 | 0 | 1920 × 1280 | 5472 × 3648 | 35 % |
| DMC-FZ28 | 3 | 0 | 1920 × 1280 | 3648 × 2432 | 52 % |
| DMC-FZ300 | 4 | 0 | 1920 × 1440 | 4000 × 3000 | 48 % |
| DMC-FZ330 | 4 | 0 | 1920 × 1440 | 4000 × 3000 | 48 % |
| DMC-FZ35 | 3 | 0 | 1920 × 1080 | 4000 × 2248 | 48 % |
| DMC-FZ38 | 3 | 0 | 1920 × 1080 | 4000 × 2248 | 48 % |
| DMC-FZ45 | 4 | 0 | 1920 × 1920 | 3232 × 3234 | 59 % |
| DMC-FZ70 | 1 | 0 | 1920 × 1440 | 4608 × 3456 | 41 % |
| DMC-G10 | 4 | 0 | 1920 × 1920 | 2992 × 2992 | 64 % |
| DMC-G2 | 4 | 0 | 1920 × 1920 | 2992 × 2992 | 64 % |
| DMC-G3 | 4 | 0 | 1920 × 1920 | 3424 × 3424 | 56 % |
| DMC-G5 | 1 | 0 | 1920 × 1440 | 4608 × 3456 | 41 % |
| DMC-G6 | 4 | 0 | 1920 × 1920 | 3456 × 3456 | 55 % |
| DMC-G7 | 6 | 0 | 1920 × 1920 | 3424 × 3424 | 56 % |
| DMC-G70 | 4 | 0 | 1920 × 1920 | 3424 × 3424 | 56 % |
| DMC-G80 | 4 | 0 | 1920 × 1440 | 4592 × 3448 | 41 % |
| DMC-G81 | 4 | 0 | 1920 × 1440 | 4592 × 3448 | 41 % |
| DMC-G85 | 4 | 0 | 1920 × 1440 | 4592 × 3448 | 41 % |
| DMC-GF1 | 5 | 0 | 1920 × 1920 | 2992 × 2992 | 64 % |
| DMC-GF2 | 4 | 0 | 1920 × 1920 | 2992 × 2992 | 64 % |
| DMC-GF6 | 4 | 0 | 1920 × 1920 | 3424 × 3424 | 56 % |
| DMC-GF7 | 4 | 0 | 1920 × 1920 | 3424 × 3424 | 56 % |
| DMC-GF8 | 4 | 0 | 1920 × 1920 | 3424 × 3424 | 56 % |
| DMC-GH1 | 4 | 0 | 1920 × 1920 | 2992 × 2992 | 64 % |
| DMC-GH2 | 1 | 0 | 1920 × 1440 | 4608 × 3456 | 41 % |
| DMC-GH3 | 4 | 0 | 1920 × 1920 | 3456 × 3456 | 55 % |
| DMC-GH4 | 4 | 0 | 1920 × 1920 | 3456 × 3456 | 55 % |
| DMC-GM1 | 4 | 0 | 1920 × 1920 | 3424 × 3424 | 56 % |
| DMC-GM1S | 4 | 0 | 1920 × 1920 | 3424 × 3424 | 56 % |
| DMC-GM5 | 4 | 0 | 1920 × 1920 | 3424 × 3424 | 56 % |
| DMC-GX1 | 1 | 0 | 1920 × 1280 | 4576 × 3056 | 41 % |
| DMC-GX7MK2 | 4 | 0 | 1920 × 1440 | 4592 × 3448 | 41 % |
| DMC-GX8 | 4 | 0 | 1920 × 1440 | 5184 × 3888 | 37 % |
| DMC-GX80 | 4 | 0 | 1920 × 1440 | 4592 × 3448 | 41 % |
| DMC-GX85 | 4 | 0 | 1920 × 1440 | 4592 × 3448 | 41 % |
| DMC-LF1 | 1 | 0 | 1920 × 1280 | 4000 × 2672 | 47 % |
| DMC-LX10 | 4 | 0 | 1920 × 1280 | 5472 × 3648 | 35 % |
| DMC-LX100 | 4 | 0 | 1920 × 1920 | 3088 × 3088 | 62 % |
| DMC-LX15 | 4 | 0 | 1920 × 1280 | 5472 × 3648 | 35 % |
| DMC-LX3 | 2 | 0 | 1920 × 1920 | 2736 × 2736 | 70 % |
| DMC-LX7 | 9 | 4 | 1920 × 1920 | 1368 × 1368 | 100 % or more |
| DMC-TX1 | 4 | 0 | 1920 × 1280 | 5472 × 3648 | 35 % |
| DMC-TZ100 | 4 | 0 | 1920 × 1280 | 5472 × 3648 | 35 % |
| DMC-TZ101 | 1 | 0 | 1920 × 1280 | 5472 × 3648 | 35 % |
| DMC-TZ110 | 4 | 0 | 1920 × 1280 | 5472 × 3648 | 35 % |
| DMC-TZ60 | 2 | 0 | 1920 × 1440 | 4896 × 3672 | 39 % |
| DMC-TZ61 | 4 | 0 | 1920 × 1920 | 3672 × 3672 | 52 % |
| DMC-TZ70 | 4 | 0 | 1920 × 1920 | 2992 × 2992 | 64 % |
| DMC-TZ80 | 4 | 0 | 1920 × 1440 | 4896 × 3672 | 39 % |
| DMC-TZ81 | 4 | 0 | 1920 × 1440 | 4896 × 3672 | 39 % |
| DMC-ZS100 | 4 | 0 | 1920 × 1280 | 5472 × 3648 | 35 % |
| DMC-ZS40 | 1 | 0 | 1920 × 1440 | 4896 × 3672 | 39 % |
| DMC-ZS60 | 1 | 0 | 1920 × 1440 | 4896 × 3672 | 39 % |

## RAF (Fujifilm)

143 files, 79 models, 0 with a full-size preview.

| Model | Files | Full-size files | Largest preview | Picture | Cover |
|---|---:|---:|---|---|---:|
| DBP for GX680 | 1 | 0 | 1344 × 960 | 7648 × 2704 | 17 % |
| FinePix F550EXR | 1 | 0 | 2048 × 1536 | 3248 × 2436 | 63 % |
| FinePix F770EXR | 1 | 0 | 2048 × 1536 | 3248 × 2436 | 63 % |
| FinePix HS30EXR | 1 | 0 | 2048 × 1536 | 3248 × 2436 | 63 % |
| FinePix HS33EXR | 1 | 0 | 2048 × 1536 | 3248 × 2436 | 63 % |
| FinePix HS50EXR | 1 | 0 | 2048 × 1536 | 3248 × 2436 | 63 % |
| FinePix S1 | 1 | 0 | 2048 × 1536 | 4624 × 3470 | 44 % |
| FinePix S100FS | 1 | 0 | 1600 × 1200 | 5440 × 2040 | 29 % |
| FinePix S200EXR | 1 | 0 | 2048 × 1536 | 2808 × 2108 | 72 % |
| FinePix S2Pro | 1 | 0 | 1440 × 960 | 4256 × 1424 | 33 % |
| FinePix S3Pro | 1 | 0 | 1440 × 960 | 4256 × 1424 | 33 % |
| FinePix S5000 | 1 | 0 | 1280 × 960 | 2816 × 1060 | 45 % |
| FinePix S5200 | 1 | 0 | 1600 × 1200 | 3648 × 1368 | 43 % |
| FinePix S5500 | 1 | 0 | 1280 × 960 | 2272 × 1704 | 56 % |
| FinePix S5Pro | 1 | 0 | 1440 × 960 | 4256 × 1424 | 33 % |
| FinePix S6000fd | 1 | 0 | 1600 × 1200 | 4048 × 1518 | 39 % |
| FinePix S6500fd | 1 | 0 | 1600 × 1200 | 4048 × 1518 | 39 % |
| FinePix S7000 | 1 | 0 | 1280 × 960 | 4048 × 1520 | 31 % |
| FinePix S9500 | 1 | 0 | 1600 × 1200 | 4864 × 1824 | 32 % |
| FinePix S9600 | 1 | 0 | 1600 × 1200 | 4864 × 1824 | 32 % |
| FinePix SL1000 | 1 | 0 | 2048 × 1536 | 4624 × 3470 | 44 % |
| FinePix X10 | 1 | 0 | 2048 × 1536 | 2816 × 2116 | 72 % |
| FinePix X100 | 1 | 0 | 2176 × 1448 | 4288 × 2848 | 50 % |
| GFX 100 | 4 | 0 | 4000 × 3000 | 11648 × 8736 | 34 % |
| GFX 50R | 2 | 0 | 4000 × 3000 | 8256 × 6192 | 48 % |
| GFX 50S | 2 | 0 | 4000 × 3000 | 8256 × 6192 | 48 % |
| GFX100 II | 5 | 0 | 4000 × 3000 | 11648 × 8736 | 34 % |
| GFX100RF | 6 | 0 | 4000 × 3000 | 11648 × 8736 | 34 % |
| GFX100S | 6 | 0 | 4000 × 3000 | 11648 × 8736 | 34 % |
| GFX100S II | 6 | 0 | 4000 × 3000 | 11648 × 8736 | 34 % |
| GFX50S II | 3 | 0 | 4000 × 3000 | 8256 × 6192 | 48 % |
| X-A1 | 1 | 0 | 1920 × 1280 | 4896 × 3264 | 39 % |
| X-A10 | 1 | 0 | 1920 × 1280 | 4896 × 3264 | 39 % |
| X-A2 | 1 | 0 | 1920 × 1280 | 4896 × 3264 | 39 % |
| X-A3 | 1 | 0 | 1920 × 1280 | 6000 × 4000 | 32 % |
| X-A5 | 1 | 0 | 1920 × 1280 | 6000 × 4000 | 32 % |
| X-A7 | 1 | 0 | 1920 × 1280 | 6000 × 4000 | 32 % |
| X-E1 | 1 | 0 | 1920 × 1280 | 4896 × 3264 | 39 % |
| X-E2 | 1 | 0 | 1920 × 1280 | 4896 × 3264 | 39 % |
| X-E2S | 1 | 0 | 1920 × 1280 | 4896 × 3264 | 39 % |
| X-E3 | 2 | 0 | 1920 × 1280 | 6000 × 4000 | 32 % |
| X-E4 | 3 | 0 | 4416 × 2944 | 6240 × 4160 | 70 % |
| X-E5 | 3 | 0 | 4416 × 2944 | 7728 × 5152 | 57 % |
| X-H1 | 2 | 0 | 1920 × 1280 | 6000 × 4000 | 32 % |
| X-H2 | 3 | 0 | 4416 × 2944 | 7728 × 5152 | 57 % |
| X-H2S | 3 | 0 | 4416 × 2944 | 6240 × 4160 | 70 % |
| X-M1 | 1 | 0 | 1920 × 1280 | 4896 × 3264 | 39 % |
| X-M5 | 4 | 0 | 4416 × 2944 | 4992 × 3328 | 88 % |
| X-Pro1 | 1 | 0 | 1920 × 1280 | 4896 × 3264 | 39 % |
| X-Pro2 | 2 | 0 | 1920 × 1280 | 6000 × 4000 | 32 % |
| X-Pro3 | 2 | 0 | 4416 × 2944 | 6240 × 4160 | 70 % |
| X-S1 | 1 | 0 | 2048 × 1536 | 2816 × 2116 | 72 % |
| X-S10 | 3 | 0 | 4416 × 2944 | 6240 × 4160 | 70 % |
| X-S20 | 3 | 0 | 4416 × 2944 | 6240 × 4160 | 70 % |
| X-T1 | 1 | 0 | 1920 × 1280 | 4896 × 3264 | 39 % |
| X-T10 | 1 | 0 | 1920 × 1280 | 4896 × 3264 | 39 % |
| X-T100 | 1 | 0 | 1920 × 1280 | 6000 × 4000 | 32 % |
| X-T2 | 2 | 0 | 1920 × 1280 | 6000 × 4000 | 32 % |
| X-T20 | 2 | 0 | 1920 × 1280 | 6000 × 4000 | 32 % |
| X-T200 | 1 | 0 | 1920 × 1280 | 6000 × 4000 | 32 % |
| X-T3 | 2 | 0 | 4416 × 2944 | 6240 × 4160 | 70 % |
| X-T30 | 2 | 0 | 4416 × 2944 | 6240 × 4160 | 70 % |
| X-T30 II | 3 | 0 | 4416 × 2944 | 6240 × 4160 | 70 % |
| X-T30 III | 3 | 0 | 4416 × 2944 | 6240 × 4160 | 70 % |
| X-T4 | 3 | 0 | 4416 × 2944 | 6240 × 4160 | 70 % |
| X-T5 | 4 | 0 | 4416 × 2944 | 6000 × 4000 | 73 % |
| X-T50 | 3 | 0 | 4416 × 2944 | 7728 × 5152 | 57 % |
| X100F | 2 | 0 | 1920 × 1280 | 6000 × 4000 | 32 % |
| X100S | 1 | 0 | 1920 × 1280 | 4896 × 3264 | 39 % |
| X100T | 1 | 0 | 1920 × 1280 | 4896 × 3264 | 39 % |
| X100V | 2 | 0 | 4416 × 2944 | 6240 × 4160 | 70 % |
| X100VI | 3 | 0 | 4416 × 2944 | 7728 × 5152 | 57 % |
| X20 | 1 | 0 | 2048 × 1536 | 4000 × 3000 | 51 % |
| X30 | 1 | 0 | 2048 × 1536 | 4000 × 3000 | 51 % |
| X70 | 1 | 0 | 1920 × 1280 | 4896 × 3264 | 39 % |
| XF1 | 1 | 0 | 2048 × 1536 | 2816 × 2116 | 72 % |
| XF10 | 1 | 0 | 1920 × 1280 | 6000 × 4000 | 32 % |
| XQ1 | 1 | 0 | 2048 × 1536 | 4000 × 3000 | 51 % |
| XQ2 | 1 | 0 | 2048 × 1536 | 4000 × 3000 | 51 % |
