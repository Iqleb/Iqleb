# ALAC encoder

This page describes how Iqleb writes Apple Lossless (ALAC) audio to M4A files: what the output holds, which sources are refused, where the encoder comes from, and how it is verified. The encoder is an in-house Rust port of Apple's Apache-2.0 encoder and adds no dependency.

## Status

M4A output (`.m4a`, `--to m4a` on the command line) is available from every audio input and from video containers. Every route that ends in M4A is beta. The tier follows the ALAC row of the [media engine decision](../../architecture/decisions/media-engine.md#codec-and-container-table): Apple's license file was recorded on 2026-11-15, but the Apple patent search, which was not run, and the graduation checklist are still open.

### Which M4A files use this encoder

Every M4A file made from an audio file goes through this encoder. From a video, an AAC or ALAC stream is normally copied into the M4A packet for packet, without the encoder, so an M4A made from a video with AAC sound holds AAC and not ALAC. This page does not describe copied files. [Copy or decode](video.md#copy-or-decode) lists what happens to each codec, and when an option turns the copy of an ALAC stream into a decode and encode.

### Options

On the command line, `--sample-rate` and `--channels` apply to M4A output. The quality and bitrate flags are refused, and the desktop app has no audio options for M4A. M4A to M4A is refused unless `--sample-rate` or `--channels` is given. See the [options model](audio.md#options-model).

### Sample depths

ALAC holds integer samples. The encoder writes M4A output at 16, 24 or 32 bits.

| Source samples | Written as | Note |
|---|---|---|
| 16, 24 or 32-bit integer | The same depth | None |
| Narrower than 16 bits, such as 8-bit PCM | 16-bit | None |
| 32-bit float | 24-bit | The conversion reports the change (`audio-bit-depth-reduced`), unless the source is MP3 or Ogg Vorbis |
| 64-bit float | 32-bit | The conversion reports the reduction (`audio-bit-depth-reduced`) |

Integer samples are stored exactly when neither the sample rate nor the channels change. Float samples are rounded to the integer depth, and samples beyond full scale are clipped. A 32-bit float has 24 bits of precision, so it is written at 24 bits; see [Defaults and when the stream changes](audio.md#defaults-and-when-the-stream-changes).

The encoder itself also accepts 20-bit samples, but no route produces 20-bit ALAC, because the sample formats of an audio stream have no 20-bit variant.

### Channels

M4A output holds 1 to 8 channels. Files with 3 to 8 channels carry a `chan` layout box with one of Apple's layout tags, as listed in `ALACAudioTypes.h` of macosforge/alac; for example, tag 113 is C L R (center, left, right) and tag 116 is C L R Cs (the same with a back center).

A source can name its speakers with a speaker mask; [Channel order and speaker masks](audio.md#channel-order-and-speaker-masks) lists the masks and the default layout for each channel count.

With 1, 2, 3, 5 or 6 channels, the output always has the default layout. A source that names other speakers, such as 5.1 with side speakers, converts and carries the note `audio-speakers-moved`. A mono source that names only the front left speaker counts as the default layout and carries no note.

For 4, 7 and 8 channels the header leaves only one layout that fits. This table shows the layout that is written and the sources that are refused:

| Channels | Layout that is written | Refused |
|---|---|---|
| 4 | Front left, front right, center, back center. The header lists no quadraphonic tag. | Any four-channel source that does not name this layout, such as a quad source |
| 7 | 6.1 with back speakers, the only seven-channel tag | A source whose mask names seven other speakers, such as 7.0. 6.1 with side speakers (mask `0x70F`) is not refused: its channels are put into the order of the written layout, without a note. |
| 8 | Two front pairs (front left and right, and left and right of center) and no side speakers, the only eight-channel tag | Any 7.1 source that does not name this layout |

These refusals have the kind `write-failed`, and no output is written. The message is `Failed while writing 'OUT': ` followed by one of these sentences:

| Channels | Sentence |
|---|---|
| 4 | `ALAC has no quad layout: its only four-channel layout is front left, front right, centre, back centre, so a quad source (front left, front right, back left, back right) is refused` |
| 7 | `the only seven-channel layout of ALAC is 6.1 with back speakers, so a source that names seven other speakers, such as 7.0, is refused` |
| 8 | `ALAC has no 7.1 layout with side speakers: its only eight-channel layout puts them in front, left and right of centre, so a 7.1 source with side speakers, or with no speaker names, is refused` |

WAV and FLAC output hold all of these sources. A source with 9 to 32 channels is refused with `audio-target-channels`; see [Options the target cannot honor](audio.md#options-the-target-cannot-honor). A source with more than 32 channels is refused with `audio-channel-limit`.

### Tags

Tags are written as `ilst` items:

| Tag | Item |
|---|---|
| Title | `©nam` |
| Artist | `©ART` |
| Album | `©alb` |
| Album artist | `aART` |
| Genre | `©gen` |
| Comment | `©cmt` |
| Year | `©day` |
| Track number | `trkn` |
| Disc number | `disk` |
| Cover art | `covr` |

Cover art is carried when it is JPEG, PNG or BMP. A picture of any other type, such as WebP or GIF, is left out and reported as a dropped tag field (`audio-tags-dropped`); see [Metadata](audio.md#metadata).

### File layout

The file holds `ftyp` (`M4A `), then `moov`, then `mdat`.

- `moov` holds `mvhd`, one `trak` (`tkhd`, `mdhd`, `hdlr`, `smhd`, `dinf`, `stbl`) and, when there are tags, `udta/meta/ilst`.
- The sample entry is `alac`. It holds the `alac` configuration box and, for 3 to 8 channels, the `chan` layout box after it. Both come from the [magic cookie](#encoder-rules) that the encoder returns.
- The sample tables are `stts`, `stsc`, `stsz` and one chunk in `stco`, or in `co64` when the file passes 4 GiB.
- All times use version 1 boxes and a zero creation time, so the output is deterministic.

The muxer streams the packets into a 64-bit `mdat` while it encodes. It then builds `moov` and shifts the packets forward by the length of `moov` through the staging file, as the video remux writer does. This puts `moov` at the front and keeps memory bounded.

## Encoder rules

The encoder takes interleaved 32-bit samples that are right-aligned in the declared depth, and returns one ALAC packet per call. The caller splits the stream into packets (4,096 frames each, with a shorter final packet) and writes the container.

The encoder also returns the magic cookie, Apple's name for the settings that a decoder needs. It holds the 24-byte ALAC configuration and, for 3 to 8 channels, a complete `chan` layout box after it. The muxer splits the two and writes them as separate boxes in the `alac` sample entry. The cookie reports the largest packet and the average bit rate seen so far, so the muxer asks for it after the last packet.

| Rule | Behavior |
|---|---|
| Depths | 16, 20, 24 and 32 bits. Anything else is refused with a message that names the depth. The audio pipeline, not the encoder, widens a source narrower than 16 bits. |
| Channels | 1 to 8. The encoder keeps the channel order that it is given; the muxer first puts the channels into the order of Apple's layout tags. |
| Packet | 1 to 4,096 whole frames. A packet shorter than 4,096 frames carries the partial-frame flag and a 32-bit length. |
| Out-of-range samples | A sample wider than the depth is truncated to it (sign-extended from the declared depth), as Apple's encoder does when it reads packed bytes. |
| State | Predictor coefficients and the last mixing resolution persist across packets, as in Apple's encoder. The same input always produces the same bytes. |
| Escape | A packet that would not be smaller than raw PCM is stored uncompressed, as in Apple's encoder. |

## Provenance and license

The port follows [macosforge/alac](https://github.com/macosforge/alac) at `c38887c5c5e64a4b31108733bd79ca9b2496d987` (2016-05-11), which was read as the primary source.

| Rust file in `core/src/audio/alac/` | Apple source |
|---|---|
| `golomb.rs` | `ag_enc.c` (adaptive Golomb coding, zero-run mode) |
| `predictor.rs` | `dp_enc.c` (`init_coefs`, `pc_block`) |
| `matrix.rs` | `matrix_enc.c` (stereo mixing, shifted-off bytes) |
| `encode.rs` | `ALACEncoder.cpp` (`EncodeStereo`, `EncodeMono`, `Encode`, escape packets, `GetMagicCookie`) |
| `bits.rs` | `ALACBitUtilities.c` (`BitBufferWrite`) |

These parts of Apple's code are not ported:

- The fast-mode stereo path (`EncodeStereoFast`), which is off by default in Apple's encoder.
- The platform assembly.
- The `VERBOSE_DEBUG` filler code.
- The specialized 4- and 8-tap loops of `pc_block`, whose general loop computes the same values.

### Apache-2.0 terms

Apache-2.0 section 4 is met in three places:

- Each ported file keeps Apple's copyright line and the Apache-2.0 notice, and says that the file was changed. This is a legal notice, which `AGENTS.md` allows in code.
- The license text is in `public/licenses/ALAC-Apache-2.0.txt`.
- The About dialog has an entry for Apple's ALAC code.

The encoder shares the license text and the About entry with the ALAC decoder. Apple's repository has no `NOTICE` file.

### Patents

Section 3 of Apache-2.0 grants a royalty-free patent license that is "irrevocable (except as stated in this section)": it ends for a licensee who starts patent litigation over the work. It covers only the claims that a contributor can license and that its contribution, alone or combined with the work, necessarily infringes. It does not cover the patents of others. The search for Apple patents was not run, and this project has no record of a search for patents of others ([recorded findings](../../architecture/decisions/media-engine.md#r1-findings-recorded-2026-11-15)). This is not legal advice.

### Dependencies

The encoder adds nothing to `Cargo.toml`, `Cargo.lock` or `deny.toml`, so `cargo xtask deny` has nothing to check for it.

## One deliberate difference from Apple's code

The difference is from a comment in Apple's code, not from what that code does. In `ALACEncoder.cpp`, the comment on the channel maps names an LFE (low-frequency effects) element for 5.1, but the table under it writes a plain single-channel element in that slot. The port copies the table, not the comment, so its bytes equal those of Apple's encoder. Decoders treat the two element types alike.

## Verification

The repeatable tests are in `core/tests/audio_alac/`:

| Check | File | Result |
|---|---|---|
| Round trips through the independent test decoder for every depth, 1 to 8 channels, six signal shapes (noise, tone, silence, sparse, full-scale, ramp) and packet-edge lengths | `round_trips.rs` | Bit-exact |
| WAV and FLAC sources through Iqleb's own readers, then ALAC and back | `source_files.rs` | Bit-exact |
| WAV and FLAC to `.m4a` and back to WAV through the shipped decoder; layout, tags, cover art, files over one copy block | `m4a_output.rs` | Bit-exact |
| Property tests over random sample bits, shaped signals and lengths up to two packets | `properties.rs` | Bit-exact; packets stay under Apple's output bound |
| Byte equality with Apple's encoder for 48 generated signals, pinned as digests of its packets | `reference_digests.rs` | Identical |

`m4a_output.rs` round-trips real files through the shipped decoder and M4A reader. The packet-level tests use an independent test-only decoder (`support/decoder.rs`), so the encoder is not checked only against code written alongside it.

These checks ran outside that test suite. The first two are development runs:

| Check | Result |
|---|---|
| `.m4a` files from the command line decoded by ffmpeg (development only), 16 and 32-bit, mono, stereo and 5.1, compared with ffmpeg's own decode of the source WAV | 6 of 6 identical; ffprobe reports `alac` and the 5.1 layout |
| Byte equality with Apple's encoder on generated files | 960 of 960 cases identical |
| Fuzz target `alac_encode` (`core/fuzz/fuzz_targets/alac_encode.rs`, seeds in `core/fuzz/corpus/alac_encode/`) | 1,800 s on 2026-11-08 without a crash, timeout or out-of-memory error ([fuzz campaigns](../../engineering/fuzz-campaigns.md)) |

### Byte equality on 960 generated files

Apple's `ALACEncoder.cpp`, `ALACDecoder.cpp`, `ag_*.c`, `dp_*.c`, `matrix_*.c` and `ALACBitUtilities.c` at `c38887c` were compiled into a throwaway program (development only, not in the repository). That program and the Rust encoder encoded the same 960 generated files, and the packet bytes were compared. The files covered:

- depths of 16, 20, 24 and 32 bits
- 1 to 8 channels
- six signal shapes
- 1, 7, 100, 4,096 and 5,000 frames

All 960 were identical, and Apple's decoder returned every input exactly. The throwaway program and the generator script are not kept, so the run is a development record, not a repeatable test.

### Pinned digests of Apple's packets

`reference_digests.rs` is the repeatable check of byte equality. Its digests were made on 2026-12-24 from the same Apple sources: the `c38887c5c5e64a4b31108733bd79ca9b2496d987` archive from GitHub, SHA-256 `98635ece42fb1c3fceb75eaa4b5164d866e09f0195b3e7ec4085f1123c5e272f`, built outside the repository with GCC.

The build encoded 48 streams, each 9,000 frames at 44,100 Hz in packets of 4,096 frames:

- Four integer-only signals: a triangle wave with noise, noise, full-scale steps and sparse clicks. The noise signal covers the full range at 16, 20 and 24 bits and the negative half at 32 bits.
- Depths of 16, 20, 24 and 32 bits.
- 1, 2 and 6 channels.

Apple's decoder returned every input exactly.

For each stream, the test holds the FNV-1a 64-bit digest of Apple's packets, each preceded by its length as a big-endian 32-bit number. The test builds the same signals itself.

To repeat the measurement, feed those signals to `ALACEncoder::Encode` in the default (not fast) mode. 20-bit samples go in as three little-endian bytes, shifted left by four bits.

## Limits and cancellation

The encoder allocates a fixed set of 4,096-frame buffers and one packet at a time, so its memory does not grow with the stream. It never reads or writes a file.

Cancellation, the sample, channel and output limits, and the output-size ceiling belong to the audio pipeline that calls it (`convert_audio`). Their values and messages are in [Limits and refusals](audio.md#limits-and-refusals) and [Cancellation](audio.md#cancellation).

## Implementation and tests

| Part | Where |
|---|---|
| Output format | `OutputFormat::M4a` |
| Encoder (`AlacEncoder`, `AlacStreamConfig`); `cookie()` returns the magic cookie | `core/src/audio/alac/` |
| M4A muxer and `PcmEncoder` (`M4aEncoder`) | `core/src/audio/m4a/write.rs` |
| Decoder and M4A reader (round-trip counterpart) | `core/src/audio/alac/decode.rs`, `core/src/audio/m4a/read.rs` |
| Tests | `core/tests/audio_alac/`, with the test-only decoder in `core/tests/audio_alac/support/decoder.rs` |
