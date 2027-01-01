# Audio formats specification

This page describes how Iqleb converts audio: the containers and codecs by tier, the PCM pipeline, the sample, rate and channel rules, the metadata mapping, the options model, the limits with their refusal wording, and what inspection reports.

WAV, AIFF, FLAC, M4A (ALAC), CAF and AU are inputs and outputs. MP3 and Ogg Vorbis are inputs only.

| Format | Input extensions | Output extensions | Default output |
|---|---|---|---|
| WAV | `.wav`, `.wave` | `.wav`, `.wave` | FLAC |
| AIFF | `.aiff`, `.aif`, `.aifc` | `.aiff`, `.aif` | FLAC |
| FLAC | `.flac` | `.flac` | WAV |
| M4A | `.m4a` | `.m4a` | FLAC |
| CAF | `.caf` | `.caf` | FLAC |
| AU | `.au`, `.snd` | `.au` | FLAC |
| MP3 | `.mp3` | none | WAV |
| Ogg Vorbis | `.ogg`, `.oga` | none | WAV |

The default output is the format that the command line writes when no output format is given.

These decisions explain the design:

- [Audio and video engine](../../architecture/decisions/media-engine.md): which decoders and encoders are used, and why.
- [Families and cross-family routes](../../architecture/decisions/product-boundary-families-and-routes.md): what the audio family includes.
- [Route options](../../architecture/decisions/family-scaffolding-and-route-options.md): how the options are declared.

## Containers and codecs by tier

Audio is converted in the Iqleb process, in Rust only. There is no helper process and no operating-system codec. The only lossy encoders are G.711 µ-law and A-law in AU output.

| Container or codec | Read | Write | Tier | Engine |
|---|---|---|---|---|
| WAV (PCM, 32 and 64-bit float) | yes | yes | Stable | in-house reader and writer |
| AIFF and AIFC (PCM, 32 and 64-bit float) | yes | yes | Stable | in-house reader and writer |
| FLAC | yes | yes | Beta | in-house decoder and encoder |
| Ogg container, Vorbis | yes | no | Beta | in-house Ogg page reader; Symphonia `vorbis` decoder |
| MP3 | yes | no | Beta | Symphonia's Layer III frame decoder; in-house tags, frame sync and gapless trimming |
| ALAC in M4A, decoder | yes | no | Beta | in-house M4A reader; in-house ALAC decoder ported from Apple's Apache-2.0 reference |
| ALAC in M4A, encoder | no | yes | Beta | in-house port of Apple's Apache-2.0 encoder and an in-house M4A muxer; see [ALAC encoder](alac-encoder.md) |
| CAF (linear PCM, 32 and 64-bit float, FLAC, ALAC, MP3) | yes | PCM and float | Beta | in-house reader and writer; the FLAC, ALAC and MP3 decoders are the ones FLAC, M4A and MP3 use |
| AU and SND (PCM, 32 and 64-bit float, G.711 µ-law and A-law) | yes | yes | Beta | in-house reader and writer; in-house G.711 |
| AAC, HE-AAC, raw AAC (ADTS), Opus, AMR, WMA | no | no | Unsupported | none qualifies |
| Vorbis and MP3 encoders | no | no | Unsupported | none qualifies |
| WavPack, Monkey's Audio | no | no | Unsupported | none qualifies |

For the unsupported rows, see [Formats Iqleb does not convert](unsupported-and-beta.md). A codec that is not in the table is not converted either.

### What the beta codecs wait for

