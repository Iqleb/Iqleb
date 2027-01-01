# Video hardening

This page records how the MP4, MOV, MKV and WebM readers and writers hold under hostile input, resource pressure and cancellation. It covers the test suite, the rules the tests hold, the fuzz and differential results, and what is not covered. The formats themselves are described in [Video formats](../reference/formats/video.md).

## Test suite

The suite is `core/tests/video_hostile/`, registered in `core/tests/integration_media.rs`. Run it with:

```sh
cargo test -p iqleb-core --test integration_media video_hostile
```

Every test runs through the real readers, writers and `convert_video`. The input files come from small builders in `support.rs` (an MP4 writer and a Matroska writer that can write false values) and from the fixtures in `core/tests/fixtures/video/`.

### Structure and sizes

| File | What it covers |
| --- | --- |
| `declared_sizes.rs` | Box and element sizes far larger or smaller than the file; 64-bit sizes that cannot be right; tables that declare more entries than they hold; EBML headers and header elements over their cap; durations and timestamp scales at the extremes; a picture of `u32::MAX` by `u32::MAX` |
| `bmff_tables.rs` | Sample, chunk and run tables that contradict each other; composition offsets, timescales and edit lists at the extremes; zero-duration and zero-byte samples; a second sample description |
| `matroska_blocks.rs` | False lace sizes, 256-frame laces, maximal EBML lace deltas, blocks for unknown tracks, empty clusters, huge cluster times, 4,000 tracks, 5,000 chapters |
| `nesting.rs` | 10,000 nested boxes and elements; the nesting limit at its value and one over; a flood of elements over the element limit |
| `timestamps.rs` | Matroska blocks and clusters that run backwards; fragments in order, backwards, at `u64::MAX`, for an undeclared track, pointing outside the file, and with a false header size |
| `channel_counts.rs` | A Matroska `Channels` element or an `mp4a` channel count of 65,535, `2^20` and `u64::MAX`; the 256-channel ceiling at its value and one over; a lowered ceiling |
| `codec_config.rs` | A Matroska `CodecPrivate` that fills the 64 MiB header element is copied byte for byte; one byte more is refused |
| `damaged_files.rs` | Every prefix of every fixture; a byte flipped at every offset of every fixture; a sampled grid of bit flips and cuts through the full conversion; noise and empty files |
| `brand_and_stream_families.rs` | The same kinds of damage over the 3GP, 3G2 and M4V fixtures (including FairPlay) and the transport, M2TS, VOB and MPEG program stream fixtures: see the list below |

`brand_and_stream_families.rs` covers these cases:

- prefixes and flipped bytes;
- sample-table counts at `u32::MAX`;
- a damaged `mp4a` channel count;
- transport streams cut inside a packet or padded with sync bytes;
- PES lengths of 0, 1 and 65,535.

### Memory, work and resources

