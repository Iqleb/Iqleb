# Audio hardening

This page lists the tests that hold the audio readers and writers under hostile input, the bounds on their memory and work, and the results of the mutation sweeps over the audio code. The formats themselves are described in [Audio formats](../reference/formats/audio.md).

The suites are modules of `core/tests/integration_media.rs`:

| Suite | Covers | Filter |
| --- | --- | --- |
| `core/tests/audio_hostile/` | WAV, AIFF, FLAC, MP3 and Ogg Vorbis | `audio_hostile` |
| `core/tests/audio_caf_au/` | The CAF and AU readers and writers and the G.711 tables | `audio_caf_au` |
| `core/tests/audio_m4a/` | The M4A reader and the ALAC decoder | `audio_m4a` |
| `core/tests/audio_alac/` | The ALAC encoder and the M4A writer | `audio_alac` |
| `core/tests/audio_formats/` | Conversions, tags, speaker layouts and damaged files of WAV, AIFF, FLAC, MP3 and Ogg Vorbis, including chunk reading and RF64 sizes | `audio_formats` |
| `core/tests/audio_pipeline/` | The steps that all formats share: resampling, sample formats, channel mixing, limits, memory, progress, cancellation and the commit of the output | `audio_pipeline` |

Run one suite with its filter:

```sh
cargo test -p iqleb-core --test integration_media audio_hostile
```

Two more test binaries measure allocation: `core/tests/audio_caf_au_memory.rs` and `core/tests/audio_ogg_vorbis_memory.rs`. Each is a binary of its own because it installs a tracking allocator.

## WAV, AIFF, FLAC, MP3 and Ogg Vorbis