The tier of each codec follows the [engine decision](../../architecture/decisions/media-engine.md). A route is stable or beta as a route, never because of its file extension; see [Beta routes](../beta-routes.md). A beta codec becomes stable only when the engine decision records the named primary source and the [graduation checklist](../beta-routes.md#graduating-a-route-to-stable) holds.

This table lists the codecs with a recorded source. The engine decision holds the findings of [2026-11-15](../../architecture/decisions/media-engine.md#r1-findings-recorded-2026-11-15) and [2026-12-24](../../architecture/decisions/media-engine.md#r2-findings-recorded-2026-12-24), and the [open checklist items](../../architecture/decisions/media-engine.md#graduation-decision-no-row-graduates). CAF and AU are beta too; [Beta routes](../beta-routes.md) gives the reason for each of their routes.

| Codec | Primary source | Still missing |
|---|---|---|
| FLAC | The Xiph license page, recorded 2026-11-15 | The checklist |
| Ogg container, Vorbis decoder | The Xiph license page for Ogg and the Xiph Vorbis README, recorded 2026-11-15 | The checklist |
| MP3 decoder | The Fraunhofer statement on the MP3 licensing program, recorded 2026-12-24 | The checklist |
| ALAC decoder | Apple's Apache-2.0 license file and the decoder's provenance, recorded 2026-11-15 | The checklist |
| ALAC encoder | Apple's Apache-2.0 license file, recorded 2026-11-15 | The Apple patent search, which was not run, and the checklist |

### Codecs inside video containers

AAC, Opus and AMR are unsupported as audio input and output, yet they travel inside video containers. On copy-only routes, Iqleb copies video and audio streams, such as H.264, HEVC, Dolby Vision, AAC, VP9, AV1, Opus and AMR, and MPEG-TS and MPEG-PS streams, into a new container; it never encodes or decodes them. See the [video format page](video.md#core-rule) and the [media engine decision](../../architecture/decisions/media-engine.md#copy-only-routes-2026-11-18).

The audio of a video file reaches the audio converters through [Video to audio](video.md#video-to-audio).

### What audio conversion does not do

Iqleb does not edit tags, trim, fade, normalize, equalize or mix audio, and it does not change speed or pitch.

### Rules for lossy encoders

The [PCM pipeline](#the-pcm-pipeline) does not depend on a codec. It therefore also defines rules for lossy encoders: quality presets, bitrates and generation loss. No encoder with a quality preset or a bitrate is built. A lossy encoder is added only through a new engine decision.

### Implementation and tests: containers and codecs by tier

The audio engine is in `core/src/audio/`. Formats are registered in `core-formats/src/audio.rs`. The tier of each route is in the `matrix_row!` rows of `core-formats/src/matrix.rs` and `core-formats/src/audio.rs`.

## WAV, AIFF and FLAC

Each of the three formats converts to the other two. Their routes to and from the other formats are listed under [CAF and AU](#caf-and-au), [M4A (ALAC)](#m4a-alac), [MP3 input](#mp3-input) and [Ogg Vorbis](#ogg-vorbis).

| Route | Tier |
|---|---|
| WAV or AIFF to WAV or AIFF | Stable |
| WAV or AIFF to FLAC | Beta |
| FLAC to WAV, AIFF or FLAC | Beta |

WAV and AIFF are stable, and FLAC is beta; see [What the beta codecs wait for](#what-the-beta-codecs-wait-for). A route is as mature as its least mature end, so every route that reads or writes FLAC is beta.

A WAV, AIFF or FLAC file converts to its own format only with an encoding option, except that an AIFF-C file (`.aifc`) can be rewritten as AIFF without one; see [Same-format output](#same-format-output).

5.1 channels have the same order in all three formats, so such files convert without remapping. Files with seven channels, and files that name their own speakers, follow [Channel order and speaker masks](#channel-order-and-speaker-masks).

### WAV

| Part | Behavior |
|---|---|
| File header | RIFF, and RF64 and BW64 with a `ds64` chunk |
| Format tags | `fmt` tags 1 (PCM) and 3 (IEEE float), and `WAVE_FORMAT_EXTENSIBLE` wrapping either |
| Samples | 8-bit unsigned, 16, 24 and 32-bit integer, and 32 and 64-bit float |
| Chunks | Odd chunk padding and chunks after `data` are read. A `data` size of `0xFFFFFFFF` in a plain RIFF file reads to the end of the file |
| Container bits | A sample narrower than its container (for example 20 valid bits in 24) is carried left-justified in the container, bit for bit. The inspected bit depth is the valid bits |

WAV input is refused when it has:

- a compressed format, which the refusal names by its tag
- a sample size other than 1 to 4 bytes for integers, or 4 or 8 bytes for float
- a data chunk that declares more bytes than the file holds (a truncated file)
- a data chunk that ends inside a sample frame
- no `fmt` or no `data` chunk

#### WAV tags

Tags come from `LIST INFO`: `INAM`, `IART`, `IPRD`, `ITRK`, `ICRD`, `IGNR` and `ICMT`. `IPRT`, which ffmpeg writes for the track, is also read; when a file holds both `ITRK` and `IPRT`, the first one with a valid number counts. Text is UTF-8, or Latin-1 when it is not valid UTF-8.

An ID3v2 chunk can fill the fields that `LIST INFO` leaves empty, as [Metadata](#metadata) describes. The `bext` description becomes the comment when neither `ICMT` nor the ID3v2 chunk gives one. Other `bext` fields and chunks are not carried.

#### WAV output

WAV output holds every [sample format](#sample-formats) of the pipeline, up to 32 channels, at 1,000 to 768,000 Hz.

The writer stores `RIFF`, a 28-byte `JUNK` placeholder, `fmt `, `LIST INFO` when there are tags, and `data`. Output past 4 GiB becomes RF64: the `JUNK` chunk is rewritten as `ds64` when the sizes are known.

More than two channels use `WAVE_FORMAT_EXTENSIBLE` with a speaker mask. A source with a mask of its own gets the extensible header for one and two channels too. [Channel order and speaker masks](#channel-order-and-speaker-masks) lists the masks.

### AIFF and AIFC

| Part | Behavior |
|---|---|
| Files | `FORM AIFF` and `FORM AIFC` |
| AIFC compression types | `NONE`, `twos`, `in24`, `in32`, `sowt` (little-endian), `raw ` (unsigned 8-bit), `fl32`, `FL32`, `fl64` and `FL64` |
| Sample rate | The 80-bit extended value, as a whole number up to 4,294,967,295. A fractional rate is refused |
| 8-bit samples | 8-bit AIFF is signed and becomes offset binary exactly |
| Tags | `NAME` (title), `AUTH` (artist) and the first `ANNO` (comment). An ID3v2 chunk can fill empty fields, as [Metadata](#metadata) describes |

AIFF input is refused when it has:

- any other AIFC compression, which the refusal names
- `fl64` that does not declare 64 bits
- a `COMM` chunk that declares more frames than `SSND` holds
- a truncated `SSND`

AIFF output holds every [sample format](#sample-formats) of the pipeline, up to 32 channels, at 1,000 to 768,000 Hz. The writer stores integer samples as `FORM AIFF`, and float samples as `FORM AIFC` with `FVER` and `fl32` or `fl64`. Sizes are patched at the end. Output of more than 4 GiB is refused, because the format has 32-bit sizes (`AIFF holds at most 4 GiB`).

### FLAC

| Part | Behavior |
|---|---|
| Header and metadata | An optional ID3v2 prefix, and `STREAMINFO`, `VORBIS_COMMENT` and `PICTURE` blocks (the front cover, else the first picture) |
| Frames | Fixed, LPC, constant and verbatim subframes, every stereo assignment and wasted bits |
| Sample size | 4 to 32 bits. A depth that is not 8, 16, 24 or 32 is widened to the next with its low bits zero. A file with 20-bit samples is therefore read as 24-bit. FLAC output of it declares 24-bit samples and stores the zero low bits as wasted bits |

FLAC input is refused when a frame disagrees with `STREAMINFO` in rate, depth, channels or block size, when it uses reserved codes, and when the file ends early.

#### FLAC verification

The decoder checks every frame header (CRC-8) and every frame (CRC-16). The decoded sample count must match `STREAMINFO`, and the MD5 signature over the decoded samples is compared at the end. A mismatch is a read failure (`read-failed`), and nothing is published. An MD5 mismatch names the MD5 signature.

A signature of all zeroes is not checked, and a length of zero means unknown. When the file declares neither a length nor a signature, as one written to a pipe, the frame or sample numbers must follow on from the first frame, so that a lost or repeated frame is not silent.

#### FLAC tags

These Vorbis comments are read, and the first value of a repeated key counts:

- `TITLE`, `ARTIST`, `ALBUM`, `ALBUMARTIST` and `GENRE`
- `TRACKNUMBER` with `TRACKTOTAL` (or `TOTALTRACKS`)
- `DISCNUMBER` with `DISCTOTAL` (or `TOTALDISCS`)
- `DATE` (or `YEAR`)
- `COMMENT` and `DESCRIPTION`

For the two totals, the last value of a repeated key counts.

#### FLAC output

| Part | Behavior |
|---|---|
| Blocks | Block size 4096 (1152 at levels 0 to 2) |
| Metadata | A Vorbis comment block always, and a `PICTURE` block (front cover) when there is cover art. `STREAMINFO` is patched at the end with the length, frame sizes and MD5 |
| Sample formats | 8, 16, 24 and 32-bit integer. A 32-bit float source is written as 24-bit and a 64-bit float source as 32-bit, each with a note unless the source codec is lossy |
| Sample rates | 1,000 to 655,350 Hz. A higher rate is resampled with a note |
| Channels | Up to 8 |

`--flac-level 0` to `8` sets the compression level; the default is 5. Every level is lossless.

| Level | Predictors | Stereo modes tried |
|---|---|---|
| 0 | Fixed | none |
| 1 and 2 | Fixed | left/side, side/right and mid/side |
| 3 to 8 | Fixed and LPC (order 6, 8 or 12, with the half order tried as well) | left/side, side/right and mid/side |

### Channel order and speaker masks

The order of the decoded channels is kept, except for [seven channels](#seven-channels) when the target holds the other 6.1 order.

ALAC stores the center first. Its decoder puts the channels into the WAV order, as [M4A channel order](#m4a-channel-order) describes, and M4A output stores the center first again.

#### Default masks

WAV output with three or more channels uses these masks for a source without a mask of its own. Such a source with one or two channels gets a plain header without a mask, which means the default.

| Channels | Default mask |
|---|---|
| 1 | `0x4` |
| 2 | `0x3` |
| 3 | `0x7` |
| 4 | `0x33` (front and back pairs) |
| 5 | `0x37` |
| 6 | `0x3F` |
| 7 | `0x13F` (`0x70F` for a source with side speakers) |
| 8 | `0x63F` |
| More than 8 | 0 |

#### Masks a source keeps

A source keeps its speaker mask when the mask names exactly as many speakers as the file has channels and is not the default for that count. Any other mask is read as the default. A mono mask that names only the front left speaker (`0x1`), which some writers give any mono file, is also read as the default.

A mask that the source keeps can come from a WAV, FLAC, CAF or AIFF file, or from a FLAC track in a video. WAV and FLAC output store it and keep its channel order. FLAC output names it in a `WAVEFORMATEXTENSIBLE_CHANNEL_MASK` comment. These layouts therefore stay as they are:

| Layout | Mask |
|---|---|
| Four channels in the center layout: front left, front right, center, back center | `0x107` |
| 5.1 with side speakers | `0x60F` |
| 6.0 | `0x707` |
| 7.0 | `0x637` |
| 7.1 with a second front pair, left and right of center, in place of the side speakers | `0xFF` |

`0x70F` (6.1 with side speakers) counts as a second default for seven channels, not as a mask of the source's own:

- A file that declares it, and a seven-channel FLAC file without another mask, keep it into a WAV output.
- FLAC output writes no comment for it, because a FLAC file without a comment already means this layout.
- AIFF, AU, CAF and M4A output puts the channels into the order of the other 6.1 layout, without the note `audio-speakers-moved`.

An ALAC file with four channels is read in the center layout, and one with eight channels in the `0xFF` layout.

#### Where a mask is read from

- A FLAC file names its order in the `WAVEFORMATEXTENSIBLE_CHANNEL_MASK` comment, as ffmpeg writes it. A FLAC stream copied out of a video keeps its comment.
- A CAF or AIFF file names its order in the bitmap of a `chan` or `CHAN` chunk. The layout tag `0x00730004`, which ffmpeg writes for the center layout, is also read. Other layout tags and channel descriptions are not read.

Both are used only when they name one speaker per channel.

#### Output that stores no mask

AIFF, AU and CAF output store no mask. A source with a mask of its own keeps its samples and order there and is reported as `audio-speakers-moved`. The output is read with the default speakers again, so a 7.0 source is read as 6.1.

Four or eight channels from an M4A file lose the names of their speakers in AIFF, AU and CAF output, and that file does not go back to M4A.

#### M4A (ALAC) output

M4A (ALAC) output carries the default layouts except quad and 7.1 with side speakers, and also the four-channel center layout and, for eight channels, `0xFF`. For a mask of its own on one, two, three, five or six channels, it reports `audio-speakers-moved`.

It refuses these sources by name, with the kind `write-failed`; the [ALAC encoder](alac-encoder.md#channels) page gives the messages:

- four channels other than the center layout, such as a quad source, because Apple's ALAC header has no quad tag. A four-channel source without a mask of its own counts as quad
- eight channels other than `0xFF`, such as 7.1 with side speakers or with no speaker names
- seven channels that name seven other speakers

#### Seven channels

FLAC names a back center and two side speakers for 6.1. The back left and back right of another 6.1 source therefore play from the side speakers of a FLAC file. M4A, whose 6.1 has back speakers alone, names them back speakers again.

The order of the seven channels depends on the source:

| Seven-channel source | Order |
|---|---|
| A FLAC file without another speaker mask, and every file that declares the mask `0x70F` | back center, left, right after the LFE channel |
| A source whose mask names seven other speakers | the order of its mask |
| Every other source, which includes every AU file | left, right, back center after the LFE channel |

When the target holds a different order from the source, the pipeline reorders the channels. AIFF, AU and CAF output of 6.1 is written with left, right, back center after the LFE channel, without a label. They keep the order of a mask that names seven other speakers.

### Truncated files

A file that ends before the audio it declares is a read failure and nothing is published. Iqleb does not keep the frames that could be read.

### What is not carried

- a WAV channel mask that names more or fewer speakers than the file has channels (read as the default for the count, without a note)
- WAV cue chunks, and `bext` fields beyond the description
- AIFF markers and instrument chunks
- FLAC seek tables, cue sheets and application blocks
- every tag beyond the ten fields in [Metadata](#metadata)

### Implementation and tests: WAV, AIFF and FLAC

The readers and writers are in `core/src/audio/wav.rs`, `core/src/audio/aiff.rs` and `core/src/audio/flac/`. All three formats are in-house safe Rust and add no dependency to `Cargo.lock`, because the in-house code is the cheaper choice for each:

| Part | Lines |
|---|---|
| WAV reader and writer | 395 |
| AIFF reader and writer | 371 |
| FLAC decoder | 636 |
| FLAC encoder | 809 |
| MD5 | 86 |
| Shared chunk parsing, bit I/O, raw PCM decoding and format dispatch | 693 |

That is about 3,000 lines in all. Symphonia would add about 25 crates for formats that are small to own. The in-house encoder leaves no need for `flacenc`, which was not evaluated.

The channel order tests use these fixture folders, each with a `generate.py`:

| Folder in `core/tests/fixtures/` | Content |
|---|---|
| `six-one/` | 6.1 files written by ffmpeg 6.1.1; `generate.py` rebuilds them |
| `seven-one/` | 7.1 files with a second front pair, in the formats of `six-one/` and in M4A |
| `seven-zero/` | 7.0 files, in the formats of `six-one/` |
| `centre-four/` | Four-channel files in the center layout, in the formats of `six-one/` |

## CAF and AU

Iqleb reads and writes Core Audio Format (`caf`) and Sun/NeXT AU (`au`). `snd` is another input extension of AU. Every route is beta:

| Route | Tier |
|---|---|
| CAF or AU to WAV, AIFF, FLAC, M4A, CAF or AU | Beta |
| WAV, AIFF, FLAC, MP3, M4A or Ogg Vorbis to CAF or AU | Beta |

CAF to CAF and AU to AU are not refused, because the codec inside can differ. ALAC, FLAC or MP3 in CAF becomes linear PCM, and AU switches between PCM and G.711 with `--au-encoding`. The desktop app asks for an AU encoding first; see [Same-format output](#same-format-output).

These cases are not covered:

- `.aac` (raw AAC, ADTS) input and output. It is unsupported like all other AAC; see [Formats Iqleb does not convert](unsupported-and-beta.md).
- CAF output with ALAC or FLAC inside.
- `ulaw` and `alaw` payloads in CAF.
- CAF `chan` channel layouts, except the layout tag of four channels in the center layout and a bitmap that names one speaker per channel; see [Channel order and speaker masks](#channel-order-and-speaker-masks).
- AU adaptive PCM.
- Tag editing.

### CAF

#### What the CAF reader accepts

A CAF file starts with a `caff` header (version 1), followed by chunks with 64-bit sizes. `desc` must come first; `kuki`, `pakt`, `info` and `data` can follow in any order, and unknown chunks are skipped. A `data` size of -1 reads to the end of the file. Tags come from the `info` chunk; see [Metadata](#metadata).

| Codec | What is read |
|---|---|
| Linear PCM | 8-bit (signed in CAF, becomes offset binary exactly), 16, 24 and 32-bit integer, and 32 and 64-bit float; big or little endian; packed one frame per packet |
| FLAC | A `flac` description, with or without a `kuki`; see [FLAC in a CAF file](#flac-in-a-caf-file) |
| ALAC | An `alac` description with the ALAC `kuki` (bare or inside an `alac` atom) and a `pakt` table of variable-size packets. The length is the table's valid frames, with its priming frames skipped |
| MP3 | An `.mp3` description with a `pakt` table; see [MP3 in a CAF file](#mp3-in-a-caf-file) |

#### FLAC in a CAF file

With a `kuki` that holds `fLaC` and the `STREAMINFO` block, the packets are read as a FLAC stream, so the frame CRCs and the MD5 signature are checked as for `.flac`. The length is the one in `STREAMINFO`, or the `pakt` valid-frame count when `STREAMINFO` has none.

FFmpeg writes FLAC in CAF without a `kuki`. For such a file:

- The rate and channels come from `desc`, and the sample size comes from the first frame.
- The audio ends with the `data` chunk. The frame counts in the `desc` and `pakt` of such a file are false, so they are not used.
- The frame CRCs and the order of the frames are still checked.

#### MP3 in a CAF file

The `.mp3` description has `0` bytes per packet, and the `pakt` table gives the size of each packet, which is one Layer III frame. The decoder is the one that [MP3 input](#mp3-input) uses, so the samples are 32-bit float and equal those of the MP3 the packets came from.

- The rate and channels come from the frame headers and must agree with `desc`. The frame length comes from the headers, not from `desc`.
- The length is the table's valid frames or, when that count is 0, its packets less the priming and remainder frames. The priming frames are skipped in both cases. There is no Xing or LAME header to read.
- The route is beta exactly as `.mp3` is; see [What the beta codecs wait for](#what-the-beta-codecs-wait-for).

#### What the CAF reader refuses

Two kinds of codec are refused by name:

- AAC (`aac `, `aach`, `aacp`). AAC is under an active patent pool, so Iqleb has no AAC decoder.
- Every other codec, such as `ima4`, `ulaw`, `alaw` and `opus`. The message names the four-character code.

These files are also refused:

| Part of the file | Refused when |
|---|---|
| Sample rate | It is fractional or zero |
| Linear PCM | It is not packed (12 or 20 bits in a wider container), or it is 64-bit integer |
| Chunks | A chunk size is negative or oversized, the first chunk is not `desc`, `desc` or `data` is missing, or the file is cut inside a declared chunk |
| Packets | The packet table lists more packets than it holds, or a packet is larger than its configuration allows |
| MP3 packets | There is no packet table, the packets have a fixed size, or a packet lies past the `data` chunk or is not exactly one whole frame of the stream's layer, rate and channels |
| MP3 frames | They are Layer I or II, or free-format |

#### CAF output

CAF output holds every [sample format](#sample-formats) of the pipeline, up to 32 channels, at 1,000 to 768,000 Hz. It is linear PCM only, little-endian: `caff`, `desc`, an `info` chunk when there are tags, then `data`, whose size is patched at the end. 8-bit samples are written signed.

FLAC, ALAC and MP3 payloads are read-only. ALAC output is M4A only, and the ALAC encoder is not offered inside CAF.

### AU

#### What the AU reader accepts

The reader takes the `.snd` header (data offset, data size, encoding, rate, channels) and these encodings:

- Big-endian PCM at 8 (signed, becomes offset binary exactly), 16, 24 and 32 bits
- 32 and 64-bit float
- G.711 µ-law (encoding 1) and A-law (encoding 27), decoded to 16-bit

A data size of `0xFFFFFFFF` reads to the end of the file. A partial last frame is dropped. The annotation field is read as tags.

#### What the AU reader refuses

- G.721, G.722 and G.723 adaptive PCM (encodings 23 to 26) and every other encoding number, each by name
- A data offset inside the header or past the end of the file
- A data size larger than the file
- Zero channels, or more than 65,535
- A file cut inside the header or the annotation

#### G.711

µ-law and A-law decoding and encoding use the ITU-T G.711 tables, computed in-house. µ-law has two codes for zero (`0x7F`, `0xFF`); both decode to 0, and 0 encodes as `0xFF`.

Inspection reports the codec as `G.711 µ-law` or `G.711 A-law`, lossy, 8-bit. A lossless source written as G.711 therefore reports `audio-lossy-encode`, and a lossy source reports `audio-generation-loss`.

#### AU output

| `--au-encoding` | What is written |
|---|---|
| `pcm` (default) | The source's depth: 8-bit signed, 16, 24 and 32-bit, 32 and 64-bit float |
| `mulaw`, `alaw` | One byte per sample from 16-bit input. A deeper source is reduced to 16-bit first (`audio-bit-depth-reduced`) |

- Any sample rate from 1,000 to 768,000 Hz is held, up to 32 channels. G.711 telephony uses 8,000 Hz, which Iqleb does not force.
- Tags go into the annotation as `KEY=value` lines. Without tags, the header is a bare 24 bytes.
- Output past 4 GiB is refused (`AU holds at most 4 GiB`).

### Implementation and tests: CAF and AU

`caf` and `au` are registered in `core-formats/src/audio.rs`. The readers and writers are `core/src/audio/caf/` and `core/src/audio/au.rs`, and G.711 is `core/src/audio/g711.rs`. The containers use no dependency of their own: they are small and fully specified, so rule 9 of the [dependency policy](../../engineering/dependency-policy.md) keeps them in-house.

`core/tests/audio_caf_au/` checks the committed fixtures in `core/tests/fixtures/caf_au/` for exact PCM at every depth, byte order and endianness, G.711 against independent tables, and each refusal. It also runs the hostile cases: every prefix, every flipped byte, lying offsets, sizes, counts and packet tables, chunk floods, and random payloads. The fuzz targets `caf_decode` and `au_decode` replay their seeds in `core/tests/fuzz_conversions.rs`.

`generate.py` in the fixture folder rebuilds the fixtures and the fuzz seeds:

- The fixtures are synthetic signals that the tests recompute.
- The ALAC files reuse the packets of the M4A fixtures and must decode to the same samples as the M4A.
- The `mp3-*.caf` files reuse the frames of the MP3 fixtures and must decode to the same samples as the MP3.

The fixtures have two limits:

- They are not recordings from a phone or a telephone line. A real iPhone voice memo is AAC or ALAC, and the ALAC path is the one the fixtures exercise.
- No Apple tool wrote the MP3-in-CAF fixtures. The `pakt` conventions they follow (priming frames, one frame per packet) come from the CAF specification, not from a file that Apple's encoder produced.

## M4A (ALAC)

Iqleb reads and writes M4A files that carry Apple Lossless (ALAC). The [ALAC encoder](alac-encoder.md) page describes the output.

| Route | Tier |
|---|---|
| M4A to WAV, AIFF, FLAC, M4A, CAF or AU | Beta |
| WAV, AIFF, FLAC, MP3, Ogg Vorbis, CAF or AU to M4A | Beta |

The ALAC decoder and encoder are beta, so every route is beta; see [What the beta codecs wait for](#what-the-beta-codecs-wait-for).

M4A to M4A is refused unless `--sample-rate` or `--channels` is given; see [Same-format output](#same-format-output).

### M4A input

| Part | Behavior |
|---|---|
| Container | ISO BMFF with a `moov` box before or after `mdat`, 32 and 64-bit box sizes, `stco` or `co64` chunk offsets, any `stsc` chunk layout, and `stsz` sizes |
| Track | The one `soun` track. Chapter and text tracks are ignored |
| Codec | ALAC, from the `alac` sample description or a QuickTime `wave` box (including a `frma` prefix) |
| Packets | Compressed and uncompressed (escape) packets of any length up to 65,536 samples, and every mixing, shift and predictor mode Apple's decoder reads |
| Channels | 1 to 8 |
| Sample size | 16, 24 and 32-bit samples keep their size. 20-bit samples are read as 24-bit, left-justified, and their inspected bit depth is 20 |
| Sample rate | Comes from the ALAC configuration, not from `mdhd`. A file whose configuration declares a rate outside 1,000 to 768,000 Hz is refused (`audio-sample-rate`) |

### M4A channel order

ALAC stores the center first: C L R for three channels, up to C, Lc, Rc, L, R, Ls, Rs, LFE for eight. The reader reorders the channels to the WAV order (L R C LFE …) that WAV, AIFF and FLAC share, as Apple's channel layout table and ffmpeg do, so 5.1 and 7.1 convert in place.

Four channels are marked as the center layout (L R C Cs), so a WAV output gets mask `0x107` rather than quad. Eight channels are marked as two front pairs and a back pair, mask `0xFF`. A `chan` box is not read.

### Length and gapless playback

The length is the `stts` total. It is trimmed as follows:

- A single edit (`elst`, version 0 or 1, after any zero-length empty edit) trims the start and the length, rescaled from the movie and media timescales. An edit in a file with no `mvhd` timescale is read in samples.
- With no edit, or an edit that covers the whole track, iTunes `iTunSMPB` data trims the priming and padding.

A packet table that ends before that length is refused. Packets that hold more audio than `stts` declares are cut to the declared length, as any trim is; packets that hold less are refused.

### M4A tags

Tags are read from `ilst` in `moov/udta/meta`, with or without the `meta` version field: `©nam`, `©ART`, `©alb`, `aART`, `trkn`, `disk`, `©day`, `©gen`, `©cmt` and `covr` (JPEG, PNG or BMP). Without `©gen`, the genre is the number in `gnre` when it is one of the 80 standard genres.

A damaged tag list is ignored; the audio is not refused.

### Refused by name

- AAC in any profile: AAC-LC, HE-AAC, HE-AAC v2, AAC-LD, AAC-ELD, AAC Main and others, named from the `esds` audio object type. AAC is under an active patent pool, so Iqleb has no AAC decoder
- MP3 in MP4
- every other sample description (`'Opus'`, `'fLaC'` and so on)
- encrypted `enca` audio
- a file with a video track, more than one sound track or more than one sample description
- fragmented MP4 (`moof`)
- compact sample sizes (`stz2`)
- an edit list with several segments or a delayed start
- ALAC versions, depths, channel counts and packet lengths outside the format

### Damaged files

A truncated file is refused, never shortened. The reader applies these checks:

- Every box size is checked against its parent and the file.
- At most 65,536 boxes are walked per level.
- The `moov` box is read only up to 32 MiB.
- Sample tables must hold the entries they declare and agree with each other.
- Each packet must lie inside the file and be no larger than its configuration allows.
- Each ALAC packet must hold every channel with one sample count, no reserved bits and no data past its end.

### M4A memory

The reader keeps the sample table beside the usual chunk buffers and charges it to the memory ledger. The table takes 4 bytes per packet plus 8 per chunk, a few KiB per minute of CD audio, and the 32 MiB `moov` cap bounds it.

Opening a file reads the `moov` box (at most 32 MiB) and its chunk offsets into memory before the ledger first charges the decoder. A file near that cap therefore briefly holds up to about three times as much before any sample is decoded.

### Implementation and tests: M4A (ALAC)

`m4a` is registered in `core-formats/src/audio.rs`.

| Part | File |
|---|---|
| M4A reader | `core/src/audio/m4a/read.rs` |
| M4A muxer | `core/src/audio/m4a/write.rs` |
| ALAC decoder | `core/src/audio/alac/decode.rs` |
| ALAC encoder | `core/src/audio/alac/` |
| Box header and sibling walk | `core/src/iso_bmff.rs` |
| `stts`, `stsc`, `stsz`, `stco`, `co64` and `elst` row parsers | `core/src/iso_bmff/tables.rs` |

#### Decoder source and license

The decoder is a Rust port of the decoder half of Apple's reference code ([macosforge/alac](https://github.com/macosforge/alac) at `c38887c`, Apache License 2.0, read 2026-10-27), about 600 lines. The M4A reader is about 900 lines of in-house ISO BMFF parsing. Neither adds a dependency to `Cargo.lock`.

Symphonia's ALAC decoder is not used, although the media engine decision allows it. Rule 9 of the [dependency policy](../../engineering/dependency-policy.md) makes in-house code the default, and the work is small and fully specified by Apple's source. A port of Apple's own contribution is also covered by the patent grant in section 3 of Apache-2.0, which, as the media engine decision notes, does not cover Symphonia's independent reimplementation.

The ported files keep Apple's copyright line and a change notice. `public/licenses/ALAC-Apache-2.0.txt` holds the license, and the About dialog lists it.

#### Code shared with the video reader

Video remuxing has its own ISO BMFF reader in `core/src/video/bmff/`, typed on the video packet model. Both readers share the box header and sibling walk and the row parsers. Each keeps its own refusal wording, limits and allocation guards, and the shared parsers return a fault that each side maps to that wording.

The `ilst` tag items are not shared: the audio reader fills typed tags and `iTunSMPB` gapless data, and the video reader keeps generic text pairs.

#### Tests

`core/tests/audio_m4a/` covers:

- the committed ffmpeg files in `core/tests/fixtures/m4a/`, checked bit for bit against their source samples at 16 and 24 bits and 1, 2, 6 and 8 channels, plus full-scale noise that ffmpeg stores uncompressed. `generate.py` rebuilds the files with ffmpeg from integer signals the tests recompute
- files built with a test-side writer, for 20 and 32-bit, every channel count, edits, gapless data, table layouts and every refusal
- the hostile cases: every prefix, every flipped byte, corrupt compressed packets, lying tables and boxes, box floods, an oversized `moov`, bounded memory and cancellation
- `memory_grows_only_by_the_sample_table`, which checks that only the sample table grows with the file

The ignored `differential` tests (development only) compare with ffmpeg's decoder, and round-trip WAV through ffmpeg's ALAC encoder and Iqleb back to WAV and FLAC.

No file written by iTunes, Music or a phone recorder has been tested, and no 20 or 32-bit compressed file from Apple's encoder.

## MP3 input

MP3 converts to WAV (the default), AIFF, FLAC, M4A, CAF and AU. There is no MP3 output, because no encoder qualifies (see [Formats Iqleb does not convert](unsupported-and-beta.md)).

Every MP3 route is beta; see [What the beta codecs wait for](#what-the-beta-codecs-wait-for).

### Which MP3 files are read

Iqleb reads MPEG-1, MPEG-2 and MPEG-2.5 Layer III, mono or two channels (stereo, joint stereo, dual channel), at a constant or variable bit rate, from 8,000 to 48,000 Hz.

These files are refused with the kind `read-failed`:

- MPEG Layer I and II audio named `.mp3`. The message names the layer.
- Free-format streams. The message names "free-format MP3"; see [why they are unsupported](unsupported-and-beta.md#audio-and-video).
- A file with no confirmed frame.

### Decoded MP3 samples

Samples are 32-bit float, exactly as the decoder produces them:

- WAV keeps them as float.
- AIFF writes AIFF-C `fl32`.
- FLAC takes 24-bit integers. That is the same 24-bit precision, and the source is lossy, so there is no bit-depth note. Samples beyond full scale are clipped, as the pipeline does for every float source.

### MP3 length and gapless trimming

| First frame | Length |
|---|---|
| Xing or Info frame | It states the frame count. With a LAME (or FFmpeg `Lavf`/`Lavc`) extension, the encoder delay plus the 529-sample decoder delay is dropped from the start and the padding from the end, so the output holds exactly the samples that were encoded |
| VBRI frame | It states the count without gapless values |
| Neither | Every decoded frame is kept and the length is not declared, so progress has no fraction and inspection no duration |

A frame count that the audio bytes could not hold (fewer than 24 bytes per frame) is ignored.

### Joined MP3 files

When at least two frames follow the counted ones and the header does not say that the song fills the file, they are read as the next song. The songs are decoded in order, each trimmed by its own header, and the length is not declared. The tags are those of the first song.

After a song without a frame count, or with a count that leaves no audio, the rest of the file is decoded untrimmed as one song.

After a song with a frame count, audio of another kind is left out:

- For a song of another version, rate or channel mode, each of its frames is counted as skipped.
- Layer I, Layer II or free-format audio that starts right after the song or after tags is counted as one skipped frame.

### Damaged MP3 frames

To start the stream, a frame header must be followed by another of the same version, layer, rate and channel mode, or by the end of the audio.

- Junk between frames, a damaged header, or a frame of another rate or channel mode is skipped up to the next confirmed frame.
- A frame that the decoder refuses becomes silence of the frame's length, so the timing holds.
- One to three bytes left after the last frame that begin a frame header (the file was cut inside it) count as one skipped frame. Other bytes there, such as padding, are not counted.

The decoder counts all of these cases except the other bytes at the end, and the count is reported as the [`audio-frames-skipped` note](#notes).

### MP3 tags

ID3v2.2, 2.3 and 2.4 tags are read at the start of the file. Several tags in a row are all read, and the first value of a field wins. ID3v1 and ID3v1.1 at the end then fill the fields that are still empty.

The fields come from these frames and their ID3v2.2 three-letter forms:

| Frame | How it is read |
|---|---|
| `TIT2`, `TPE1`, `TALB`, `TPE2` | Title, artist, album and album artist |
| `TRCK`, `TPOS` | Track and disc |
| `TDRC` or `TYER` | Year |
| `TCON` | An ID3v1 genre number, alone or in brackets, becomes its name |
| `COMM` | Only with an empty description; iTunes-style described comments are not the comment |
| `TXXX` or `TXX` | A user text frame described as `comment` fills an absent comment |
| `APIC` | The front cover, else the first picture |

Text can be Latin-1, UTF-16 with or without a byte-order mark, UTF-16BE or UTF-8. The reader handles whole-tag unsynchronization (2.2, 2.3) and per-frame unsynchronization, grouping and data-length flags (2.4). Compressed and encrypted frames are skipped. Frames outside the ten fields, other than user text frames, are skipped without being held in memory.

An ID3v1 block and an APEv2 tag (with or without its header) at the end of the file are not decoded as audio.

These are not carried: ReplayGain, chapters, lyrics, the Xing seek table, APEv2 and Lyrics3 tags, ID3v2 frames outside the ten fields, and the ID3v1 genre when an ID3v2 tag has none and the number is outside the 80 standard genres.

### Oversized and malformed MP3 tags

| Case | Result |
|---|---|
| A tag declares more bytes than the file holds | Read failure |
| A frame declares more than the rest of its tag | The frame ends the tag |
| A user text frame (`TXXX` or `TXX`) is over 2 MiB + 3 bytes | The frame is skipped |
| A recognized standard text frame is over 2 MiB + 3 bytes | Refused before it is read (`audio-tag-limit`), naming the frame's declared size |
| A picture frame is over 16 MiB + 1 KiB | Refused before it is read (`audio-art-limit`), naming the frame's declared size |

Smaller frames are read and held to the limits in [Limits and refusals](#limits-and-refusals).

### Implementation and tests: MP3 input

Symphonia's `symphonia-bundle-mp3` 0.6.1, with only its `mp3` feature, decodes each Layer III frame; `symphonia-core` 0.6.1 is its interface. A panic in the decoder is caught and refused as a read failure.

Iqleb owns the tag reader, the frame sync, the Xing, LAME and VBRI parsing and the gapless trim (`core/src/audio/mp3`), because Symphonia's own demuxer syncs through ID3 tags as if they were audio and resyncs without counting. The count of skipped frames is `PcmDecoder::damaged_frames`.

## Ogg Vorbis

Ogg Vorbis is an input only. `.ogg` and `.oga` files that hold one Vorbis stream convert to WAV (the default), AIFF, FLAC, M4A (ALAC), CAF and AU.

Every route is beta; see [What the beta codecs wait for](#what-the-beta-codecs-wait-for).

There is no Ogg or Vorbis output, because no Vorbis encoder qualifies. Opus is unsupported in both directions. See [Formats Iqleb does not convert](unsupported-and-beta.md).

### Which Ogg files are read

`.ogg` means Ogg Vorbis, and `.oga` is accepted as input. `.opus` is not registered, so it is refused as an unsupported input. An `.ogg` or `.oga` file whose first stream is not Vorbis is refused by name: Opus, FLAC, Speex, Theora video, or an unrecognized codec.

A file that holds more than one stream is refused, and nothing is published. This covers interleaved streams (several audio streams, or video with audio) and chained streams (one stream after another, including the same stream twice).

Every page's capture pattern, version, flags, CRC-32, serial number and sequence number is checked, and packets are joined across pages.

### Vorbis samples, length and tags

Samples are 32-bit float at the stream's own rate, mono or stereo. WAV and AIFF keep 32-bit float; FLAC and M4A write 24-bit integers, as for any 32-bit float source, but without a bit-depth note, because the source is lossy (see [Defaults and when the stream changes](#defaults-and-when-the-stream-changes)).

A stream with more than two channels is refused by name (above 32 channels, by the channel limit). The decoder gets 3 to 5-channel streams, and some 5.1 streams, wrong, so Iqleb does not convert multichannel Vorbis.

The granule position of the last page declares the length, which is read from the end of the file before decoding. Decoding drops the samples that the first and last audio pages mark as padding, so the output has exactly the frames the stream declares. A page whose granule position goes back, or that ends a packet without one, is refused.

Tags come from the Vorbis comment header, read like the one in FLAC (see [FLAC tags](#flac-tags)). `METADATA_BLOCK_PICTURE` (base64 FLAC picture blocks) supplies the cover art: the front cover, else the first picture.

### Bounds on Vorbis headers and packets

| Part | Limit |
|---|---|
| Header packet | 22.4 MiB: the 16 MiB cover art limit in base64, the 1 MiB tag text limit and 64 KiB more |
| Audio packet | 1 MiB |
| Entries a codebook declares | 131,072 |

The decoder's tables are sized from the setup header before they are built, and charged to the memory ledger. A few hundred bytes that declare gigabytes of tables are therefore refused (`audio-needs-memory`) before any allocation.

### Damaged and incomplete Ogg files

Pages are not resynchronized. A bad checksum, a missing page, a truncated page or packet, and a damaged audio or setup packet are read failures (`read-failed`), and nothing is published.

What happens at the end of the file depends on whether the last page carries the end-of-stream flag (RFC 3533, section 6):

| Last page | What follows it | Result |
|---|---|---|
| With the flag | Nothing, or only zero bytes | The file converts. Zero bytes are padding and are ignored |
| With the flag | Any other bytes | Refused as a chained stream |
| Without the flag | Nothing | The file converts up to that page's granule position, and the note `audio-end-missing` says that the end is missing |
| Without the flag | Bytes that are not a page, including zero bytes | Read failure (`read-failed`) |

### Implementation and tests: Ogg Vorbis

`core/src/audio/ogg.rs` reads the container and `core/src/audio/vorbis.rs` the stream. The Ogg container, the identification and comment headers, the picture decoding and the setup-header table count are in-house.

Vorbis audio decoding is `symphonia-codec-vorbis` 0.6.1 with `symphonia-core` 0.6.1, under the [media engine decision](../../architecture/decisions/media-engine.md). The Symphonia demuxer is not used. The decoder's panics are caught and reported as a damaged file.

## The PCM pipeline

Every route decodes to PCM and encodes from PCM. A decoder yields chunks: interleaved, little-endian samples in one sample format, at one sample rate, in one channel layout. An encoder consumes them.

| Part | Rule |
|---|---|
| Chunk | At most 65,536 samples (`CHUNK_SAMPLES`), that is `CHUNK_SAMPLES / channels` frames, before any rate change. On every call, the pipeline tells the decoder the most frames it may return. It refuses a chunk that is empty, larger than asked, or in a different format from the one the stream declared. |
| Sample rate | 1,000 to 768,000 Hz. |
| End of stream | A stream with no frames is refused as an empty input (`empty-input`) and nothing is published. |
| Reading before audio | A decoder can read in bounded steps that yield no audio yet. The pipeline checks for cancellation between steps. Only the M4A decoder has such steps. |
| Output | The encoder writes to a seekable sink that the pipeline owns, so a header can be patched when the frame count is known. |
| Memory | O(chunk), never the whole file, plus a container's own table of packet sizes (M4A, and ALAC or MP3 in CAF); see [Memory](#memory). |
| Threads and panics | The pipeline adds none. The code around each codec catches the panics of a dependency, as other routes do. |

### Sample formats

The sample formats are `U8` (offset binary), `S16`, `S24` (3 bytes), `S32`, `F32` and `F64`, all little-endian. Integer and float formats round-trip bit-exact.

`F64` carries 53 bits of precision. A target that holds only integers or `F32` therefore takes its widest format and reports `audio-bit-depth-reduced`.

### Channel layouts

A stream has at least one channel. Mono, stereo, 5.1 (six channels) and 7.1 (eight channels) are named; every other count is a plain count.

[Channel order and speaker masks](#channel-order-and-speaker-masks) describes the channel order, which outputs keep a speaker mask, and when the note `audio-speakers-moved` is reported.

### Defaults and when the stream changes

By default a conversion preserves sample rate, channel count and bit depth, and an unchanged stream passes through byte for byte. The stream changes in exactly these cases, and each change is reported as a [note](#notes), except a change to a sample format that holds every source sample, the change of a lossy source from 32-bit float to integers with at least 24 bits, and a reordering of seven channels:

| Change | When it happens | What it does |
|---|---|---|
| Resampling | The user sets a sample rate, or the target cannot hold the source rate. A target that holds a list of rates takes the smallest listed rate at or above the source, else the largest. A target that holds a range takes the nearest rate in it. | Band-limited windowed-sinc conversion; see [Resampling](#resampling). |
| Channel remix | The user sets a channel count, or the target holds fewer channels than the source. | Only mono to stereo (each sample duplicated) and stereo to mono (the average of the two). |
| Bit depth | The target cannot hold the source format. The narrowest format with at least the precision of the source is chosen when the target has one; otherwise the widest the target holds. A lower precision is reported, and so is every change of a lossless float source to integers. | Integer to integer by scaling, rounded to nearest with halves away from zero and clipped, with no dither. Float to integer is clipped to full scale. An integer written to a wider format is exact. A 32-bit float has 24 bits of precision, so it goes to 24-bit integers, and that change rounds and clips. |
| Channel order | The source has seven channels in one 6.1 order and the target holds the other. | Moves the back center channel before or after the left and right channels that follow the LFE channel (no note); see [Seven channels](#seven-channels). |

Any other channel conversion is refused (`audio-target-channels`). There is no 5.1 or 7.1 downmix, because the container channel orders differ and a downmix is a mix, which the [media editing rule](../../architecture/decisions/product-boundary-families-and-routes.md) excludes. A source with more channels than the target holds therefore converts only to a target that holds that count.

### Resampling

The resampler is in-house: a streaming windowed-sinc filter with a Blackman window.

- The half-width is 16 input samples at the cutoff. It is wider when downsampling, so the cutoff follows the lower of the two Nyquist frequencies.
- The kernel table has 512 phases, with linear interpolation between phases.
- Each output sample is divided by the sum of its weights, so a constant signal keeps its level.
- The signal is treated as silence before the first and after the last sample, so the first and last few milliseconds blend with silence.
- The output length is `ceil(frames × target rate / source rate)`.
- The decoder is asked for fewer frames per call when the rate rises, so a chunk's output stays near `CHUNK_SAMPLES`.

The result is deterministic: the same input gives the same bytes.

### Notes

Notes are the audio side of the [fidelity policy](../notes.md). Each has a stable code, a sentence, and a loss class that decides whether [`--fail-on-loss`](#refusing-a-conversion-that-loses-fidelity) refuses it.

| Code | Sentence | Loss |
|---|---|---|
| `audio-resampled` | `Resampled from A Hz to B Hz as requested.` or `… because CODEC cannot hold A Hz.` | yes |
| `audio-remixed` | `Duplicated mono into stereo …` or `Mixed stereo down to mono …`, then `as requested.` or `because CODEC cannot hold stereo.` | stereo to mono only |
| `audio-bit-depth-reduced` | `Reduced 24-bit samples to 16-bit samples, rounded without dither.` | yes |
| `audio-generation-loss` | `A and B are both lossy, so this conversion loses quality a second time.` | yes |
| `audio-lossy-encode` | `B is lossy, so the output drops detail the lossless source holds.` | yes |
| `audio-tags-dropped` | `3 tag fields cannot be stored in RIFF INFO chunks and were left out: album artist, disc, cover art.` | yes |
| `audio-frames-skipped` | `3 damaged frames of the source were skipped or replaced with silence.` | yes |
| `audio-end-missing` | `The source stops before its end-of-stream mark, so the end is missing; the output holds the audio up to there.` | yes |
| `audio-speakers-moved` | `The output does not name the speakers of the source, so sound may move to other speakers.` | yes |

These rules apply to some of the notes:

- `audio-generation-loss` needs a lossy source and a lossy target, and `audio-lossy-encode` a lossless source and a lossy target. A lossy source written to a lossless target carries neither, because the output is exactly what was decoded.
- `audio-bit-depth-reduced` is also reported when 32-bit float samples of a lossless source become integers of the same or a higher precision, because samples beyond full scale are clipped. An MP3 or Ogg Vorbis source gives no such note.
- `audio-frames-skipped` states the decoder's count of damaged frames. Only the MP3 decoder reports damaged frames.
- `audio-end-missing` is reported only by the Ogg Vorbis decoder.
- `audio-speakers-moved` needs a source with a speaker mask of its own and an AIFF, AU, CAF or M4A output; see [Channel order and speaker masks](#channel-order-and-speaker-masks).

#### Note kinds in conversion results

On the `convert` surfaces each note is a `NoteKind` with the same loss class:

| Code | Note kind |
|---|---|
| `audio-resampled` | `audioResampled` |
| `audio-remixed`, stereo to mono | `audioChannelsMixed` (a loss) |
| `audio-remixed`, mono to stereo | `audioChannelsDuplicated` (not a loss) |
| `audio-bit-depth-reduced` | `audioBitDepthReduced` |
| `audio-generation-loss` | `audioGenerationLoss` |
| `audio-lossy-encode` | `audioLossyEncode` |
| `audio-tags-dropped` | `audioTagsDropped` |
| `audio-frames-skipped` | `audioFramesSkipped`, whose `count` is the number of damaged frames |
| `audio-end-missing` | `audioEndMissing` |
| `audio-speakers-moved` | `audioSpeakersMoved` |

The engine's sentence is English on the command line and in `--json`. The desktop app shows each audio note as a translated notice in every interface language.

#### Refusing a conversion that loses fidelity

The command-line flag `--fail-on-loss` sets the option `fail_on_loss`. The desktop app has no setting for it.

With `fail_on_loss` set, a conversion whose plan holds any loss note is refused before anything is decoded or written. The kind is `audio-fidelity-loss`, which the command line reports as `fidelity-loss` (see [Error fields](#error-fields)), and the message is:

`Refusing to write 'OUT': the conversion would lose fidelity (CODES). Nothing was written to that path.`

Two notes are known only after decoding, so they cannot refuse early: `audio-frames-skipped`, when the decoder reports more than zero damaged frames, and `audio-end-missing`. With `fail_on_loss` set, the conversion then fails the same way once decoding ends, and the staged output is discarded. Nothing is committed, nothing is left beside the destination, and an existing destination keeps its bytes. For damaged frames, the refusal names the kind and the count (`audioFramesSkipped: 3` on the `convert` surfaces).

Without `fail_on_loss` the output is committed and carries the note, for damaged frames with the count. A damaged frame is decoded the same way, as silence, with or without `fail_on_loss`.

### Implementation and tests: the PCM pipeline

The decoder and the encoder are traits in `iqleb_core::audio` (`PcmDecoder`, `PcmEncoder`), and `convert_audio` runs them. The resampler is `core/src/audio/resample.rs`.

| Item | Behavior |
|---|---|
| `PcmDecoder::next_chunk(max_frames)` | Returns the next chunk of at most `max_frames` frames, or `None` at the end of the stream. |
| `PcmDecoder::advance()` | Does one bounded step of reading that yields no audio yet and says whether another is needed. Defaults to `false`. |
| `PcmDecoder::damaged_frames()` | The count in `audio-frames-skipped`. Defaults to 0. |
| `PcmDecoder::end_missing()` | Whether `audio-end-missing` applies. Defaults to `false`. |
| `PcmEncoder::held_layout` | Names the channel order a target holds. The pipeline reorders when it differs from the source's. |

## Metadata

Title, artist, album, album artist, track, disc, year, genre, comment and one embedded cover picture map between the tag systems through one neutral model. Track and disc are a number with an optional total, and count as one field each.

Tags are copied, never edited: a field is either carried as it was read or left out because the target has no slot for it.

| Field | ID3v2 | Vorbis comment | MP4 `ilst` | AIFF chunk | RIFF `INFO` |
|---|---|---|---|---|---|
| Title | `TIT2` | `TITLE` | `©nam` | `NAME` | `INAM` |
| Artist | `TPE1` | `ARTIST` | `©ART` | `AUTH` | `IART` |
| Album | `TALB` | `ALBUM` | `©alb` | not held | `IPRD` |
| Album artist | `TPE2` | `ALBUMARTIST` | `aART` | not held | not held |
| Track | `TRCK` | `TRACKNUMBER`, `TRACKTOTAL` | `trkn` | not held | `ITRK` |
| Disc | `TPOS` | `DISCNUMBER`, `DISCTOTAL` | `disk` | not held | not held |
| Year | `TDRC` (`TYER` in v2.3) | `DATE` | `©day` | not held | `ICRD` |
| Genre | `TCON` | `GENRE` | `©gen` | not held | `IGNR` |
| Comment | `COMM` | `COMMENT` | `©cmt` | `ANNO` | `ICMT` |
| Cover art | `APIC` | `METADATA_BLOCK_PICTURE` | `covr` | not held | not held |

MP4 tags hold a cover picture as JPEG, PNG or BMP. The first bytes of the picture decide between JPEG and PNG; otherwise the media type that the source states does, in any letter case, with `image/jpg` read as JPEG. A picture of any other type, such as WebP, is left out of M4A output and counted as a field that the target cannot hold.

### AU and CAF tags

AU and CAF map fewer fields:

| Field | AU annotation (`KEY=value` lines) | CAF `info` key |
|---|---|---|
| Title | `TITLE` | `title` |
| Artist | `ARTIST` | `artist` |
| Album | `ALBUM` | `album` |
| Track | `TRACKNUMBER` | `track number` |
| Year | `DATE` | `year` (also read from `recorded date`) |
| Genre | `GENRE` | `genre` |
| Comment | `COMMENT` | `comments` |

Neither writer stores album artist, disc or cover art.

On input, CAF also accepts `album_artist` and `disc`, and uses `track` and `date` when the usual track and year keys have no valid value. Other `info` keys (tempo, key signature and so on) are not carried.

On input, AU accepts `Track` as a fallback for `TRACKNUMBER`. An AU annotation with no recognized `KEY=` line is read whole as the comment.

### ID3v2 tags in WAV and AIFF

A WAV file may also hold an ID3v2 tag in an `id3 ` or `ID3 ` chunk, and an AIFF file in an `ID3 ` chunk. The frames the [MP3 reader](#mp3-input) reads fill the fields that `LIST INFO` or the AIFF text chunks leave empty, ahead of the `bext` description. A damaged tag there is ignored.

### Fields a target cannot hold

Every field the target cannot hold is counted in the report and produces the `audio-tags-dropped` note. A container with no tag slot (raw streams) holds no field.

Tags a source holds beyond these ten fields are not carried and are not counted.

### What a target keeps, as data

`iqleb_formats::audio_target_keeps(target)` gives these values for each audio target:

| Value | Meaning |
|---|---|
| `max_bit_depth` | The widest sample the encoder stores with its default encoding, in bits. |
| `companded_max_bit_depth` | The widest sample, in bits, of the two other encodings of AU, µ-law and A-law, which are lossy and store at most 16 bits. It is 16 for AU and absent for every other target. A surface that offers those encodings reads it in place of `max_bit_depth`. |
| `tags` | The labels of the tag fields the container holds. |

`cargo xtask gen-frontend-formats` writes the values to `src/formats.generated.ts` as `AUDIO_TARGET_KEEPS` (`maxBitDepth`, `compandedMaxBitDepth`, `tags`), keyed by the target's token.

### Implementation and tests: metadata

The neutral tag model is `AudioTags`. `AudioReport.tags` holds how many fields were carried and which were dropped. A target container that is chosen for its tag system declares it as `TagContainer` in its encoder capabilities.

`core/tests/audio_formats/target_keeps.rs` compares every row of `audio_target_keeps` with the encoder's own capabilities, the AU row with all three of its encodings.

## Options model

An encoder declares what it supports once, as `EncoderCaps`. The pipeline plans the conversion from these caps, the source stream and the user's `AudioOptions`, so a new codec registers only its caps.

### Options for each target

| Option | Command line | Desktop app (Adjust and Inspect) | Default |
|---|---|---|---|
| Sample rate | `--sample-rate <HZ>` | Sample rate: keep the source, or 8,000 to 192,000 Hz | the source rate |
| Channels | `--channels <N>` | Channels: keep the source, mono or stereo | the source layout |
| Quality preset | `--audio-quality small\|balanced\|high` | Quality, shown only for a target that declares presets | the codec's own |
| Bitrate | `--bitrate <KBPS>` | not shown | the codec's own |
| FLAC level | `--flac-level <0-8>` | FLAC compression level, FLAC only | 5 |
| AU encoding | `--au-encoding pcm\|mulaw\|alaw` | AU encoding, AU only: PCM (default), µ-law or A-law (G.711, 16-bit) | `pcm` |

The desktop panel shows exactly the controls that the target declares. The command line accepts more options for M4A, CAF and AU:

| Target | Command-line flags | Desktop controls |
|---|---|---|
| WAV, AIFF | `--sample-rate`, `--channels` | sample rate, channels |
| FLAC | `--sample-rate`, `--channels`, `--flac-level` | sample rate, channels, FLAC level |
| AU | `--sample-rate`, `--channels`, `--au-encoding` | AU encoding |
| M4A, CAF | `--sample-rate`, `--channels` | none |

Every target other than FLAC ignores `--flac-level`, and every target other than AU ignores `--au-encoding`. [`--fail-on-loss`](#refusing-a-conversion-that-loses-fidelity) applies to every target.

No target declares a quality preset or a bitrate, so the command line refuses those two flags for every audio target and the desktop app shows no quality control.

WAV and AIFF store every sample, so they have no quality or compression setting. Only a new sample rate or channel count changes their samples, and the result reports it as a [note](#notes). FLAC is lossless at every level; level 5 is the default, the usual trade between encoding time and size.

### Options the target cannot honor

A sample rate, channel count, quality preset or bitrate that the target cannot honor is refused before decoding:

| Kind | Wording |
|---|---|
| `audio-quality-unsupported` | `Cannot write 'OUT': CODEC has no quality preset setting. Remove it, or choose a codec that has one.` (or `bitrate`) |
| `audio-bitrate-range` | `Cannot write 'OUT': a bitrate of N kbps is outside the A to B kbps its codec accepts.` |
| `audio-target-sample-rate` | `Cannot write 'OUT': CODEC cannot hold N Hz; it holds LIST.` |
| `audio-target-channels` | `Cannot write 'OUT': Iqleb cannot turn A channels into B, or CODEC cannot hold B. Mono and stereo convert into each other; keep other channel counts as they are.` |

### Same-format output

WAV to WAV, AIFF to AIFF, FLAC to FLAC and M4A to M4A are refused (`unsupported-conversion`, the file is already in that format) unless an encoding option is set. The option is the sample rate or the channels for any of the four, and also the level for FLAC. Resampling and remixing are reported in the result as notes.

These conversions need no option:

- An AIFF-C file (`.aifc`) can be rewritten as AIFF.
- CAF to CAF is not refused.
- AU to AU is not refused on the command line. The desktop app asks for an AU encoding first.

The command line refuses before it plans a destination (for standard input, after it resolves `-o`) and before it prints a beta-route line. Its message names `--sample-rate` and `--channels`, and `--flac-level` for FLAC.

The desktop app disables Convert and explains the refusal in a notice:

- For WAV, AIFF, FLAC and AU, until one of the target's options is chosen.
- For M4A, always, because the desktop app has no audio options for an M4A target. The notice then says to choose another format.

### Implementation and tests: options model

| Part | Meaning |
|---|---|
| `AudioOptions.quality` | `Quality::Preset(Small, Balanced, High)` or `Quality::Bitrate(kbps)`; none by default. |
| `AudioOptions.sample_rate`, `channels` | Encoding parameters; none (preserve) by default. |
| `AudioOptions.fail_on_loss` | Refuses a conversion with any loss note. |
| `EncoderCaps.codec` | Name and whether the codec is lossy. |
| `EncoderCaps.sample_rates` | A range (`Between`) or a list (`OneOf`) of held rates. |
| `EncoderCaps.max_channels`, `formats`, `tags` | The most channels held, the sample formats held, and the tag system. |
| `EncoderCaps.quality` | Whether presets are held, and the accepted bitrate range in kbps. |

The command-line flags and the desktop controls are hand-written, not generated from the format registry; the [per-route options decision](../../architecture/decisions/family-scaffolding-and-route-options.md#per-route-options) gives the reasons.

Each audio target declares its desktop controls once, in `audioControlsFor` (`src/formats.ts`). A new codec that has quality settings adds its caps in `EncoderCaps.quality` and one line in `audioControlsFor`. A new lossy codec documents its default preset in its own section.

## Limits and refusals

Each limit is checked from the declared stream before any sample is decoded when the container states its length, and again while decoding. A header that omits or understates its length therefore cannot get past a limit.

A refusal publishes nothing: the output is staged and discarded. A value equal to its limit converts; one more is refused.

| Limit | Default | Kind | Wording |
|---|---|---|---|
| Sample rate | 1,000 to 768,000 Hz | `audio-sample-rate` | `'IN' declares a sample rate of N Hz, outside the 1,000 to 768,000 Hz Iqleb converts.` |
| Duration | 24 hours | `audio-duration-limit` | `'IN' runs 25 h 0 min, longer than the 24 h 0 min Iqleb converts in one file. Convert a shorter recording instead.` |
| Total samples (frames times channels) | 8,589,934,592 | `audio-sample-limit` | `'IN' holds N samples (frames times channels), above the L limit. Convert a shorter or lower-rate recording instead.` |
| Channels | 32 | `audio-channel-limit` | `'IN' has 33 channels, above the 32 Iqleb converts.` |
| Tag text | 1 MiB | `audio-tag-limit` | `'IN' carries S of tag text, above the L limit.` |
| Cover art | 16 MiB | `audio-art-limit` | `'IN' embeds S of cover art, above the L limit.` |
| Planned output | 32 GiB | `audio-output-limit` | `Converting 'IN' would write about S, above the L one output may hold. Convert a shorter recording instead.` |
| Working memory | the [memory share](#memory) of the conversion | `audio-needs-memory` | `Converting 'IN' needs about S of working memory, above the L this run may use. Free memory or raise IQLEB_MEMORY_BUDGET_MB, then try again.` |

The planned output is the size of the target's PCM stream, which is an upper bound for every encoder that compresses. It is checked only when the container declares its length.

The refusals for an option that the target cannot honor are listed in [Options the target cannot honor](#options-the-target-cannot-honor). The speaker layouts that M4A output refuses are listed in [M4A (ALAC) output](#m4a-alac-output).

### Error fields

On the `convert` and `inspect` surfaces a refusal is the error kind `audio-refused`. Its `errorFields` hold the values the wording was built from as strings, so a surface can word the refusal in another language:

- `refusal`: the stable kind.
- `message`: the English wording.
- `path`, or `output` for the four option refusals.
- The values of the kind:

| Kind | Fields |
|---|---|
| `audio-sample-rate` | `rate`, `min`, `max` |
| `audio-duration-limit` | `duration`, `limit` |
| `audio-sample-limit` | `samples`, `limit` |
| `audio-channel-limit` | `channels`, `limit` |
| `audio-tag-limit`, `audio-art-limit`, `audio-output-limit`, `audio-needs-memory` | `size`, `limit` (byte sizes as `1.5 MiB`) |
| `audio-quality-unsupported` | `codec`, `setting` |
| `audio-bitrate-range` | `kbps`, `min`, `max` |
| `audio-target-sample-rate` | `codec`, `rate`, `held` |
| `audio-target-channels` | `codec`, `from`, `to` |

The refusal `audio-fidelity-loss` is reported as the shared `fidelity-loss` error, with `output` and, in `kinds`, the kinds of the [notes](#notes), such as `audioResampled`.

The desktop app words every refusal in every interface language from these fields, with its own title for `audio-refused` and for `fidelity-loss`. A refusal kind it has no wording for shows `message`.

### Implementation and tests: limits and refusals

Refusals are typed: `iqleb_core::audio::Refusal`, with a stable `kind()`. `AudioLimits` holds every limit except the sample-rate range, so a surface or a test can lower them. The sample-rate range is fixed: `MIN_SAMPLE_RATE` and `MAX_SAMPLE_RATE` in `core/src/audio/pcm.rs`.

## Inspection

`inspect` reads the headers and metadata only and decodes no sample. `inspect --json` prints the audio part under `audio` for a WAV, AIFF, FLAC, MP3, M4A, Ogg Vorbis, CAF or AU input; it is `null` for every other format.

The audio part holds the declared properties of the stream:

| Property | JSON key | Absent when |
|---|---|---|
| Container | `container` | never |
| Codec | `codec` | never |
| Whether the codec is lossy | `lossy` | never |
| Duration in seconds | `durationSeconds` | the container does not declare it |
| Sample rate | `sampleRate` | never |
| Channels | `channels` | never |
| Bit depth | `bitDepth` | the codec is MP3 or Vorbis; G.711 in AU reports 8 |
| Average bitrate | `bitrateBps` | it is not declared |
| Number of tag fields present, where cover art counts as one | `tagCount` | never |
| The tags | `tags` | the file has none |
| Size of the cover picture | `coverBytes` | the file has none |
| Media type of the cover picture, as the file states it | `coverMime` | the file has none |

When they are absent, `tags`, `coverBytes` and `coverMime` are left out of the JSON; `durationSeconds`, `bitDepth` and `bitrateBps` are `null`.

`tags` has one `{ field, value }` for each of title, artist, album, album artist, track, disc, year, genre and comment that the file holds, in that order:

- `field` is the name that `AUDIO_TARGET_KEEPS.tags` uses for the tag (see [What a target keeps, as data](#what-a-target-keeps-as-data)), so a surface can say which tags a target would keep by comparing the two.
- A track or disc is written `3` or `3/12`.
- Each value is cut at 200 characters, and so is `coverMime`.

Cover art is never reported as data. Tag values are not written to any log.

### Implementation and tests: inspection

`AudioInspection::from_stream` builds the audio part from the declared properties of a stream, without decoding. It serializes with camel-case keys, and `Inspection.audio` carries it. The cut is `MAX_TAG_VALUE_CHARS` (200) characters. `core/tests/audio_formats/inspection_tags.rs` tests the tags and the cover fields.

## Implementation

### Memory

The pipeline charges a ledger, not an allocator. Before decoding and after every chunk it adds up:

- the fixed chunk buffers
- the resampler state
- the working set that the decoder reports
- the working set that the encoder reports

It records the peak and refuses the conversion when the total exceeds the memory budget. By default the budget is the memory share of the conversion: the memory cap divided among the conversions that run. The cap is a quarter of the available memory and at least 64 MiB, unless `IQLEB_MEMORY_BUDGET_MB` sets it in MiB. See [Conversion memory](tabular/parquet-arrow.md#conversion-memory).

Codecs report their own working sets, so a decoder whose tables grow in the middle of a stream is stopped at the first chunk that exceeds the budget.

The fixed part depends on the chunk and the conversion, never on the length of the file. When the sample rate, the channels or the sample format changes, it covers the decoded samples as bytes and as 64-bit floats, and the converted output in both forms.

#### Implementation and tests: memory

The working sets are `PcmDecoder::working_set_bytes` and `PcmEncoder::working_set_bytes`. The peak is `AudioReport.peak_memory_bytes`, and the budget is `AudioLimits.memory_bytes`.

### Progress, cancellation and publishing

#### Progress

Progress follows decoded duration. Reports are made:

- once at the start
- each time decoding passes another percent of the declared length, or another second when the length is undeclared
- once when the file is committed

#### Cancellation

Cancellation is checked before every chunk is decoded, before every chunk is written and before the commit. The stage names are `decode`, `encode` and `commit`. A canceled conversion publishes nothing and keeps an existing destination.

#### Publishing

Publishing is staged and atomic, as on every other route:

1. Before decoding, the output name is checked and a staging file is reserved beside it.
2. The encoder writes into the staging file.
3. The commit renames the staging file over the destination, or links it when the destination must be kept.

Any failure removes the staging file. Converting a file onto itself is refused (`output-is-input`) before the file is read.

#### Disk space

The free space of the destination is not read. The lookup that archive and video conversions use ([free disk space](archives/entries-limits-and-testing.md#free-disk-space)) is not connected to the audio pipeline.

The planned-output limit in [Limits and refusals](#limits-and-refusals) is checked first. A full disk is reported by the write as `write-failed`, and the staging file is removed.

#### Implementation and tests: progress, cancellation and publishing

`AudioProgress` carries the decoded frames, the declared total (if any) and the rate, with `fraction()`. Cancellation goes through the shared `ConversionCancellation`.

### Test harness

`core/tests/audio_pipeline/` holds a test-only lossless codec (`IQTC`, a header and raw PCM) that registers no route. It exercises the pipeline end to end:

- bit-exact round trips of every sample format
- progress
- cancellation at every chunk
- memory accounting
- atomic commit
- every limit and option refusal
- the notes

A new codec runs its own decoder and encoder through the same `convert_audio` and adds its own corpus and fuzz targets. The hostile-input suite is described in [Audio hardening](../../engineering/audio-hardening.md).

The WAV, AIFF and FLAC routes are tested end to end through `convert` in `core/tests/audio_formats/`.