| File | What it covers |
| --- | --- |
| `memory_bombs.rs` | Linux only, in a child process whose address space is capped at 512 MiB above what it already uses: see the list below |
| `budget.rs` | Every fixture under a 1 KiB budget is refused before writing; a budget equal to the peak converts and one byte less is refused |
| `bmff_metadata.rs` | MP4 tags and the movie header count toward the memory peak, and tags over the memory budget are refused |
| `read_bounds.rs` | The sample bytes an MP4 file can make the reader read stay within 500 times the size of the file, or within 64 MiB for a small file; a file that asks for more is refused as damaged |
| `output_bounds.rs` | The 64 GiB output limit against the plan and against the bytes written, at its value and one under; samples that all point at the same bytes |
| `bounded_work.rs` | Memory at 500 and 4,000 packets grows only by the table entry per packet; progress calls never go backwards and do not grow with the packet count; 200,000 empty samples convert |
| `cancellation.rs` | Canceling at every progress step leaves only the input; a cancel with the last report cannot undo the commit; a token canceled before the start touches nothing; a thread that cancels at 40 different moments leaves the input or one whole output |
| `disk_full.rs` | Linux only, in a child process with `RLIMIT_FSIZE`: a full disk while writing Matroska or MP4 is a `write-failed` refusal and leaves nothing behind |
| `long_recordings.rs` | 23 hours converts and 25 hours is refused, in both families and from the header alone; a million samples convert |
| `large_files.rs` | Ignored, slow: see [Files over 2 GiB](#files-over-2-gib) |

`memory_bombs.rs` covers these cases:

- a `trun` that declares four billion samples in no bytes;
- a table of 16 million empty samples;
- a header-stripping prefix repeated across a 256-frame lace;
- millions of empty track entries, chapter atoms, attachments and `trak` boxes.

### Development tests

| File | What it covers |
| --- | --- |
| `differential.rs` | Ignored: ffprobe and ffmpeg against the readers and writers; see [Comparison with ffprobe and ffmpeg](#comparison-with-ffprobe-and-ffmpeg) |
| `seeds.rs` | The hostile fuzz seeds of `bmff_remux` (including 3GP, 3G2 and M4V), `matroska_remux`, `ts_remux` and `ps_remux` are what the builders make; an ignored test rewrites them |

### Files over 2 GiB

`large_files.rs` converts sparse inputs with 16 MiB packets: MP4 with `co64` over 2 GiB and over 4 GiB to Matroska, and Matroska over 4 GiB to MP4. Every packet must convert and read back. The tests need about 5 GB of free space in the temporary directory:

```sh
cargo test -p iqleb-core --test integration_media video_hostile::large_files -- --ignored
```

## Rules the suite holds

Each rule has a regression test in the suite that fails without it.

### Arithmetic

- A `ctts` composition offset is held as `i64`, so an offset of `i32::MIN` does not overflow the shift that makes every offset non-negative (`expand` in `bmff/read.rs`).
- The sum of a decode time near `i64::MAX` and a composition offset saturates (`next_packet`).
- EBML lace deltas are added and summed with checked arithmetic, because their sizes can add past the range of `i64` and `usize` (`lace` in `matroska/read.rs`).

### Memory

- Each fragment run is charged to the memory budget before it is allocated. A `trun` of a few dozen bytes can declare up to four billion samples without per-sample fields.
- The sample table of a track is charged before it is expanded. A file of zero-byte samples would otherwise take ten times its size in memory first. The refusal is `video-needs-memory`.
- Streams, chapters, attachments, tracks, titles and tags are charged as they are built, and a file that outgrows the budget is refused as `video-needs-memory`. Uncharged, a 16 MB Matroska file of 8 million empty `TrackEntry` elements holds 5.0 GB (310 times its size), and the same number of empty chapter atoms holds 1.7 GB. Empty attachments and empty MP4 `trak` boxes behave alike.
- A Matroska block whose restored size exceeds the packet limit is refused. A track that strips a header prefix copies that prefix into every frame of a lace, so a 4 MiB prefix and a few hundred bytes could make 1 GiB in a 256-frame lace.

### Output

The pipeline counts the packet bytes it writes against the 64 GiB output limit, in addition to checking the plan. Samples that all point at the same bytes can write far more than the file holds: 26 MB from a 263 KB file, in a run with a 4 MiB limit checked against the plan only.

### Damaged sources

- A truncated or damaged source is refused whole and never converted in part, even when ffprobe reads the part that is there. [Differences from ffprobe](#differences-from-ffprobe) lists the exception for a truncated box after the movie header.
- A `moof` with a bad size, a `moof` without a `traf` and a `traf` without a `tfhd` are refused as damaged (`timestamps.rs`). Otherwise such a fragmented MP4 would convert with exit code 0 and fewer packets than the source.

### Channel counts and codec configuration

- An audio stream of more than 256 channels (`MAX_CHANNELS`) is refused as `video-channel-limit`.
- Codec configuration bytes are copied verbatim, because a copy-only route never decodes. See [Codec configuration bytes](../reference/formats/video.md#codec-configuration-bytes).

## Resource results

| Case | Test | Result |
| --- | --- | --- |
| Over 2 GiB and over 4 GiB | `large_files.rs` | 144 and 288 packets of 16 MiB (2.4 GB and 4.8 GB, sparse inputs, `co64`, 64-bit `mdat`) convert with every packet and read back, within a 512 MiB budget: MP4 to Matroska at both sizes, Matroska to MP4 at the larger size; run once, on Linux (2026-10-29) |
| Hours-long recordings | `long_recordings.rs` | 23 hours converts; 25 hours is refused from the declared duration or the packets read |
| Thousands of tracks or chapters | `matroska_blocks.rs`, `memory_bombs.rs` | 4,000 tracks and 5,000 chapters convert; millions are refused by the budget |
| Memory ceiling | `budget.rs`, `memory_bombs.rs` | Enforced to the byte; floods are refused with 512 MiB of address space above what the process already uses |
| Disk full | `disk_full.rs` | `write-failed`, nothing left behind |
| Cancellation | `cancellation.rs` | Every progress step and 40 moments from another thread |

The video route starts no helper or framework process: `core/src/video` holds no `Command` and no `std::process`. A cancellation therefore has no process tree to stop.

## Fuzz record

Both targets run under `cargo +nightly fuzz` with AddressSanitizer on Linux x86-64, with `-timeout=10 -rss_limit_mb=2048`. They re-read every file they write. The runs started from the seeds committed at the time, 20 for `bmff_remux` and 18 for `matroska_remux`. 16 of the seeds were hostile and pinned by `seeds.rs`.

| Target | Time | Executions | Crashes, timeouts, out-of-memory | Peak RSS | Coverage |
| --- | --- | --- | --- | --- | --- |
| `bmff_remux` | 900 s | 735,318 | 0 | 645 MB | 3,685 edges, 758 inputs |
| `matroska_remux` | 900 s | 681,567 | 0 | 519 MB | 4,846 edges, 1,033 inputs |

- No input reached the 10 s timeout or the 2 GiB RSS limit.
- The two runs are 0.5 CPU-hours in total, which is a smoke budget and below the budget for leaving Beta.
- Both runs used code that did not yet charge header structures to the memory budget and did not yet refuse a damaged `moof` or `traf`. Runs of 600 s for both targets, and runs of `ts_remux` and `ps_remux`, are in [Fuzz campaigns](fuzz-campaigns.md).
- The fuzz builds for other systems were not run. The sanitizer runs are Linux only.

## Comparison with ffprobe and ffmpeg

The differential tests are for development only. They need ffmpeg and ffprobe on the path and do not run without them:

```sh
cargo test -p iqleb-core --test integration_media video_hostile::differential -- --ignored --nocapture
```

They also cover the 3GP, 3G2 and M4V fixtures and the transport and program stream outputs. The FairPlay fixture is left out because the reader refuses it.

### Undamaged files

Results with ffprobe 6.1.1 and ffmpeg 6.1.1:

| Check | Result |
| --- | --- |
| This reader and ffprobe find the same packets, per stream, in all 15 MP4, MOV, MKV and WebM fixtures | Identical |
| ffprobe finds in each fixture-and-target output only packets of a source stream | Identical |
| `ffmpeg -c copy -f null` demuxes every output with no complaint | Clean |
| Files that `ffmpeg -c copy` writes from every fixture (MP4, MOV, MKV, WebM) read here as ffprobe reads them | Identical for audio and video |

### Damaged variants

`every_damaged_variant_this_reader_converts_is_a_file_ffprobe_reads_in_full` converts sampled variants of the 15 fixtures to MKV, each with a cut or a flipped byte. It prints one row per divergence:

| Row | Meaning | Fails the test |
| --- | --- | --- |
| `noisy` | The variant converts, and ffprobe complains about its output | No |
| `copied-damage` | A `noisy` variant whose output ffprobe refuses, with the damage inside copied bytes | No |
| `looser` | ffprobe refuses the input and this reader converts it, for example `mp4-h264-flac.mp4` with byte 17358 flipped | No |
| `stricter` | This reader refuses the input and ffprobe reads it | No |

The test fails in two cases:

- ffprobe finds a packet count in the output that differs from the report;
- ffprobe refuses an output and the damage is not inside copied bytes.

Damage is inside copied bytes when the streams, packet count, sizes, timestamps and keyframe flags of the input read the same as those of the undamaged fixture, while a `CodecPrivate` or a packet payload differs. `a_damaged_vorbis_setup_header_is_copied_unchecked_and_ffprobe_refuses_the_output` pins one such case, byte 789 of `webm-av1-vorbis-hdr.webm`.

A complete run with ffmpeg and ffprobe 6.1 gave:

| Row | Variants |
| --- | --- |
| Converted | 627 |
| `noisy` | 76 of the converted variants |
| `copied-damage` | 33 of the `noisy` variants, all in the three Vorbis WebM fixtures |
| `stricter` | 176 |
| `looser` | 34 |

An earlier run with version 6.1.1 converted 520 variants. For each, ffprobe read the output with the same packet count, or only a decoder complained about the payload (37 variants). In that run, 251 variants were refused here and read by ffprobe, and 2 converted here and were refused by ffprobe.

### Differences from ffprobe

- A damaged or truncated source is refused whole by policy (`video_formats::damaged`). ffprobe returns the packets before the damage; Iqleb never writes a partial file.
- Of the 34 `looser` variants of the complete run, 33 are the `copied-damage` variants: the flipped byte is in the Vorbis setup header, which this reader copies unchecked and ffprobe refuses in the input as well as in the output. The other is `mp4-h264-flac.mp4` with byte 17358 flipped, inside the movie header near the end of the file.
- The 2 `looser` variants of the earlier run are an MP4 with one flipped byte near its end and a fragmented MP4 cut inside its last `moof`. The reader now refuses the second one as damaged.
- Once the movie header is read, the reader stops at a truncated top-level box that is not a `moov` or `moof`.
- ffprobe does not list a QuickTime chapter text track as a stream. This reader does, and leaves it out of the output as a text stream, as documented for `mov-to-mp4`.
- The Opus, FLAC, ALAC and H.264 parsers of ffprobe complain about payload bytes that a flipped byte shifted. The container layer is unaffected.

## Independent verification

A reviewer who did not write the code made a second check with a separate corpus and separate scripts instead of the builders of the suite, and with the debug `iqleb` binary and ffmpeg and ffprobe 6.1.1. The binary did not yet charge header structures to the memory budget and did not yet refuse a damaged `moof` or `traf`.

| Step | Result |
| --- | --- |
| 41 valid files made by ffmpeg into every target: 156 conversions | 0 packet-count or size differences against ffprobe, 0 panics, 0 leftover files; 92 refusals, all by policy (same container, audio-only input, codec the target does not carry) |
| 18,528 hostile files: 37,056 runs under a 4 GiB cap and 60 s | 0 panics, hangs, allocation aborts or leftover files; worst peak 489 MB |
| SIGINT and SIGTERM on 720 MB inputs: 308 runs | Exit code 130, no staging file, destination untouched |
| `strace -f` for execve, fork and vfork | No child process |

The valid files cover faststart, fragmented and live files, B-frames, edit lists, odd timescales, audio-only and video-only files, HEVC, AV1, subtitles and chapters.

The hostile files cover:

- cuts and flipped bytes;
- sizes of 0, 1, 2^31, 2^32-1, 2^63 and 2^64-1;
- duplicated and swapped boxes;
- huge table and `trun` claims, and repeated `mdat` ranges;
- header stripping with laces, and extreme laces;
- nesting to 5,000 levels.

The check failed on one point: a fragmented MP4 with a damaged `moof` or `traf` converted with fewer packets than the source. Such a file is now refused, and `timestamps.rs` covers it. The independent check was not repeated after that fix.

Other observations:

- AAC priming shifts both streams later by the same amount. This is policy, and ffmpeg does the same.
- A source with duplicate timestamps keeps them.
- `kill -9` leaves a hidden staging file, which cannot be avoided.

Limits of the check:

- 790 of 10,433 hostile outputs have a packet count that differs from the count ffprobe finds in the damaged source. They were not examined one by one. In the groups sampled, ffprobe stopped early.
- Packet sizes and times were compared on the valid files only.
- The release build, inputs over 4 GiB and other systems were not tested.

## What is not covered

- Playback: on Linux, ffmpeg 6.1.1 stream-copies every output of every fixture and ffprobe reads each. No output was played in a player on any platform.
- Platforms: only Linux was exercised.
- Formats: AVI, ASF, FLV and Ogg video (OGV) have no reader. [Video formats](../reference/formats/video.md#unsupported-containers-and-refusal-wording) lists them as unsupported.

## Beta graduation checklist

The twelve routes from each of MP4, MOV, MKV and WebM into each of the other three are Beta in the registry (`core-formats/src/video.rs`). The table shows their state against the checklist in [Graduating a route to Stable](../reference/beta-routes.md#graduating-a-route-to-stable).

| Item | Status for all twelve routes |
| --- | --- |
| Corpus pass | Fixtures, hostile suite and differential tests: no unexplained difference |
| Fuzz CPU-hours | Not met: short runs only ([record](#fuzz-record), [campaigns](fuzz-campaigns.md)) |
| Three operating systems | Not met: Linux only |
| No open P0 to P2 bugs | None known for these routes |
| Complete fidelity notes | In the [format reference](../reference/formats/video.md) |

The fuzz budget for leaving Beta is 60 clean minutes plus 8 clean hours for each target. A route keeps the Beta label until it meets that budget and the three-system test.

The routes also wait for the recheck of the [media engine decision](../architecture/decisions/media-engine.md#recheck-dates) on 2027-04-25, because the patent sources for MP4, MOV, MKV and WebM could not be read at the recheck of 2026-12-24.