| File in `audio_hostile/` | What it covers |
| --- | --- |
| `declared_sizes.rs` | Data, ds64, frame and sample counts far larger or smaller than the file |
| `tag_blocks.rs` | Tag text at the limit and one byte over it, oversized and false picture and comment blocks, chunk floods |
| `inconsistent_fields.rs` | Channel, rate, alignment, bit-depth, extended-rate and STREAMINFO fields that contradict each other or the frames |
| `chained_containers.rs` | Nested RIFF and FORM, the 65,536-chunk walk cap at the limit, repeated chunks, chained ID3 tags, endless metadata chains |
| `truncation.rs` | Every prefix of a small file is refused and leaves nothing behind; a FLAC file of several frames is refused at cuts 997 bytes apart |
| `corrupt_frames.rs` | A flipped byte in FLAC audio is always refused; in WAV and AIFF samples it converts with the same length |
| `bounded_work.rs` | The nine routes between WAV, AIFF and FLAC: see [Bounded work and memory](#bounded-work-and-memory) |
| `stage_cancellation.rs` | Canceling at every progress step leaves only the input; a cancel after the commit cannot undo it |
| `mp3_tags.rs` | ID3v2 text and cover art at and over the limits; frames that declare more than the tag or file holds; skipped, compressed and encrypted frames; text encodings; unsynchronization; back-to-back tags; ID3v1 and APEv2 trailers that are not decoded as audio |
| `mp3_frames.rs` | Junk between frames, a wiped header, corrupt frame bodies, a rate change in the stream, false Xing frame counts, and files with no frame; truncations 37 bytes apart and random byte flips convert or are refused cleanly |
| `ogg_pages.rs` | Ogg Vorbis pages and headers: see the list below |
| `ogg_packet_work.rs` | A setup header that asks for more decoding work in each audio packet than the [fixed allowance](#vorbis-setup-headers) is refused before decoding; one inside the allowance converts |
| `ogg_bounds.rs` | The bounds of Ogg Vorbis at N and 8N frames |
| `tiled_streams.rs` | The bounds of MP3, and cancellation of MP3 and Ogg Vorbis at every progress step |
| `differential.rs` | Ignored, development only: see [Comparison with ffmpeg](#comparison-with-ffmpeg) |

`ogg_pages.rs` covers these cases:

- a bad checksum; flipped audio bytes with valid checksums, at offsets 97 bytes apart in one page;
- truncations 211 bytes apart;
- missing pages, and unknown flags and versions;
- granules that go back or are missing, and a 25-hour granule;
- header packets among the audio packets, and a 1 MiB packet cap;
- chained streams and trailing data;
- impossible identification headers, and more than two channels;
- oversized and truncated codebooks, and a setup header that declares gigabytes of tables, which the memory ledger refuses before allocation.

### Vorbis setup headers

`core/src/audio/vorbis/packet_work.rs` refuses a setup header that exceeds either limit:

| Part of the header | Limit |
| --- | --- |
| Each mapping | 16 channel coupling steps |
| Each floor of type 0 | 131,072 curve steps: the filter order times the smaller of the bark map size and half the long block size |

### RF64 sizes

A WAV file in the RF64 form can declare a ds64 data size of `u64::MAX` or `u64::MAX - 1`. The chunk offset saturates instead of overflowing, and the file is refused. The test is `audio_formats::rf64_declared_sizes::an_rf64_ds64_size_that_saturates_the_chunk_offset_is_refused`.

## CAF and AU

| File in `audio_caf_au/` | What it covers |
| --- | --- |
| `hostile.rs` | Every prefix, every flipped byte, false AU header fields, CAF chunk sizes, missing or misordered chunks, a flood of 70,000 chunks, false ALAC tables, random payloads |
| `declared_sizes.rs` | A negative or oversized size on every chunk kind; the unknown sizes `-1` and `0xFFFFFFFF` with partial frames and trailing bytes; data sizes below their header; the 65,536-chunk walk at the limit; the first of repeated chunks counts; AU offsets and sizes at, below and past the file; annotation fields at and over the 1 MiB tag limit |
| `packet_tables.rs` | False packet counts, valid-frame counts, priming, remainder and frames per packet; sizes that are false or run past the data; over-long variable-length sizes; a 24-byte table cut at every byte; tables at the 8 MiB chunk cap and one byte over it |
| `packet_totals.rs` | A valid-frame count that includes the padding of the last packet: see [CAF packet tables](#caf-packet-tables) |
| `magic_cookies.rs` | ALAC cookies cut at every byte; false frame length, version, bit depth, channels, rice limit and atoms; cookies and desc chunks that disagree; FLAC cookies without STREAMINFO or with false blocks; false STREAMINFO fields |
| `limits.rs` | Sample rates at 1,000 and 768,000 Hz and one step beyond; rates that are not whole hertz; 32 and 33 channels; 0 and 65,536 channels; frame sizes that do not fit the channels |
| `truncation.rs` | Every prefix inside the first 128 bytes is refused by all five writers, and longer prefixes, 7 bytes apart, are refused; files of unknown size cut at every byte keep exactly the whole frames they hold; flipped header bytes convert or are refused cleanly to all five writers |
| `unsupported.rs` | Every AU encoding code from 0 to 300 and at the top of 32 bits, outside the supported set, is refused by number or name; 25 CAF codecs are refused by their four letters, and AAC by name with its reason; impossible linear PCM depths and flags |
| `g711_tables.rs` | All 256 codes of both laws against the ITU level formulas; all 65,536 samples against the Sun `g711.c` reference encoders, monotonic and within one level; every level encodes back to itself |
| `mp3_payload.rs` | MP3 audio in a CAF file decodes to the samples of the MP3 it was cut from and converts to every writer |
| `bounded_work.rs` | See [Bounded work and memory](#bounded-work-and-memory) |
| `cancellation.rs` | Canceling at every progress step, before the first step and after the commit |
| `pinned_seeds.rs` | The seeds of `caf_decode` and `au_decode` whose names contain `_refused_` are refused, and those whose names contain `_converts_` convert |
| `differential.rs` | Ignored, development only: see [Comparison with ffmpeg](#comparison-with-ffmpeg) |

The five writers are WAV, AIFF, FLAC, CAF and AU.

### CAF packet tables

ffmpeg writes a CAF file with ALAC audio so that `valid frames = packets x frames per packet`, with the `pakt` chunk after `data`. The packet table then counts the padding of the last packet as valid frames. The reader ends such a stream at the last listed packet instead of refusing it. The test is `a_valid_frame_count_that_includes_the_last_packets_padding_ends_at_the_last_packet`.

## M4A

See [M4A (ALAC)](../reference/formats/audio.md#m4a-alac) for the format.

| File in `audio_m4a/` | What it covers |
| --- | --- |
| `hostile.rs` | Every prefix, every flipped byte, corrupt and random packets, false element headers, sample tables and box sizes, the caps on box counts and on `moov`, memory growth, cancellation |
| `refusals.rs` | AAC, MP3, unknown and encrypted audio, more than one track, fragmented files, unsupported edit lists, and ALAC configurations outside the format |
| `container.rs` | Every bit depth and channel count, sample table layouts, QuickTime sound descriptions, edit lists and gapless trimming, tags, 64-bit box sizes |
| `elements.rs` | ALAC packet elements: exact packet ends, data and fill elements, partial packets, escapes, the largest packet length and rice limit |
| `predictor_edges.rs` | Two hand-built packets: see [ALAC decoder](#alac-decoder) |
| `fixtures.rs` | Files written by ffmpeg decode to their source samples and reach every lossless target; tags, cover art and inspection |
| `channel_mask.rs` | The WAV speaker mask for 3 to 8 channels |
| `numeric_genre.rs` | Numbered and written genre tags |
| `differential.rs` | Ignored, development only: see [Comparison with ffmpeg](#comparison-with-ffmpeg) |

| File in `audio_alac/` | What it covers |
| --- | --- |
| `round_trips.rs`, `properties.rs` | Encoded samples decode back exactly: every depth, 1 to 8 channels, frame counts around the packet boundaries, full-scale values, silence and generated signals |
| `source_files.rs` | WAV and FLAC sources decode back exactly |
| `reference_digests.rs` | The packets equal those of Apple's encoder: see [ALAC encoder](../reference/formats/alac-encoder.md) |
| `packets.rs` | Packet tags, the partial-frame flag, the escape fallback, the packet size bound, repeatable output |
| `config_and_cookie.rs` | Packet lengths the encoder accepts, and the fields of the magic cookie |
| `initial_predictor.rs`, `sample_depth_flags.rs`, `escape_then_tone.rs` | The predictor and the cost estimate: see [the sweep of the encoder](#alac-encoder) |
| `m4a_output.rs` | WAV and FLAC to M4A and back, `moov` before `mdat`, 8-bit sources, tags and cover art |
| `m4a_layout.rs` | The exact bytes of small files: see [M4A writer](#m4a-writer) |
| `m4a_four_channel.rs`, `m4a_eight_channel.rs`, `flac_layout_names.rs` | Speaker layouts of four and eight channels are kept through M4A and FLAC, or refused by name when ALAC cannot hold them |

## Fuzz targets

The audio fuzz targets are `wav_decode`, `aiff_decode`, `flac_decode`, `mp3_decode`, `ogg_vorbis_decode`, `m4a_decode`, `caf_decode`, `au_decode` and `alac_encode`. Their seeds replay through `core/tests/fuzz_conversions.rs`. See [`core/fuzz/README.md`](../../core/fuzz/README.md) for the targets and [Fuzz runs](fuzz-runs.md) for the runs.

`core/tests/fixtures/caf_au/generate.py` builds the CAF and AU seeds named `*_refused_*` and `*_converts_*`.

## Bounded work and memory

These tests convert the same kind of input at N and at 8N frames and compare the two reports.

| Quantity | Requirement from N to 8N |
| --- | --- |
| Memory charge | Equal, except for the packet tables below |
| Frames | Exactly 8 times; for MP3, every further copy adds the same number of frames |
| Output bytes | At most 8 times, plus 1,024 bytes; the tests other than `audio_hostile/bounded_work.rs` also allow 2% more, for FLAC |
| Progress calls | At most 8 times, and never backwards |

| Test file | Inputs | Outputs |
| --- | --- | --- |
| `audio_hostile/bounded_work.rs` | WAV, AIFF, FLAC | WAV, AIFF, FLAC |
| `audio_caf_au/bounded_work.rs` | AU PCM, AU µ-law, CAF PCM, CAF ALAC, CAF FLAC, CAF MP3, M4A ALAC | The five writers, except the input's own container |
| `audio_hostile/tiled_streams.rs` | MP3 | WAV, FLAC, CAF, AU |
| `audio_hostile/ogg_bounds.rs` | Ogg Vorbis | The five writers |

The packet table of CAF ALAC and the sample tables of M4A ALAC are charged to the memory ledger per packet, at 4 to 8 bytes per 1,024 frames. The packet table of CAF MP3 is charged at 4 bytes per packet of 1,152 frames. These charges grow with the file by design. The 8 MiB chunk cap bounds the packet tables of CAF, and the 32 MiB cap on the `moov` box bounds the sample tables of M4A.

### MP3 streams

`tiled_streams.rs` repeats `no_xing.mp3` 1, 2, 8 and 64 times and compares the reports at 8 and 64 copies. The other MP3 fixtures carry a Xing or Info frame count and the reader stops there, so a repeated copy decodes only its first copy.

### Ogg Vorbis files

An Ogg page stream cannot be repeated, and Iqleb has no Vorbis encoder. The bounds therefore use two committed files in `core/tests/fixtures/ogg-vorbis/bounds/`:

| File | Frames | Size |
| --- | --- | --- |
| `mono-8k-n.ogg` | 16,000 (N) | 7,206 bytes |
| `mono-8k-8n.ogg` | 128,000 (8N) | 38,309 bytes |

`generate.sh` in that folder made them with ffmpeg 6.1.1 (`6.1.1-3ubuntu5`) and its libvorbis encoder. The tool is not part of the repository or of `Cargo.toml`. The script mixes `sine=frequency=440` with `anoisesrc=color=white:amplitude=0.05:seed=4375` at 8,000 Hz, trims to an exact frame count and encodes mono with `-c:a libvorbis -q:a 0` and bitexact flags. The samples are synthetic, so no third-party license applies.

Run these bounds with:

```sh
cargo test -p iqleb-core --test integration_media audio_hostile::ogg_bounds
```

### Allocation peaks

`audio_caf_au_memory.rs` requires that the allocation peak of a conversion grows by at most 1 MiB from N to 8N frames, for AU, CAF PCM, CAF FLAC, CAF MP3 and M4A ALAC to each of the five writers. It also holds fixed ceilings:

| Input | Ceiling | Measured |
| --- | --- | --- |
| Each of those inputs at 8N frames, to WAV | 24 MiB | |
| False declared sizes | 1 MiB | |
| A walk of 65,536 chunks | 1 MiB | |
| A `kuki` and a `pakt` chunk at the 8 MiB cap | 64 MiB | 48 MiB |
| An AU annotation field past the cap | 40 MiB | 24 MiB |
| The widest ALAC cookie | 48 MiB | 3 MiB |

`audio_ogg_vorbis_memory.rs` requires that the peak at 8N frames is within 1 MiB of the peak at N for each of the five writers, and that it stays under 3 MiB to WAV (measured 1.5 MiB).

```sh
cargo test -p iqleb-core --test audio_caf_au_memory -- --nocapture --test-threads=1
cargo test -p iqleb-core --test audio_ogg_vorbis_memory -- --nocapture --test-threads=1
```

## Comparison with ffmpeg

These tests are ignored and for development only. They need ffmpeg on the path. The CAF and AU tests print a message and pass without it.

```sh
cargo test -p iqleb-core --test integration_media audio_hostile::differential -- --ignored
cargo test -p iqleb-core --test integration_media audio_caf_au::differential -- --ignored --nocapture --test-threads=1
cargo test -p iqleb-core --test integration_media audio_m4a::differential -- --ignored
cargo test -p iqleb-core --test integration_media audio_formats::ogg_vorbis::ffmpeg -- --ignored
```

### WAV, AIFF, FLAC and MP3

- ffmpeg decodes the AIFF and FLAC output of integer WAV sources to exactly the source samples.
- Iqleb decodes the AIFF and the 16-bit FLAC files that ffmpeg writes to the same samples.
- Five MP3 fixtures decode to the same number of samples as in ffmpeg, within 1e-3 per sample.

The tolerance for WAV, AIFF and FLAC is zero because these formats are lossless.

### M4A with ALAC

The tolerance is zero in both tests of `audio_m4a/differential.rs`:

- Six ALAC fixtures decode to the same bytes in ffmpeg as in Iqleb: five at 16 bits and one at 24 bits.
- WAV sources that ffmpeg encodes to ALAC come back from Iqleb with the source samples, directly and through FLAC: 16-bit with 1, 2 and 6 channels, and 24-bit stereo.

### Ogg Vorbis

`audio_formats::ogg_vorbis::ffmpeg_decodes_the_same_samples_from_every_fixture` compares `stereo-tagged.ogg` and `mono-22050.oga` with the libvorbis decoder of ffmpeg. Despite its name, the test does not read the other fixtures below. The tolerance is 1e-4 per sample, because two float decoders round differently.

The fixtures in `core/tests/fixtures/ogg-vorbis/` were written by ffmpeg 6.1.1 with libvorbis (`-c:a libvorbis`) from `sine` sources:

- a tagged 44.1 kHz stereo file with Arabic tags and a `METADATA_BLOCK_PICTURE` cover;
- a 22,050 Hz mono `.oga` file;
- a 48 kHz 5.1 file with a different gain per channel, which is refused because it has more than two channels;
- an Opus file named `.ogg`;
- a file with two Vorbis streams;
- two files chained with `cat`;
- the files of [Multichannel Ogg Vorbis](#multichannel-ogg-vorbis).

### CAF, AU and G.711

Results with ffmpeg 6.1.1:

- Nine of the eleven fixtures without MP3 audio decode to the same bytes in ffmpeg as in Iqleb: PCM at every depth and byte order, float, both G.711 laws and the CAF of unknown size.
- ffmpeg cannot decode the two ALAC CAF fixtures (`Not yet implemented in FFmpeg`), so they are checked against the M4A fixtures instead.
- The three CAF fixtures with MP3 audio agree within 1e-3 per sample.
- ffmpeg decodes the CAF, AU, AIFF and FLAC output of every fixture to the same samples. Float sources are not compared to FLAC.
- Iqleb decodes what ffmpeg writes to the same samples: AU `pcm_s16be` and `pcm_s24be`, and CAF `pcm_s16le`, `pcm_s16be`, `pcm_s24be` and ALAC at 16 and 32 bits.
- All 256 codes of each G.711 law decode to the same levels.
- The G.711 encoders differ. Iqleb truncates within a segment, like `g711.c` of Sun and the ITU software tools, and ffmpeg rounds to the nearest level. 512 of 65,536 µ-law codes and 964 of 65,536 A-law codes differ, always by one adjacent level.

## Multichannel Ogg Vorbis

Iqleb decodes mono and stereo Vorbis only: `MAX_DECODED_CHANNELS` is 2 in `core/src/audio/vorbis.rs`. The reason is that `symphonia-codec-vorbis` 0.6.1 decodes some streams with three or more channels incorrectly.

Four fixtures in `core/tests/fixtures/ogg-vorbis/` reproduce this. `generate.sh` there makes them with ffmpeg 6.1.1 libvorbis and `-bitexact`. Each holds one 500 Hz sine at 48,000 Hz for 0.3 s, panned with a different gain per channel in WAV order.

| File | Quality | Intended RMS ratios (WAV order) | `symphonia-codec-vorbis` 0.6.1 |
| --- | --- | --- | --- |
| `multichannel-3.0.ogg` | `-q:a 0` | 1, 0.9, 0.8 | 1, 0.310, 0.281 |
| `multichannel-quad.ogg` | `-q:a 5` | 1, 0.9, 0.6, 0.5 | 1, 1.084, 0.780, 0.679 |
| `multichannel-5.0.ogg` | `-q:a 5` | 1, 0.9, 0.8, 0.6, 0.5 | 1, 1.083, 0.976, 0.779, 0.678 |
| `multichannel-5.1.ogg` | `-q:a 0` | 1, 0.9, 0.8, 0, 0.6, 0.5 | 1, 0.931, 0.803, 0, 0.586, 0.027 |

The sample rate matters: the same layouts at these qualities decode correctly at 22,050 Hz, and at 44,100 Hz only 5.1 fails.

The reference decoder is `ffmpeg -c:a vorbis`, the native decoder, which reorders to WAV order and gives the intended gains. `-c:a libvorbis` does not reorder, so it is not the WAV-order reference.

Four ignored tests in `core/tests/audio_formats/ogg_vorbis.rs`, named `symphonia_decodes_*_vorbis_in_wav_order`, read the Ogg packets of each file, feed them to `VorbisDecoder` and pin the intended ratios within 0.02. They fail with version 0.6.1 and can be enabled when the decoder is correct:

```sh
cargo test -p iqleb-core --test integration_media --locked -- --ignored symphonia_decodes
```

### Cause

The source of `symphonia-codec-vorbis` 0.6.1, and trial changes to a copy of it, show the following:

- 5.1 at `-q:a 0`: the section "4.3.5 - Inverse Coupling" of `VorbisDecoder::decode_inner` loops `for coupling in mapping.couplings.iter()`. Section 4.3.5 of the Vorbis I specification undoes the coupling steps from the last to the first. With `.iter().rev()`, the 5.1 fixture decodes to 1, 0.905, 0.799, 0, 0.599, 0.497.
- 3.0, quad and 5.0: that change leaves them unchanged (3.0: 1, 0.310, 0.281), so their cause is not known.
- The two-channel type 2 deinterleave in `Residue::deinterleave_2` is a separate suspected defect: `channels.split_at_mut(ch0).1.split_at_mut(ch1)` addresses channel `ch0 + ch1` when `ch0 > 0`. Changing it does not change the 3.0, quad and 5.0 results either.
- The 3.0 failure also depends on sample rate and quality. At 44,100 Hz, `-q:a 0` is correct and `-q:a -1` is wrong. At 48,000 Hz, `-q:a 0` and `-q:a 3` are wrong. This points at handling that depends on the setup, such as the floor or the residue configuration that libvorbis picks per rate and quality.

The limit can be lifted with a corrected release of `symphonia-codec-vorbis`, a `[patch.crates-io]` fork or another decoder. Each is a `Cargo.lock` change under the [dependency policy](dependency-policy.md), and the cause for three, four and five channels must be known first.

## Mutation sweeps

`scripts/mutation-sweep.mjs` changes one expression at a time and runs the tests against each change; see [Mutation sweeps](../contributing/workflow/evidence-and-sweeps.md#mutation-sweeps). The tables below count the verdicts for the source that each sweep ran on.

| Verdict | Meaning |
| --- | --- |
| Killed | A test fails on the mutant. "By a new test" means that the mutant survived the tests that existed before, and the test named here was added for it. |
| Survived | Every test that ran passes on the mutant, so these tests do not detect the change |
| Equivalent | The mutant behaves like the original code, for the reason given |
| Timeout | The mutant never terminates and the limit of the sweep stops it, so the hang is detected |
| Does not compile | The mutant proves nothing about the tests and is not counted as killed |

### Coverage

The list for all of `core/src/audio/**` holds 2,967 mutants. Each takes about 3 minutes of rebuild, so the sweeps run by risk, one batch at a time. 74 of the first 245 mutants of that list ran in a batch that the tables below do not include.

A separate list of 958 mutants covers the WAV, AIFF and FLAC code:

| File | Mutants |
| --- | --- |
| `core/src/audio/aiff.rs` | 124 |
| `core/src/audio/bytes.rs` | 21 |
| `core/src/audio/flac/bits.rs` | 61 |
| `core/src/audio/flac/decode.rs` | 233 |
| `core/src/audio/flac/encode.rs` | 255 |
| `core/src/audio/formats.rs` | 61 |
| `core/src/audio/md5.rs` | 22 |
| `core/src/audio/raw.rs` | 17 |
| `core/src/audio/wav.rs` | 145 |
| `core/src/convert/audio.rs` | 19 |

Of these, 28 have run, all in `bytes.rs` and `md5.rs`. The other 930 have not.

### Running a sweep

- Generate the list with `--changed-since <commit>`, or name single mutants with `--list <file>`. A `--list` entry needs its `line` whenever its `from` text occurs more than once in the file; otherwise the sweep marks it invalid.
- Use batches of at most 4 mutants with a narrow test filter, and run every survivor again with the whole `audio_` filter.
- The tests for the WAV, AIFF and FLAC list are `cargo test -p iqleb-core --test integration_media audio_formats`.
- The tests for the ALAC files are `cargo test -p iqleb-core --test integration_media -- audio_alac audio_m4a`. The sweep of the ALAC decoder used `--timeout 600`, `CARGO_PROFILE_DEV_DEBUG=0`, `CARGO_PROFILE_TEST_DEBUG=0` and `CARGO_INCREMENTAL=0`.
- Build once before a sweep. With a cold cargo cache, the baseline run can time out.

### Resampler

`core/src/audio/resample.rs`, 36 mutants:

| Verdict | Count |
| --- | --- |
| Killed | 26 |
| Timeout | 3 |
| Equivalent | 7 |

`a_tone_near_the_input_nyquist_frequency_follows_the_reference_at_every_phase` in `core/tests/audio_pipeline/resampling_reference.rs` kills `PHASES - 1` to `PHASES - 2`. It holds the output to 3e-6 of a direct windowed sinc.

The equivalent mutants are:

- Two mutants of `u.abs() >= 1.0` in `blackman`: the table evaluates only `|u| <= 1`, and at `|u| == 1` the formula gives 0 up to about 1e-17.
- `PHASES - 1` to `PHASES + 1`: `fraction < 1`, so `phase.floor()` is at most 511 and `min` never binds.
- `(row + 1) * taps` to `(row + 2) * taps` in `low`: only the end of the slice moves, and `low[tap]` for `tap < taps` is unchanged.
- Three mutants of the `1e-12` guard on `weight_sum`: the kernel weights sum to about 1 at every phase, so the guard is never near its threshold.

### Sample formats and transforms

`core/src/audio/transform.rs` and `core/src/audio/pcm.rs`, 30 mutants:

| Verdict | Count |
| --- | --- |
| Killed | 18 |
| Equivalent | 2 |
| Does not compile | 10 |

`core/tests/audio_pipeline/sample_descriptions.rs` kills four mutants that no other test detects: the precision of `F64`, the name of `F32`, and the names `5.1` and `7.1`. The mutants that do not compile delete a match arm and leave the `match` non-exhaustive.

The equivalent mutants are:

- `+ 128` to `- 128` when packing `U8`: the result is cast with `as u8`, and `x + 128` and `x - 128` agree modulo 256.
- `is_identity()` to `false` in `apply`: the identity path only skips work, and unpack followed by pack returns the same bytes for every sample format (`every_sample_format_round_trips_bit_exact_across_many_chunks`).

### ALAC encoder

30 mutants of `core/src/audio/alac/predictor.rs` (`init_coefs` and `pc_block`) and `core/src/audio/alac/encode.rs` (the choices of shifted bytes, escape and mixing), out of 213 in the two files. The rest of `encode.rs` has no complete sweep.

| Verdict | Count |
| --- | --- |
| Killed by the existing tests | 20 |
| Killed by a new test | 9 |
| Equivalent | 1 |

The new tests are:

- `core/tests/audio_alac/initial_predictor.rs` kills three mutants of `init_coefs`. It encodes one packet of digital silence. A zero residual never adapts the coefficients, so the four written coefficients are the reference initial values 1216, -928, -64 and 0.
- `core/tests/audio_alac/sample_depth_flags.rs` kills a mutant of `bytes_shifted` that turns 24-bit packets into unshifted ones. It reads the bytes-shifted field of a compressed tone packet at every depth, mono and stereo.
- `core/tests/audio_alac/escape_then_tone.rs` kills five mutants of the cost estimate that decides whether to try compression before the escape fallback.

The equivalent mutant is `sg == 0` to `false` in `pc_block`. For a zero residual the loop changes nothing on its first step, because the coefficient step and the correction are both 0. It then breaks, because `remaining * sg` is 0.

#### The cost estimate

A mutant of the cost estimate leaves the bytes of the same packet unchanged, because the final size check still picks them. But a wrongly attempted compression adapts the coefficients of the encoder, and only a later packet that uses the adapted set shows it.

`escape_then_tone.rs` therefore encodes an escaped noise packet and then two packets of a four-sine chord, and pins the FNV-1a hash of the bytes that follow. The 8-coefficient set wins for the chord. A single tone picks the 4-coefficient set, which these mutants leave alone, so it cannot show them.

| Noise packet | Why it is needed | Mutants it kills |
| --- | --- | --- |
| 24-bit stereo with 23 significant bits | Its estimate lies within the 65,536-bit shift term of the escape size | Stereo `bytes_shifted != 0` to `== 0` and to `false` |
| 24-bit mono, full range | The mutants drop the shift term, so compression is attempted | Mono `bytes_shifted != 0` to `== 0` and to `false` |
| A mono packet of 1,245 frames | Its estimate equals the escape size, so the 64 bits of `32 + side` decide | `32 + side` to `32 - side`, which puts the estimate 64 bits under the escape size |

### ALAC decoder

`core/src/audio/alac/predictor.rs`, the decoder side (`golomb`, `residuals`, `first_order` and `predict`), 72 mutants:

| Verdict | Count |
| --- | --- |
| Killed by the existing tests | 61 |
| Killed by a new test | 4 |
| Equivalent | 6 |
| Does not compile | 1 |

`core/tests/audio_m4a/predictor_edges.rs` is the new test. It builds two packets by hand:

- The first has a 31-coefficient predictor and 40 escaped residuals of +2. Only the first-order path accumulates them into 2, 4, ..., 80. The general path, a skipped copy or a skipped accumulation gives other samples once the packet is longer than 32.
- The second cuts its last escaped residual short and expects the refusal "ends inside its residuals". The mutant gives the later refusal "shorter than its elements".

The equivalent mutants are:

- `bits.position() >= bits.len()` to `>` and to `false` in `residuals`: reading at the end of the data moves the position past it with the first prefix bit, and `overrun()` stays set. The loop ends with the same refusal, "ends inside its residuals", at the next iteration or at the final check. The zero-run branch decodes a run of 0 from missing bits, so it cannot raise the other refusal.
- `run >= 65_535` to `>` and to `false`: the largest frame is 65,536 samples (`MAX_FRAME_LENGTH`) and a run follows at least one residual. A run of 65,535 always ends the packet, and the reset of `zmode` is never read.
- `sign < 0` to `sign <= 0` and `sign > 0` to `sign >= 0` in the break condition of `predict`: the loop is filtered to `sign != 0`.

The mutant that does not compile deletes the `delta = delta.wrapping_sub(...)` statement in `predict`.

### M4A writer

`core/src/audio/m4a/write.rs`, 159 mutants:

| Verdict | Count |
| --- | --- |
| Killed by the existing tests | 145 |
| Killed by a new test | 7 |
| Timeout | 1 |
| Does not compile | 6 |

`core/tests/audio_alac/m4a_layout.rs` holds the new tests. It pins the exact bytes of five small files, which ffprobe reads, the rate field of the sample entry, and the switch from `stco` to `co64` at the 4 GiB boundary. That last test uses a sink that starts at a high offset, so no 4 GiB file is written.

| Mutant | Test and what it checks |
| --- | --- |
| `<=` to `<` in the rate of `sample_entry` | `the_sample_entry_rate_is_16_16_fixed_point_up_to_65535_hz_and_zero_above` writes 44,100, 65,535 and 65,536 Hz and reads the field |
| `>=` to `>` in the packet loop of `drain` | `a_full_packet_reaches_the_sink_as_soon_as_its_last_frame_arrives`: the final bytes are the same, so the test checks that the sink grows exactly when the packet is complete |
| `+` to `-` in `working_set_bytes` | `the_working_set_adds_the_run_buffers_to_the_copy_block` checks the 1 MiB copy block alone before `begin`, and at least the copy block plus the 128 KiB packet buffer after it |
| `sink.flush()?;` deleted in `finish` | `the_sink_is_flushed_before_the_packets_are_read_back_to_make_room_for_moov` uses a sink that refuses its first read while writes are unflushed |
| `sink.seek(SeekFrom::End(0))?;` deleted in `finish` | `a_finished_file_leaves_the_sink_positioned_at_its_end` checks that the position equals the file length |
| The arm for whole packets deleted in `stts` | `whole_packets_share_one_time_to_sample_entry` writes two whole packets and expects one `(2, 4096)` entry; one whole packet gives the same table through the `1` arm |
| The arm for a zero-byte read deleted in `shift_forward` | `a_sink_that_cannot_read_back_its_packets_fails_instead_of_looping` runs `finish` on a sink whose reads return 0 and expects an error within 20 seconds |

The timeout is `cursor > start` to `>=` in `shift_forward`. With `cursor == start` the loop copies zero bytes and sets `cursor` to `start` again, so it never ends.

The six mutants that do not compile change the length in `&[u8; 4]` in the signatures of `put`, `put_full` and `data_item`.

### M4A box reader

`core/src/audio/m4a/boxes.rs`, 38 mutants: the walkers of the top-level boxes and the child boxes, `full_box` and `sized`. The headers of child boxes are read in `core/src/iso_bmff.rs`.

| Verdict | Count |
| --- | --- |
| Killed by the existing tests | 25 |
| Killed by a new test | 8 |
| Equivalent | 1 |
| Does not compile | 4 |

The new tests are in `core/tests/audio_m4a/hostile.rs`:

| Mutant | Test and what it checks |
| --- | --- |
| `>=` to `>` in the cap on top-level boxes | `exactly_the_largest_number_of_top_level_boxes_is_read_and_one_more_is_refused` reads 65,536 boxes and refuses 65,537 |
| `-` to `+` in the check for a whole header | `one_to_seven_bytes_after_the_last_box_are_a_header_cut_short` expects the message for a cut header for 1 to 7 trailing bytes |
| `+` to `-` in the body start of a box of size 0 | `a_moov_box_with_size_zero_runs_to_the_end_of_the_file` rewrites the size of the last `moov` to 0 and expects the same samples |
| `+` to `-` in the lower bound of a 64-bit box | `a_first_box_with_a_64_bit_size_reads` starts the file with such a box; `at - 16` underflows, a panic in a debug build, only for a 64-bit box that starts below byte 16 |
| `7` to `6` in the range of impossible sizes | `every_box_size_from_2_to_7_is_impossible` tries 2 to 7 |
| `8` to `9` and `8` to `7` in the header length of a child of size 0 | `a_last_child_with_size_zero_keeps_its_whole_body` rewrites the size of the last `udta` to 0 and reads its title tag |
| The arm for a 64-bit child size deleted | `a_child_with_a_64_bit_size_keeps_its_body` rewrites the header of the last `udta` with a 64-bit size and reads its title tag |

The equivalent mutant is `&&` to `||` in `size >= 16 && *end >= at + 16`. `end` is `at + size` once `checked_add` succeeds, so `size >= 16` already gives `end >= at + 16`, and for `size < 16` both operands are false. Either operator accepts and refuses the same sizes.

The mutants that do not compile are:

- `+` to `-` in the `Read + Seek` trait bound of `top_level`;
- the only `push` deleted in the top-level walker and in the child walker, which leaves the element type of `boxes` unknown;
- the arm `Some(body) => current = body` deleted in `path`, which leaves the `match` non-exhaustive.

### Chunk reading and MD5

`core/src/audio/bytes.rs` and `core/src/audio/md5.rs`, 28 mutants:

| Verdict | Count |
| --- | --- |
| Killed by the existing tests | 13 |
| Killed by a new test | 7 |
| Equivalent | 2 |
| Timeout | 2 |
| Does not compile | 4 |

The new tests are in `core/tests/audio_formats/chunk_reading.rs` and `rf64_declared_sizes.rs`:

- `the_flac_md5_matches_known_digests_at_every_padding_length` kills three mutants of `md5.rs`. FLAC writes and checks its MD5 with the same code, so every round trip agrees with a wrong digest. The test compares the STREAMINFO digest of 8-bit mono files of 1, 55, 56, 63, 64, 65, 119, 120 and 200 samples with digests made by Python `hashlib` over the signed samples.
- `a_fmt_chunk_shorter_than_its_fields_is_refused` kills `len < count` to `false`. It cuts the fmt chunk at 0, 1, 9 and 15 bytes and expects the "declared length" refusal. Without the check, `split_at` panics.
- `a_list_chunk_declared_past_the_end_of_the_file_is_skipped` kills two mutants of the size check in `read_small`: `||` to `&&`, and the condition to `false`. A WAV ends with a LIST chunk that declares 1,000 bytes and holds 8, and the file converts with no title. The mutants try to read the chunk and fail.
- `an_rf64_data_chunk_that_saturates_the_offset_is_refused_without_reading_its_samples_as_chunks` kills `saturating_add` to `wrapping_add` in `Chunk::end`. With the mutant, an RF64 data chunk with a ds64 size of `u64::MAX` ends at its own start, and the walk continues inside the samples. The test puts a short `fmt ` chunk first in the samples, and the mutant reports that chunk instead of the data size.

The equivalent mutants are:

- `file.seek(...)` deleted in `read_small`: both callers, `wav.rs` and `aiff.rs`, call it straight after `read_chunk`, which leaves the cursor at `chunk.start`.
- `saturating_add` to `wrapping_add` in `Chunk::next`: only the RF64 data chunk can reach `u64::MAX`, because every other size is 32-bit. The walk that restarts at offset 0 meets the same chunks again until the 65,536-chunk cap. `data` is already set, so the file ends with the same "declares" refusal.

The two timeouts are mutants of the full-block test and of the input loop in `Md5::update`.

The mutants that do not compile change an operator inside a type or delete a `match` arm or a struct.

### CAF end of stream

Five mutants of the end-of-stream check and the packet size read in `core/src/audio/caf/alac.rs`, run against `audio_caf_au::{packet_tables,packet_totals,caf_codecs,hostile,fixtures}`, are all killed:

- `==` to `!=` in the end check;
- the end check to `false`;
- `self.next += 2`;
- the packet size plus 1 and minus 1.

The end check does not need to reset `self.remaining`: the decoder returns `Ok(None)` on every later call, because the check holds again.

### Ogg Vorbis bounds

Six mutants of `core/src/audio/vorbis.rs`, run against `audio_hostile::ogg_bounds` and `audio_ogg_vorbis_memory`, show that these tests can fail:

| Mutant | Verdict | Reason |
| --- | --- | --- |
| `pending.drain(..self.taken)` to `drain(..0)` | Killed | Decoded audio is never released, so the memory charge and the allocation peak grow |
| `Some(_) => frames` to `frames.saturating_sub(1)` | Killed | The number of input frames in the report is no longer N and 8N |
| `position = Some(granule)` to `Some(0)` | Killed | The number of input frames in the report is wrong |
| `None if last => frames.min(granule)` to `frames` | Survived | Only a single-page stream reaches it, and both fixtures have several pages |
| `.min(max_frames)` to `.min(max_frames * 8)` | Survived | A chunk holds at most the audio of one Ogg page. In both fixtures that is far less than `max_frames`, so this limit never applies |
| `saturating_sub(granule)` to `saturating_sub(granule + 1)` | Survived | The fixtures have no priming frames to drop |

The three survivors change trimming at the edges of a stream or the chunk size, not how work grows from N to 8N, so these two files do not pin them.

## Not covered

- The mutants named under [Coverage](#coverage) that have not run.
- Vorbis audio with more than two channels, which is refused: see [Multichannel Ogg Vorbis](#multichannel-ogg-vorbis).
- Public Ogg Vorbis conformance files: `scripts/corpus/manifest.json` pins none.
- WMA, AMR, WavPack and Monkey's Audio, which Iqleb does not read: see [Formats Iqleb does not convert](../reference/formats/unsupported-and-beta.md).

A conformance file can be pinned only when its license is verified on the page of its source. These sources did not qualify:

| Source | Reason |
| --- | --- |
| `xiph/vorbis` on GitHub | Its `test/` directory holds C round-trip programs and no media file |
| `xiph.org/vorbis`, `downloads.xiph.org` | Not reachable when checked |
| `RustAudio/lewton` | The code is Apache-2.0 or MIT. No committed Ogg file was found at the paths that were tried, and the full file list could not be read, so there is no license per file |
| Wikimedia Commons, `upload.wikimedia.org` | Not reachable when checked. The license of a Commons file is on its file page, which could not be read |
| `archive.org`, `samples.ffmpeg.org` | Not reachable when checked. The FFmpeg samples carry no license per file |
