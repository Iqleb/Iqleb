# Video formats specification

This page describes how Iqleb converts a video file into another video container, or its sound into an audio file. It covers which containers carry which codecs and at what tier, how streams are chosen, what is preserved, how each container is read and written, the notes, the limits with their refusal wording, the inspection report, and the implementation with its packet pipeline, plan preview and tests.

| Containers | Direction |
|---|---|
| MP4, MOV, MKV, WebM, 3GP, 3G2, M4V | Input and output |
| MPEG transport streams (`.ts`, `.mts`, `.m2ts`) | Input only |
| MPEG program streams (`.mpg`, `.mpeg`, `.vob`) | Input only |

For example, `iqleb convert clip.mov --to mkv` copies the streams of a MOV file into an MKV file. [Containers: readers and writers](#containers-readers-and-writers) describes the readers and writers. The two MPEG stream formats convert to MP4, MOV, MKV, 3GP, 3G2 and M4V where the codecs allow; see [MPEG transport and program streams](#mpeg-transport-and-program-streams). The sound of every input can be written as an audio file; see [Video to audio](#video-to-audio).

These decisions explain the design:

- [Audio and video engine](../../architecture/decisions/media-engine.md): which engine is used, and why.
- [Families and cross-family routes](../../architecture/decisions/product-boundary-families-and-routes.md): what the video family includes.
- [Route options](../../architecture/decisions/family-scaffolding-and-route-options.md): how the family and its options are set up.

Audio files are covered in [Audio formats](audio.md).

## Core rule

Iqleb converts one video file into another by stream-copy remux only. Such a conversion copies the packets of the chosen streams from the source container into the target container. It does not decode, encode, scale or filter them. The work is done in the Iqleb process, in Rust only: there is no helper process, no operating-system codec and no video codec.

[Video to audio](#video-to-audio) is the one route that can decode and encode, and only sound: it copies the audio stream where the target can hold it, and otherwise decodes FLAC, ALAC, MP3 and Vorbis and encodes the sound again. The picture is never decoded on any route.

A conversion into a video container ends in exactly one of two outcomes, and the report says which:

| Outcome | When |
|---|---|
| Remux | The target container can carry every chosen stream's codec. |
| Refuse | It cannot, or the source or target container is unsupported, or a limit is exceeded. The reason is stated and nothing is written. |

Transcoding, which re-encodes a stream that the target cannot carry, is unsupported. A codec that the target cannot carry is therefore always a refusal, never a conversion.

### Copy-only routes

On copy-only routes, Iqleb copies video and audio streams, such as H.264, HEVC, Dolby Vision, AAC, VP9, AV1, Opus and AMR, and MPEG-TS and MPEG-PS streams, into a new container; it never encodes or decodes them.

Every copy-only route, MPEG-TS and MPEG-PS included, is kept as an accepted risk and not a legal clearance. See [copy-only routes in the media engine decision](../../architecture/decisions/media-engine.md#copy-only-routes-2026-11-18).

### Implementation and tests: core rule

The engine is in `core/src/video/`. `PlanDescription` has no variant for a transcode, so a plan cannot represent one. The tests in `core/tests/video_pipeline/` also exercise the engine with a test-only container pair.

## Capability table

The table shows the tier of each container and the codecs it carries. These conversions never decode or encode a codec: `Remux` means packet copy only. The audio targets have their own table in [Copy or decode](#copy-or-decode).

The cells have these meanings:

- `Remux`: the packets are copied. Every such route is beta.
- `None`: the container defines no carriage for the codec. The conversion is refused as case R2.
- `Unsupported`: the conversion is refused as case R1 or R2, as the cell says.

Case R1 is an [unsupported container](#unsupported-container-r1). Case R2 is a [codec that the container does not carry](#codec-not-carried-r2). These labels have nothing to do with the rechecks R1 and R2 of the media engine decision.

| Container | Tier | H.264 | HEVC | MPEG-2 video | MPEG-4 Visual | H.263 | VP8 | VP9 | AV1 | AAC | MP3 | Opus | Vorbis | FLAC | ALAC | AMR-NB | AMR-WB | MP2 | AC-3 | E-AC-3 | Any other codec |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| MP4 | Beta | Remux | Remux | Remux | Remux | Remux | None (R2) | Remux | Remux | Remux | Remux | Remux | None (R2) | Remux | Remux | Remux | Remux | Remux | Remux | Remux | Unsupported (R2) |
| MOV | Beta | Remux | Remux | None (R2) | Remux | Remux | None (R2) | None (R2) | None (R2) | Remux | Remux | None (R2) | None (R2) | None (R2) | Remux | Remux | Remux | None (R2) | None (R2) | None (R2) | Unsupported (R2) |
| MKV | Beta | Remux | Remux | Remux | Remux | None (R2) | Remux | Remux | Remux | Remux | Remux | Remux | Remux | Remux | Remux | None (R2) | None (R2) | Remux | Remux | Remux | Unsupported (R2) |
| WebM | Beta | None (R2) | None (R2) | None (R2) | None (R2) | None (R2) | Remux | Remux | Remux | None (R2) | None (R2) | Remux | Remux | None (R2) | None (R2) | None (R2) | None (R2) | None (R2) | None (R2) | None (R2) | Unsupported (R2) |
| 3GP | Beta | Remux | None (R2) | None (R2) | Remux | Remux | None (R2) | None (R2) | None (R2) | Remux | None (R2) | None (R2) | None (R2) | None (R2) | None (R2) | Remux | Remux | None (R2) | None (R2) | None (R2) | Unsupported (R2) |
| 3G2 | Beta | Remux | None (R2) | None (R2) | Remux | Remux | None (R2) | None (R2) | None (R2) | Remux | None (R2) | None (R2) | None (R2) | None (R2) | None (R2) | Remux | Remux | None (R2) | None (R2) | None (R2) | Unsupported (R2) |
| M4V | Beta | Remux | Remux | Remux | Remux | Remux | None (R2) | Remux | Remux | Remux | Remux | Remux | None (R2) | Remux | Remux | Remux | Remux | Remux | Remux | Remux | Unsupported (R2) |
| AVI | Unsupported | Unsupported (R1) | Unsupported (R1) | Unsupported (R1) | Unsupported (R1) | Unsupported (R1) | Unsupported (R1) | Unsupported (R1) | Unsupported (R1) | Unsupported (R1) | Unsupported (R1) | Unsupported (R1) | Unsupported (R1) | Unsupported (R1) | Unsupported (R1) | Unsupported (R1) | Unsupported (R1) | Unsupported (R1) | Unsupported (R1) | Unsupported (R1) | Unsupported (R1) |
| ASF or WMV | Unsupported | Unsupported (R1) | Unsupported (R1) | Unsupported (R1) | Unsupported (R1) | Unsupported (R1) | Unsupported (R1) | Unsupported (R1) | Unsupported (R1) | Unsupported (R1) | Unsupported (R1) | Unsupported (R1) | Unsupported (R1) | Unsupported (R1) | Unsupported (R1) | Unsupported (R1) | Unsupported (R1) | Unsupported (R1) | Unsupported (R1) | Unsupported (R1) | Unsupported (R1) |
| MPEG-TS | Beta (read only) | Remux | Remux | Remux | None (R2) | None (R2) | None (R2) | None (R2) | None (R2) | Remux | Remux | None (R2) | None (R2) | None (R2) | None (R2) | None (R2) | None (R2) | Remux | Remux | Remux | Unsupported (R2) |
| MPEG-PS | Beta (read only) | Remux | Remux | Remux | None (R2) | None (R2) | None (R2) | None (R2) | None (R2) | Remux | Remux | None (R2) | None (R2) | None (R2) | None (R2) | None (R2) | None (R2) | Remux | Remux | Remux | Unsupported (R2) |
| FLV | Unsupported | Unsupported (R1) | Unsupported (R1) | Unsupported (R1) | Unsupported (R1) | Unsupported (R1) | Unsupported (R1) | Unsupported (R1) | Unsupported (R1) | Unsupported (R1) | Unsupported (R1) | Unsupported (R1) | Unsupported (R1) | Unsupported (R1) | Unsupported (R1) | Unsupported (R1) | Unsupported (R1) | Unsupported (R1) | Unsupported (R1) | Unsupported (R1) | Unsupported (R1) |
| OGV | Unsupported | Unsupported (R1) | Unsupported (R1) | Unsupported (R1) | Unsupported (R1) | Unsupported (R1) | Unsupported (R1) | Unsupported (R1) | Unsupported (R1) | Unsupported (R1) | Unsupported (R1) | Unsupported (R1) | Unsupported (R1) | Unsupported (R1) | Unsupported (R1) | Unsupported (R1) | Unsupported (R1) | Unsupported (R1) | Unsupported (R1) | Unsupported (R1) | Unsupported (R1) |

The table states the most that a writer may put into a container. A writer may support less than its row, never more.

Every container that the table does not mark as beta, and decoding or encoding of any video codec, is unsupported.

### What the beta tier waits for

Each beta container stays beta until the recheck of 2027-04-25 records the named primary source in the [media engine decision](../../architecture/decisions/media-engine.md#recheck-dates) and the [graduation checklist](../beta-routes.md#graduating-a-route-to-stable) holds. A container whose source cannot be recorded stays beta, and it becomes unsupported if the source contradicts the decision.

| Containers | Missing primary source |
|---|---|
| MP4, MOV, 3GP, 3G2, M4V | The MPEG-4 Systems patent pool list with its expiry |
| MKV, WebM | The IETF IPR search for RFC 9559 |
| MPEG-TS, MPEG-PS | The expiry of the AC-3, E-AC-3 and MP2 patents from primary records |

### Notes on the containers

- MPEG-TS and MPEG-PS are read only. Their `Remux` cells name the codecs that the readers hand to a writer, and writing either container is refused. M2TS and MTS files are read as MPEG-TS, and `.mpg`, `.mpeg` and `.vob` files as MPEG-PS.
- WebM shares no codec with MPEG-TS and MPEG-PS, so no route from either to WebM is offered.
- 3GP and 3G2 carry the 3GPP codec set: H.263, MPEG-4 Visual, H.264, AAC, AMR-NB and AMR-WB. The 3GPP2 vocoders EVRC, QCELP and SMV are read as an unknown codec and refused.
- M4V carries what MP4 carries.
- MP4, MOV and M4V carry H.263 and AMR as the 3GPP file format registers them (`s263`, `samr`, `sawb`), so a phone file converts to them with its packets unchanged. Matroska and WebM define no carriage for these codecs, so those routes are refused.
- "Any other codec" is every codec without a column: VC-1, Theora, ProRes, DNxHD, Motion JPEG, DTS, WMA and the rest. The refusal names the codec, and it is never copied.

### Unsupported container (R1)

The refusal is `video-container-unsupported`.

A container is unsupported because no qualifying demuxer or muxer exists. For the containers that [Unsupported containers and refusal wording](#unsupported-containers-and-refusal-wording) names, the reason can also be a proprietary format, a specification license that has not been read, or a missing codec engine.

### Codec not carried (R2)

The refusal is `video-codec-not-carried`. For an H.264 stream and a WebM target, the message is:

`Cannot write 'OUT': WebM cannot carry H.264 streams, and Iqleb copies packets without re-encoding them. Choose a container that carries H.264.`

The codec is named as the container reports it, for example `VC-1`. Every conversion into a video container that would need a transcode gets this refusal.

### Implementation and tests: capability table

The engine's table is `Container::carried` in `core/src/video/container.rs`, and `Container::writes` says which containers can be written. The test `core/tests/video_pipeline/capability_table.rs` compares the capability table with the engine cell by cell, and compares the quoted refusal messages with the engine's wording, so neither can differ from the engine.

## Unsupported containers and refusal wording

Iqleb recognizes the containers in this section by content. A source file whose first bytes are one of them, under a video name that Iqleb reads such as `.mp4`, is refused before any packet is read. An OGV file is recognized by its Theora stream. A target that names one of these containers is refused before anything is staged.

`IN` and `OUT` stand for the file paths.

| Container | Refusal on read (`video-container-unsupported`) | Refusal on write (`video-container-unsupported`) |
|---|---|---|
| AVI | `'IN' is in the AVI format, and Iqleb does not convert it: no qualifying demuxer exists.` | `Cannot write 'OUT': Iqleb does not write the AVI format: no qualifying demuxer exists.` |
| ASF or WMV | `'IN' is in the ASF or WMV format, and Iqleb does not convert it: Microsoft's ASF and WMV formats are proprietary and no qualifying engine exists.` | `Cannot write 'OUT': Iqleb does not write the ASF or WMV format: Microsoft's ASF and WMV formats are proprietary and no qualifying engine exists.` |
| FLV | `'IN' is in the FLV format, and Iqleb does not convert it: its specification licence has not been confirmed.` | `Cannot write 'OUT': Iqleb does not write the FLV format: its specification licence has not been confirmed.` |
| OGV | `'IN' is in the OGV format, and Iqleb does not convert it: it needs Theora video, and no engine qualifies.` | `Cannot write 'OUT': Iqleb does not write the OGV format: it needs Theora video, and no engine qualifies.` |

The command line does not reach the write wording. It refuses `-o film.avi` with the general message, which names a target that works.

A file under its own name (`.avi`, `.wmv`, `.asf`, `.flv`, `.ogv`) is not opened. The command line and the desktop app [name the format and the reason](unsupported-and-beta.md#what-iqleb-names).

The reasons follow [Formats Iqleb does not convert](unsupported-and-beta.md). An in-house AVI remux can be added only after a recorded decision that its size and patent status qualify; see the [media engine decision](../../architecture/decisions/media-engine.md).

## Streams and what is preserved

### Stream selection

One video stream and one audio stream are copied. By default they are the first of each kind. `--video-stream` and `--audio-stream`, or the stream menus of the desktop app, name other streams by their index in the container. The index counts from 0, as `inspect` lists the streams.

Choosing a stream is selection, not editing. The packets, timestamps and properties of the chosen stream are copied as [Preserved properties](#preserved-properties) describes, and the output keeps the source's stream order.

The first 3GPP timed text (`tx3g`) stream is copied as well when the target holds it. MP4, MOV, 3GP, 3G2 and M4V do.

Every other stream is left out: further video and audio streams, other subtitle, data and attachment streams, and timed text for a target that cannot hold it. The report counts these streams and lists them by index, kind and codec in the note `video-streams-dropped`.

| Case | Result |
|---|---|
| The index is past the last stream | Refused, `video-stream-not-found` |
| The stream at the index is of the wrong kind | Refused, `video-stream-kind-mismatch` |
| The file has no video stream | Refused, `video-no-video-stream` |
| The file has no audio stream | The video is copied without audio |

The two index checks run when the plan is built, before anything is written.

There is no option to leave the audio out. When the file has audio, one audio stream is always copied, and if the target cannot carry its codec the conversion is refused (`video-codec-not-carried`), even when the video stream alone would fit. Name another audio stream with `--audio-stream`, or choose a target that carries the codec. A codec that no target carries, such as DTS, can only be avoided by naming another audio stream.

### Preserved properties

Stream properties reach the target's writer unchanged. Presentation and decode timestamps pass from the reader to the writer untouched; [When times change](#when-times-change) lists what the readers and writers themselves do to them.

| Property | What is kept |
|---|---|
| Variable frame rate | The frame rate as variable or constant, with the average when the container states it. Every packet keeps its own timestamps. |
| Rotation | Quarter turns, carried as metadata and never applied to pixels. |
| Color range, primaries, transfer, matrix | The range and the ITU-T H.273 code points; see [Color codes](#color-codes). |
| HDR flags | PQ, HLG, mastering display, content light level and Dolby Vision. |
| B-frame timestamps | Presentation and decode time, both. A frame presented before it is decoded is refused. |
| Edit lists | In MP4, MOV, 3GP, 3G2 and M4V output, every segment. The media time and the duration are both in the stream's timebase. An empty edit has the media time -1. MKV and WebM output turns the list into a time shift, and a list that it cannot express is refused; see [Edit lists and times before zero](#edit-lists-and-times-before-zero). |
| Chapters | Every video target holds them. MP4, MOV, 3GP, 3G2 and M4V hold at most 255, and the rest are counted and noted; see [Chapters](#chapters). |
| Global metadata | Every video target holds every text field that the reader takes from the source; see [What the readers take from each family](#what-the-readers-take-from-each-family). The exception is a second `title`: MKV and WebM output holds only the first one, and leaves out any further one without a note. |

A conversion to an audio file leaves out the chapters and, when it decodes the sound, the metadata fields outside the audio tag model. Both are counted and noted; see [Metadata, chapters and other streams](#metadata-chapters-and-other-streams).

#### When times change

Containers store times differently, so a reader or a writer changes them in these cases:

| Case | What changes |
|---|---|
| An MKV or WebM source into MP4, MOV, 3GP, 3G2 or M4V | The decode times, which Matroska does not store, are [made from the presentation times](#decode-times-and-edit-lists) |
| ALAC whose times are not counted in samples, into the MP4 family or M4A | The stream is [timed again from its samples](#alac-times) |
| An MKV or WebM source with several frames in one block | The frames are [spaced by their duration](#packets-in-matroska-files) |
| An MKV or WebM target | Times are rounded to the [TimestampScale](#timestampscale), an edit list becomes a time shift, and every stream can [move later by the same amount](#edit-lists-and-times-before-zero) |
| An MP4-family source with negative composition offsets | The decode times [move earlier](#packets-in-mp4-files) |
| An MPEG transport or program stream source | The times are [unwrapped, start at 0 and continue after a discontinuity](#timestamps-in-transport-and-program-streams) |

#### Color codes

Code 2 means unspecified. Code 0 is reserved for primaries and transfer, and is not written to Matroska there. For the matrix, 0 means RGB, and every writer keeps it. A VP9 `vpcC` box built from the key frame names matrix 0 only for 4:4:4 video.

### What video conversion never does

Iqleb does not scale, crop, trim, filter or re-time video. It does not change the frame rate, rotate pixels, apply tone mapping or burn in subtitles. These are edits, which the [product boundary](../../architecture/decisions/product-boundary-families-and-routes.md) excludes.

### Private tags (`--strip-metadata`)

With `--strip-metadata`, these file-level tags are left out, for every video target and for [video to audio](#video-to-audio). Letter case does not matter:

- A name that contains `location`, `gps`, `iso6709`, `latitude`, `longitude`, `altitude`, `camera`, `manufacturer`, `firmware` or `serialnumber`.
- A name with the word `make`, `model`, `lens`, `device`, `serial`, `geo`, `loci`, `xyz`, `mak` or `mod`.
- A vendor name with a dot, such as `com.apple.quicktime.creationdate`, unless it ends in a descriptive word: `title`, `displayname`, `artist`, `author`, `album`, `comment`, `description`, `copyright`, `genre`, `keywords`, `publisher`, `producer`, `director`, `performer`, `composer` or `year`.

Every other tag is kept as it is. A comment or description can hold any text, and Iqleb does not search it for places or devices. The packets are copied unchanged, so anything that a camera wrote inside the picture stream stays.

Leaving a tag out on request is not a loss: there is no note, and `--fail-on-loss` accepts it. The dry-run plan counts only the tags that are carried.

The desktop app follows its "Remove camera and location data" setting, which is on by default. The Explorer menu always strips these tags.

#### Recording positions in captions

Some drones write the recording position into the captions. With `--strip-metadata`, the timed-text tracks of an MP4, MOV, M4V, 3GP or 3G2 file are therefore read before the plan is made, when the target can hold them. When a caption holds a recording position, the whole track is left out and listed in `video-streams-dropped`, which `--fail-on-loss` refuses.

These count as a position:

- A number up to 180 with two or more decimals after `GPS`, `latitude` or `longitude`.
- A number up to 180 with four or more decimals after `lat`, `lon`, `lng` or `long`.
- Two numbers side by side, each up to 180 with four or more decimals. Two exchange rates side by side therefore also count.
- Degrees with minutes (`37°20'`).
- A GPS receiver line such as `$GPGGA`.

Any other wording, such as a place name, is not recognized. A timed-text track without a recognized position follows the normal [stream selection](#stream-selection), and its captions are copied as they are.

### Implementation and tests: streams and what is preserved

`StreamInfo` carries the stream properties to the muxer. `MuxerCaps` states what a target holds: `MuxerCaps::timed_text`, `chapters` and `metadata`.

| Property | Type or field |
|---|---|
| Frame rate | `FrameRate::Variable`, `FrameRate::Constant` |
| Rotation | `Rotation` |
| Color range | `ColorRange` |
| HDR flags | `Hdr` |
| Timestamps | `Packet::pts`, `Packet::dts` |
| Edit lists | `StreamInfo::edit_list`, with `media_time` and `duration` for each segment |

The rules for private tags are in `core/src/video/private_tags.rs`, and the search for positions in captions is in `core/src/video/position_captions.rs`.

## Video to audio

`iqleb convert clip.mkv --to flac` writes one audio stream of a video file as an audio file. Every video input has this route: MP4, MOV, MKV, WebM, 3GP, 3G2, M4V, MPEG-TS and MPEG-PS. The targets are WAV, AIFF, FLAC, M4A, CAF and AU. The routes are beta, like the remux routes.

The conversion selects a stream and writes it. There is no trimming or mixing.

### Which audio stream

The first audio stream is written, or the stream that `--audio-stream` names by its index in the container. The flag and the index are the same as for a remux. `--video-stream` has no effect.

These cases are refused before anything is written:

| Case | Kind |
|---|---|
| The index is past the last stream | `video-stream-not-found` |
| The index names a stream of another kind | `video-stream-kind-mismatch` |
| The file has no audio stream | `video-no-audio-stream` |

### Copy or decode

The audio codec, the target and the audio options decide whether the packets are copied or the sound is decoded and encoded again. The finished conversion says which in a [note](#notes): `video-audio-copied` or `video-audio-reencoded`.

| Stream codec | Target | What happens |
|---|---|---|
| AAC | M4A | The packets are copied into an M4A, without decoding. |
| ALAC | M4A | The packets are copied into an M4A. |
| FLAC | FLAC | The frames are copied behind the stream's STREAMINFO block. When that block declares another number of samples than the frames hold, as after a trim by another tool, the number is corrected and the checksum is set to unknown. |
| FLAC | WAV, AIFF, CAF, AU, M4A | Decoded, then encoded through the [audio converter](audio.md). |
| ALAC | WAV, AIFF, CAF, AU, FLAC | Decoded, then encoded through the audio converter. |
| MP3, Vorbis (mono and stereo only, and only from an MKV or WebM file) | every target | Decoded, then encoded through the audio converter. |
| AAC | every target but M4A | Refused by name (`video-codec-not-carried`). |
| Vorbis with more than two channels, Opus, AC-3, E-AC-3, MP2, AMR-NB, AMR-WB, any other codec | every target | Refused by name (`video-audio-codec-unavailable`). |

Iqleb has no AAC, Opus, AC-3, E-AC-3, MP2 or AMR decoder ([engine decision](../../architecture/decisions/media-engine.md)), so those streams are never re-encoded silently.

An option that changes the audio turns a copy of FLAC or ALAC into a decode and encode. These options are `--sample-rate`, `--channels` and, for a FLAC target, `--flac-level`. An AAC stream going into M4A is refused with `--sample-rate` or `--channels` (`video-audio-reencode-unavailable`).

No audio target of a video has a quality preset or a bitrate, so `--audio-quality` and `--bitrate` are refused: with `video-audio-reencode-unavailable` for AAC into M4A, and with `audio-quality-unsupported` for a stream that Iqleb can decode.

There is no output to MP3, Ogg or Opus.

PCM audio in a video container, such as in a MOV file, counts as "any other codec". Writing it as an audio file is refused (`video-audio-codec-unavailable`), WAV included, and so is copying it into a video container (`video-codec-not-carried`).

### How a stream is decoded

1. The stream is written, packets unchanged, to a hidden file beside the output: FLAC, MP3, an Ogg Vorbis stream, or an M4A for ALAC. This staged file counts toward the disk pre-flight like the output. Progress runs from 0 to 50 percent.
2. The audio decoder reads the staged file, and the audio converter writes the output. Progress runs from 50 to 100 percent.
3. The staged file is deleted when the run ends.

Cancellation, the atomic commit and the disk check are those of the remux and of the audio converter.

### Metadata, chapters and other streams

- Title, artist, album, album artist, date, genre and comment are mapped to the audio tag model.
- A copy into M4A or FLAC carries every text field that `--strip-metadata` does not leave out.
- A decode counts the fields outside the audio tag model in `video-metadata-dropped`.
- Chapters are counted and left out (`video-chapters-dropped`).
- Cover art is not read from a video container, so none is written.
- Streams other than the chosen one are listed in `video-streams-dropped`. The video stream is not counted as lost.

`--fail-on-loss` refuses any of these three notes.

### Known limits of video to audio

- Gapless trimming of MP3 and AAC priming is not applied to a staged stream, so a decoded MP3 can be one frame longer than the video's audio.
- Real phone and iTunes recordings were not tested. The fixtures are the generated files in `core/tests/fixtures/video/`.

## Containers: readers and writers

Iqleb reads and writes two container families with its own code: ISO BMFF (MP4, MOV, 3GP, 3G2 and M4V) and Matroska (MKV and WebM). MPEG transport and program streams are read only; see [MPEG transport and program streams](#mpeg-transport-and-program-streams).

Codec packets are never changed between these two families. Both store H.264 and HEVC length-prefixed, AV1 as OBUs without temporal delimiters, and audio as raw frames, so a packet's bytes are identical in every container.

### How the reader is chosen

The reader is chosen from the file's first bytes, not from its name, so a misnamed file is read by the right reader:

| First bytes | Reader |
|---|---|
| An EBML header | Matroska |
| `00 00 01 BA` | MPEG program stream |
| A sync byte `0x47` at the same offset of five consecutive packets: a stride of 188, 192 after a 4-byte prefix, or 204 | MPEG transport stream |
| Anything else | ISO BMFF |

A file whose first bytes are one of the [unsupported containers](#unsupported-containers-and-refusal-wording) is refused before a reader is chosen.

### What the readers take from each family

| | MP4, MOV, 3GP, 3G2 and M4V | MKV and WebM |
|---|---|---|
| Container name | From the `ftyp` major brand, never the extension; see [Brands](#brands) | `webm` or `mkv` from the EBML DocType; any other DocType is refused |
| Packets | Sample tables and movie fragments; see [Packets in MP4 files](#packets-in-mp4-files) | SimpleBlock and BlockGroup; see [Packets in Matroska files](#packets-in-matroska-files) |
| Timestamps | `dts` from `stts` (or `tfdt`), `pts` = `dts` + composition offset | `pts` only, in the segment's TimestampScale; there is no decode time in Matroska |
| Keyframes | `stss`, or the sample flags in a fragment | The SimpleBlock keyframe flag; a BlockGroup without ReferenceBlock |
| Codec configuration | The codec's configuration box; see [Codec configuration in MP4 files](#codec-configuration-in-mp4-files) | CodecPrivate. Legacy `A_AAC/...` IDs get a two-byte AudioSpecificConfig. ALAC settings wrapped in QuickTime atoms, as mkvmerge copies them from a MOV, are unwrapped |
| Rotation | `tkhd` matrix in quarter turns (a matrix that is not a quarter turn reads as no rotation) | Projection `ProjectionPoseRoll` (`-90` is a quarter turn clockwise, as ffmpeg reads it) |
| Color and HDR | `colr`, `mdcv`, `clli`, `dvcC`/`dvvC`; see [Color in MP4 files](#color-in-mp4-files) | Colour (MatrixCoefficients, Range, TransferCharacteristics, Primaries, MaxCLL, MaxFALL, MasteringMetadata), BlockAdditionMapping for Dolby Vision |
| Chapters | Nero `chpl` in `moov/udta`; a QuickTime chapter text track is a text stream and is left out | The first EditionEntry's top-level ChapterAtoms |
| Global metadata | `ilst`, `mdta` and `udta` text; see [Global metadata in MP4 files](#global-metadata-in-mp4-files) | Info Title (as `title`) and global SimpleTags (lower-cased names) |
| Language | `mdhd`; see [Language](#language) | `LanguageBCP47` or `Language`; see [Language](#language) |
| Codec delay | The edit list's media time | CodecDelay, for any codec (ffmpeg stores AAC priming there); an Opus stream without it uses the OpusHead pre-skip |

#### Brands

| `ftyp` major brand | Container |
|---|---|
| `qt  `, or no `ftyp` | `mov` |
| `3g2` followed by any character | `3g2` |
| Any other `3g` brand (`3gp4` to `3gp9`, `3gr6`, `3gs6`, `3ge6`, `3gg6`) | `3gp` |
| `M4V` followed by any character (`M4V `, `M4VH` and `M4VP`) | `m4v` |
| Every other brand | `mp4` |

The brand itself is kept and reported by inspection.

#### Packets in MP4 files

The sample tables (`stts`, `ctts`, `stss`, `stsc`, `stsz`/`stz2`, `stco`/`co64`) expand to one entry per sample. Samples are then read in file order across tracks.

Movie fragments (`moof`, `traf`, `tfhd`, `tfdt`, `trun`) are read one fragment at a time, except for the check that identifies the [MPEG audio layer](#codec-configuration-in-mp4-files). A fragmented file that ends with one to seven bytes of the next box header is refused as damaged, unless those bytes are all zero.

Negative composition offsets (`ctts` or `trun` version 1) move every `dts` earlier by the most negative offset, so `pts` never precedes `dts`. In a fragmented file a track takes the offset of its first fragment.

#### Packets in Matroska files

- Blocks with Xiph, EBML and fixed lacing are read. Frames that share a block are spaced by `DefaultDuration`, or, for Opus and Vorbis without one, by the samples each frame holds.
- Segments and clusters of unknown size (browser recordings) are read.
- A file that is shorter than its segment declares is refused; see [Damaged and unreadable files](#damaged-and-unreadable-files).

#### Codec configuration in MP4 files

The configuration comes from `avcC`, `hvcC`, `av1C`, `vpcC`, `esds` (MPEG-4 Visual, MPEG-2, AAC, MP2, MP3), `dOps`, `dfLa`, `alac`, `d263` (H.263 in `s263`), `damr` (AMR-NB in `samr`, AMR-WB in `sawb`) or the `tx3g` sample description, also inside a QuickTime `wave` atom.

When `mp4a` gives MPEG audio object type `0x69` or `0x6B`, the first frame header identifies the layer. With empty sample tables, the reader queues up to two fragments, so video and audio can start in separate fragments. If no complete header is available there, or it cannot be identified, the stream is taken as MP3.

The first sample description of a track is used. A track whose samples also use a description with another codec, configuration, picture size or sample rate is refused, because the output holds one configuration per stream.

#### Color in MP4 files

Color codes and range come from `colr`: `nclx` with the range flag, or `nclc`, which states no range. Without a `colr` box, VP8 and VP9 take the color codes and range of a version 1 `vpcC`, unless its codes are all unspecified and its range bit is clear. HDR data comes from `mdcv`, `clli` and `dvcC`/`dvvC`.

#### Global metadata in MP4 files

- iTunes `ilst` items with text values: `©nam` reads as `title`, `©ART` as `artist`, and so on; `----` items are read by their name.
- QuickTime `mdta` keys.
- `udta` `©xxx` text atoms.
- The recording position of a phone: the `udta` atom `©xyz` and the 3GPP `loci` box read as `location`.

A `loci` box reads in the form `+48.20821+016.37379+182.5/Wien`, without its language, role, astronomical body and notes. A `loci` box that ends early is refused as damaged, as ffmpeg does.

#### Language

| | MP4, MOV, 3GP, 3G2 and M4V | MKV and WebM |
|---|---|---|
| Read | `mdhd`; `und` reads as none. In a MOV a value below 1,024 is a classic QuickTime language number, and one with no known language reads as none | `LanguageBCP47` wins over `Language` regardless of element order; when it is `und` or empty it reads as none, and suppresses `Language` and the `eng` default. Without it, `Language` is read: `und` or empty as none, absent as `eng`, the Matroska default |
| Written | The mapped three-letter ISO 639-2 code, or `und` | `Language` alone for a plain three-letter lowercase code; otherwise `LanguageBCP47` together with the mapped three-letter fallback (or `und`) in `Language` |

### Writing MP4 and MOV

The writer writes `ftyp`, then the packets into one `mdat` with a 64-bit header, and keeps the sample table in memory. At the end it builds the `moov`, moves everything after `ftyp` forward by its size, in 1 MiB blocks from the end backwards, and writes the `moov` in front of `mdat`. The output is fast start without a second file. Chunk offsets switch to `co64` when the file passes 4 GiB.

#### Decode times and edit lists

A stream without decode times (from Matroska) gets them from its presentation times. Each decode time is the next presentation time in sorted order, moved earlier by the stream's largest reorder delay, so `ctts` stays non-negative.

An edit list is written when the first presented time is not zero: an empty edit for a late start, or a media time for a reorder delay or a codec delay such as Matroska CodecDelay or an Opus pre-skip.

An edit list from an MP4 or MOV source is copied segment by segment. A segment of length 0, which a fragmented file uses for the rest of the media, gets the length of that rest.

#### ALAC times

ALAC whose times are not counted in samples (Matroska counts milliseconds) is timed again from the samples each packet holds, at its sample rate, so the length matches the packets exactly. A packet stated more than one source tick later than its place, such as after a pause, starts at its own time. Packets that share a time follow each other.

The ALAC configuration is read in both of Apple's forms: 24 bytes alone, or followed by the 24-byte channel layout atom.

#### HEVC, VP9 and color range

- HEVC keeps `hev1` from an MP4 source in every output except MOV. Otherwise it is `hvc1`, which Apple players require.
- VP9 from Matroska gets a `vpcC` built from its first keyframe's uncompressed header (profile, bit depth, subsampling, range) and a level derived from the picture size and frame rate.

The `nclx` box in MP4 must state a range. When color codes come without one, the flag is chosen by codec:

| Codec | Range flag |
|---|---|
| VP9 | From the `vpcC` box |
| H.264 and HEVC | From the first sequence parameter set, where a missing flag means limited |
| Any other codec | Limited, even when the stream itself is full range |

#### MOV

MOV output uses the `qt  ` brand, `mhlr` handlers, `nclc` color, AAC in a version 1 sound description with a `wave` atom, MP3 as `.mp3`, and `mdta` keys for metadata.

#### Chapters

Chapters go to `chpl`, which holds at most 255 chapters with titles of at most 255 bytes. Chapters after the 255th are left out and reported (`video-chapters-dropped`), which `--fail-on-loss` refuses. A longer title is cut to at most 255 bytes, between two characters. A cut title gives no note, so `--fail-on-loss` does not refuse it.

#### Timed text

A 3GPP timed text stream is written as a `tx3g` track (`text` handler, `sbtl` in MOV, null media header) with its sample description copied.

### Writing 3GP, 3G2 and M4V

These containers use the MP4 writer with their own brand:

| Output | Major brand | Compatible brands |
|---|---|---|
| 3GP | `3gp6` when it holds H.264, else `3gp5` when it holds AMR-WB, else `3gp4` | The same brand only |
| 3G2 | `3g2a` | `3g2a` |
| M4V | `M4V ` | `M4V `, `mp42` and `isom` |

H.263 is `s263` with a `d263` box, and AMR is `samr` (NB) or `sawb` (WB) with a `damr` box. Both boxes are copied from the source when it is a 3GP, MP4, MOV or M4V file, and given neutral defaults otherwise.

A codec that the [capability table](#capability-table) does not give to the container is refused before anything is written, so an HEVC source into a 3GP is `video-codec-not-carried`.

### FairPlay files

Files protected with FairPlay are refused on read by name (`video-protected`) and never decrypted. These are files, such as an iTunes M4V, whose sample description is `drms` or `drmi`, or whose `sinf` names the `itun` scheme.

### Writing MKV and WebM

The writer writes these parts in order:

1. The EBML header.
2. A Segment whose size is patched at the end, with a reserved SeekHead.
3. Info: TimestampScale, Duration (patched at the end) and Title.
4. Tracks.
5. Clusters of SimpleBlocks. A video frame that lasts more than a quarter longer or shorter than the one before it is a BlockGroup with a BlockDuration.
6. Cues: one per video keyframe, or per cluster without video.
7. Chapters and Tags (TargetTypeValue 50).

A new cluster starts in any of these cases:

- At a video keyframe, or at any packet of a file without video, once the current cluster spans a second.
- When the packet's relative time would leave the signed 16-bit range.
- When the current cluster reaches 5 MiB.

#### TimestampScale

The TimestampScale is the coarsest of 1 ms, 100 µs, 10 µs and 1 µs in which every stream's ticks are whole. When there is none, it is the coarsest of the four that is no larger than the finest stream tick, so each converted time rounds back to its source tick.

#### Edit lists and times before zero

An MP4 edit list becomes a time shift: the empty edits minus the media time, less the stream's codec delay, which is written as CodecDelay. Opus also gets SeekPreRoll 80 ms.

Matroska cannot store a time before zero. When a shift would start a stream before zero (AAC priming), every stream moves later by the same amount, chosen from the first 16 packets of each stream. Sync between streams is unchanged.

An edit list with more than one non-empty segment, or a rate other than 1, is refused: `the H.264 stream has an edit list of 2 segments, which Matroska cannot express without re-timing packets`. The error kind is `write-failed`. The dry run and the desktop plan show the same refusal.

### What neither family carries

- Subtitle, data and attachment streams, counted as dropped. The exception is the first 3GPP timed text stream, which the MP4 family carries; see [Streams and what is preserved](#streams-and-what-is-preserved).
- Matroska BlockAdditions and DiscardPadding.
- MP4 sample groups (`sgpd`, `sbgp`) and `pasp`.
- Cover art, track and disc numbers, and other iTunes items that are not text. No note names them.

A Matroska track with content compression other than header stripping, or with encryption, reads as an unknown codec and is refused as not carried.

### Implementation and tests: readers and writers

The readers and writers are safe Rust in `core/src/video/bmff/` (ISO BMFF) and `core/src/video/matroska/` (MKV and WebM). `open_demuxer` picks the reader and `muxer_for` returns the writer for a container. The brand is in `ContainerInfo::brand` and `VideoInspection.brand`.

Symphonia, which the [media engine decision](../../architecture/decisions/media-engine.md) names for reading, is not used: its MP4 reader skips `ctts` and `stss`, and its packets carry no keyframe flag.

## MPEG transport and program streams

Iqleb reads MPEG transport streams and program streams and copies streams from them into another container. It never writes them: a transport or program stream as the output is refused (`video-container-unsupported`, `it is offered as an input only`).

| Input | What is read |
|---|---|
| Transport stream | 188-byte packets; the 204-byte packets of DVB-ASI captures, whose 16 parity bytes are skipped unchecked; and the 192-byte BDAV packets of `.m2ts` and `.mts` camcorder and Blu-ray files, whose 4-byte timecode prefix is skipped |
| Program stream | MPEG-1 and MPEG-2 pack headers and PES packets, as in DVD `.vob` and `.mpg` files |

[How the reader is chosen](#how-the-reader-is-chosen) lists the first bytes that select each reader.

### Streams and codecs

| | MPEG-TS, M2TS | MPEG-PS, VOB |
|---|---|---|
| Streams | The first program of the PAT, with the streams of its PMT in PMT order; see [Programs and tables](#programs-and-tables) | Streams in the order their first PES packet appears: ids `E0` to `EF` video, `C0` to `DF` MPEG audio, private stream 1 substreams (`80` to `87` DVD AC-3, with its 4-byte header). A program stream map, when present, names H.264, HEVC and AAC |
| Types read | MPEG video (`01`, `02`), MPEG audio (`03`, `04`), ADTS AAC (`0F`), LATM AAC (`11`), H.264 (`1B`), HEVC (`24`), AC-3 and E-AC-3 (`81`, `84`, `87`, `A1`, or a private stream with an AC-3 or E-AC-3 descriptor; the frame's bitstream id tells AC-3 from E-AC-3) | MPEG-2 video, MPEG audio, DVD AC-3; others as the map says |
| Named and left out | DVB subtitles and teletext (subtitle streams), PGS and text subtitles, other private and data streams, all counted as dropped. DTS, LPCM, TrueHD, VC-1 and MPEG-4 Visual are named: copying one is refused as not carried | DVD subpictures (subtitle streams), DTS and LPCM (named, not carried), other private data |
| Language | The ISO 639 descriptor | None |

MPEG-1 video reads as `MPEG-1 video` and is not carried.

#### Programs and tables

The streams of every other program in the PAT follow those of the first program as streams that are not read. They are named by codec and never selected, so a conversion reports them as left out (`video-streams-dropped`). Their streams past the [stream limit](#limits-and-refusals) are not listed, and a program whose PMT does not appear is not listed either.

A later PMT of the chosen program that names different stream types or PIDs counts as [damage](#damage), and the new streams are not followed. PAT and PMT sections are checked by their CRC-32, and a failing section counts as a damaged packet. PIDs not named by the PMT are ignored.

### Probe

The container header is not enough: a stream's size, frame rate and decoder configuration come from its first pictures and frames. Opening the file therefore reads ahead until one of these points:

- Every audio and video stream has a configuration.
- 2 MiB (transport) or 4 MiB (program) after the first video picture.
- The end of the probe window of 64 MiB.

The packets read meanwhile are queued, not read twice.

When the first video stream has no readable picture inside the window, the file is [refused as damaged](#damaged-and-unreadable-files). An audio stream or a further video stream that stays unreadable is listed as an unreadable data stream and dropped.

### Bitstream adaptation

Every adapter is a framing change, never a re-encode, and the byte lengths in the table are exact:

| Stream | In the source | In the packet |
|---|---|---|
| H.264, HEVC | Annex B start codes | Four-byte length prefixes. Parameter sets (SPS, PPS, VPS) move to `avcC` or `hvcC`; access unit delimiters are dropped; every other NAL unit is copied byte for byte |
| MPEG-2 video | Start codes | Unchanged: sequence headers stay in the stream and the decoder configuration is empty. A frame coded as two fields stays one packet |
| AAC in ADTS | ADTS header and frames | Raw frames; the AudioSpecificConfig is built from the first header. A frame with more than one raw data block, or a channel configuration of 0, is refused |
| AAC in LATM | LOAS and AudioMuxElement | Raw frames, bit-aligned out of the mux element; the AudioSpecificConfig is copied from the StreamMuxConfig. One program, one layer, `frameLengthType` 0 and an in-band configuration are read; anything else is refused |
| AC-3, E-AC-3 | Syncframes | Unchanged; `dac3` or `dec3` is built from the first syncframe. E-AC-3 with dependent substreams is refused, and further independent substreams are skipped |
| MP2, MP3 | Frames | Unchanged. Layer I reads as `MPEG audio layer I` and is not carried |

An H.264 or HEVC parameter set that the probe did not see, or one that differs from a seen one, refuses the file (`its video parameter sets change partway through the file`): a stream is neither split nor re-timed at a change.

#### Pictures and keyframes

Access units are found from the bitstream (NAL unit boundaries, picture start codes), not from PES packets. A picture may span PES packets, and a PES packet may hold several pictures.

Interlaced and field-coded video keeps its flags, because the bitstream and the decoder configuration are untouched (the SPS still says `frame_mbs_only_flag` 0). There is no deinterlacing, and the writers add no field-order box.

These packets are keyframes:

| Stream | Keyframe when |
|---|---|
| H.264 | It holds an IDR picture or a recovery point SEI, or the transport packet carries the random access indicator |
| HEVC | It holds an IRAP picture, or the transport packet carries the random access indicator |
| MPEG-2 video | It holds an I picture |
| Audio | Always |

Pictures before the first keyframe cannot be decoded and are dropped and counted.

### Timestamps in transport and program streams

Presentation and decode times are the PES 90 kHz values, 33 bits wide. Each stream unwraps its own values against the previous one (a step of less than half the range), so a file that crosses the 26.5-hour rollover stays monotonic.

All times then move earlier by the earliest first time of the first video and the first audio stream. The output starts at 0, and the offset between audio and video is exactly the source's. The MP4 writer then writes an edit list for the later stream.

Video keeps the 1/90000 timebase. Audio uses 1/sample rate and counts samples, and resynchronizes to the PES time only when the two differ by a whole frame or more.

A picture with no timestamp of its own (a PES packet holding several, or a DVD B picture) gets its decode time from the previous one plus the frame duration. When such a picture is MPEG-2, it gets its presentation time from its temporal reference and the group of pictures.

The PCR is not used for timing. The adaptation field's discontinuity flag only stops the continuity check from counting that step.

#### Discontinuities

A decode time that goes backwards, or forward by more than 10 seconds, is a discontinuity. The stream continues directly after its previous frame, which keeps every timestamp monotonic, and the step is counted. For audio, a step back counts from one whole frame. An audio step forward of one frame to 10 seconds is counted too, but the audio then continues at its own PES time.

#### Declared duration

The declared duration runs from the first timestamp to the last PTS found in the final 2 MiB. It is declared only when that span is plausible for the file size (at least 100 kbit/s), so a reset near the end never declares a day-long file.

### Damage

Five counters are kept:

| Counter | What counts |
|---|---|
| Lost continuity counters | A lost packet; a duplicated packet is ignored |
| Damaged packets | Transport error flag, lost packet sync, a bad section CRC, a truncated or malformed PES packet, lost audio sync, or a file that ends inside a packet, pack header or start code |
| Timestamp discontinuities | The steps in [Discontinuities](#discontinuities) |
| Leading frames | Pictures before the first keyframe |
| Program map changes | A PMT of the chosen program after the first whose stream types or PIDs differ from the one read |

Some cases are not counted:

- A cut exactly between two packets, because these formats have no required end mark.
- A rest of zero bytes at the end that is shorter than a packet or, in a program stream, than a start code.
- Repeats of an unchanged PMT, and a new version number alone. A new table counts once however often it repeats.

After the last packet the counters become the note `video-stream-damage`, with the total as its count. The counts are known only after the whole file is read, so with `--fail-on-loss` the conversion is [refused at the end](#refusing-a-loss) and the staged output removed, rather than refused up front.

After lost sync, the transport stream reader skips forward to the next place where three packets in a row begin with the sync byte, and the program stream reader to the next start code. More than 16 MiB of skipped bytes in one file is unrecoverable damage, and the file is [refused as damaged](#damaged-and-unreadable-files).

### Protected input and missing programs

Iqleb refuses scrambled input by name and reads nothing further:

| Input | Refusal (`video-protected`) |
|---|---|
| In a transport stream, scrambling control set on a transport packet of a stream in the program, or on a PES packet of a stream that is read | `'IN' is protected with broadcast conditional-access scrambling copy protection. Iqleb does not remove copy protection, so it cannot convert this file.` |
| A program stream PES packet with scrambling control set, which is what a CSS-encrypted DVD sector carries | `'IN' is protected with DVD CSS copy protection. Iqleb does not remove copy protection, so it cannot convert this file.` |

A file with sync but no program association table or program map table, or a program stream with no PES packet, is refused as `video-no-program`.

### What is not read

- The programs after the first. Their streams are listed as left out, but there is no option to choose another program or to pick the largest by bitrate.
- The streams a PMT adds or replaces after the first one. The change is counted as damage and their packets are skipped.
- A PAT that moves the chosen program's PMT.
- The Reed-Solomon parity of 204-byte packets, which is skipped, not checked.
- AACS-encrypted Blu-ray streams. Their packets do not keep sync, so they end as damaged.
- PCR timing, and the timecode prefix of BDAV packets.

### Evidence and beta status

Reading these streams is beta; [What the beta tier waits for](#what-the-beta-tier-waits-for) gives the recheck date and the missing source. The patent evidence for AC-3 and E-AC-3 is secondary, no source was read for MP2, and no primary record of the expiry of any of the three has been read. The evidence for MPEG-2 Systems, the container, is primary and was read on 2026-12-24; the [media engine decision](../../architecture/decisions/media-engine.md#recheck-dates) records what that source says.

The test corpus does not yet hold files from real producers, such as camcorders, set-top boxes and DVDs.

### `.ts` files in file-manager menus

The `.ts` extension is shared with TypeScript. Iqleb reads `.ts` through the command line, the desktop file picker and drag and drop. The file-manager menus differ:

| Menu | `.ts` |
|---|---|
| Windows registry menu, Linux shell menus and macOS Quick Action | No entry |
| Windows 11 package menu | An entry only when the file [holds a transport stream](../../architecture/decisions/ambiguous-extensions-in-menus.md) |

`.mts`, `.m2ts`, `.mpg`, `.mpeg` and `.vob` keep their entries.

### Implementation and tests: MPEG transport and program streams

Both readers are safe Rust in `core/src/video/mpeg/`: `TsDemuxer` reads transport streams and `PsDemuxer` program streams. `open_demuxer` picks them, and `muxer_for` has no writer for them. The limits are `VideoLimits::max_streams`, `VideoLimits::max_probe_bytes` (64 MiB) and `VideoLimits::max_resync_bytes` (16 MiB).

The libFuzzer targets `ts_remux` and `ps_remux` cover the readers. Each passed a run of 120 seconds, recorded in the [release candidate evidence](../../engineering/fuzz-runs/release-candidate-evidence.md).

## Notes

Each note has a stable code and a sentence. `--fail-on-loss` refuses a conversion for the notes marked as a loss.

| Code | Sentence | Loss |
|---|---|---|
| `video-streams-dropped` | `Left out 1 audio stream, 2 subtitle streams (stream 2 audio AAC, stream 3 subtitle, stream 4 subtitle): Iqleb copies one video stream and one audio stream, the first of each unless you select others.` The list names the first eight streams and ends `and N more` after them. | yes |
| `video-chapters-dropped` | `3 chapters cannot be stored in CONTAINER and were left out.` | yes |
| `video-metadata-dropped` | `2 metadata fields cannot be stored in CONTAINER and were left out.` | yes |
| `video-stream-damage` | `Skipped past damage in the source stream: 2 lost continuity counters, 1 timestamp discontinuity. The converted file lacks that data.` | yes |
| `video-brand-found` | `The file is named as M4V but holds MP4 data (brand 'isom'), so it was read as MP4.` | no |
| `video-audio-copied` | `The AAC audio was copied into M4A packet for packet, without re-encoding.` | no |
| `video-audio-reencoded` | `The FLAC audio was decoded and encoded again as WAV.` | no |

When a caption track that holds recording positions is left out, the `video-streams-dropped` sentence also ends with `A caption track that holds recording positions is never copied when metadata is left out (--strip-metadata on the command line).`

`video-audio-copied`, `video-audio-reencoded` and `video-metadata-dropped` appear only for [video to audio](#video-to-audio), because every video target holds metadata. `video-chapters-dropped` appears there, and for an MP4, MOV, 3GP, 3G2 or M4V target when the source has more than 255 chapters.

`video-brand-found` is added by the conversion and is not part of the plan. It appears when the input's extension names a different container than the file's brand does, such as a `.m4v` that is an MP4, a `.mkv` that is a WebM or a `.ts` that is an MP4.

### Refusing a loss

With `--fail-on-loss`, a plan that holds a note marked as a loss is refused before anything is written. The error kind is `fidelity-loss`, with this message:

`Refusing to write 'OUT': the conversion would lose fidelity (CODES). Nothing was written to that path.`

`CODES` lists the notes by their `NoteDetail` names, such as `videoStreamsDropped`.

Damage is known only after the last packet is read, so `video-stream-damage` refuses the conversion then, and no output is published.

### How notes and refusals are reported

- `convert` reports each note with its sentence and a `NoteDetail`. `videoStreamsDropped`, `videoChaptersDropped`, `videoMetadataDropped` and `videoStreamDamage` have a `count`. `videoBrandFound` carries the container found as `key`, and `videoAudioCopied` and `videoAudioReencoded` carry the codec as `key`.
- A refusal is the error kind `video-refused` with the `refusal` and `message` fields. `refusal` holds the kind that this page names, such as `video-codec-not-carried`.
- A refusal by `--fail-on-loss` is the exception: its error kind is `fidelity-loss`, with the names of the notes in `kinds` and no `refusal` field.
- A [damaged or unreadable file](#damaged-and-unreadable-files) has an error kind of its own.
- The command line prints the English sentences.
- The desktop app shows each note as a translated notice. It gives `video-refused` its own title, with a translated sentence for the refusal as the body. A refusal without such a sentence shows the title alone.

### Implementation and tests: notes

In the library, the option behind `--fail-on-loss` is `fail_on_loss`. `iqleb_core::video` gives the refusal the kind `video-fidelity-loss`. The conversion from `VideoError` to `IqlebError` turns it into `fidelity-loss` and the note codes into the `NoteDetail` names, so neither the command line nor its JSON shows `video-fidelity-loss`.

## Limits and refusals

Each limit is checked from the declared container before any packet is read, when the container states the value, and again while reading. A header that omits or understates a value therefore cannot get past the limit. A value equal to its limit converts, and one more is refused. A refusal publishes nothing.

| Limit | Default | Kind | Wording |
|---|---|---|---|
| Duration | 24 hours | `video-duration-limit` | `'IN' runs 25 h 0 min, longer than the 24 h 0 min Iqleb converts in one file. Convert a shorter recording instead.` |
| Resolution | 16,384 by 16,384 | `video-resolution-limit` | `'IN' is 20000 by 1080 pixels, larger than the 16384 by 16384 Iqleb converts.` |
| Packets | 67,108,864 | `video-packet-limit` | `'IN' holds more than 67,108,864 packets, the most Iqleb converts in one file. Convert a shorter recording instead.` |
| Packet size | 128 MiB | `video-packet-size-limit` | `'IN' holds a packet of S, above the L limit.` |
| Container elements | 16,777,216 | `video-element-limit` | `'IN' holds more than 16,777,216 container elements, the most Iqleb converts.` |
| Nesting depth | 32 | `video-nesting-limit` | `'IN' nests its container elements more than 32 levels deep, the most Iqleb converts.` |
| Output | 64 GiB, checked against the plan and against the packet bytes written | `video-output-limit` | `Converting 'IN' would write about S, above the L one output may hold. Convert a shorter recording instead.` |
| Streams in a transport or program stream | 64 | `video-stream-limit` | `'IN' declares more than 64 streams, the most Iqleb reads from one program.` |
| Audio channels | 256 | `video-channel-limit` | `'IN' declares an audio stream of 65535 channels, more than the 256 Iqleb converts.` |
| Working memory | the run's memory share | `video-needs-memory` | `Converting 'IN' needs about S of working memory, above the L this run may use. Free memory or raise IQLEB_MEMORY_BUDGET_MB, then try again.` |
| Free disk space | the planned output | `video-disk-space` | `Converting 'IN' needs about S of free disk space for 'OUT', and only A is free. Free disk space or choose another folder, then try again.` |

### How the limits are applied

- The resolution limit applies to every video stream that the container declares, and the channel limit to every audio stream.
- The channel limit of 256 is far above any real layout: 22.2 is 24 channels, and seventh-order Ambisonics is 64. A Matroska `Channels` element with a damaged size byte reads as 65,535 channels. Such a file is refused from the header, before a packet is read; ffprobe does not accept it either.
- The output limit is checked again on every packet written, because samples that point at the same bytes can write far more than the file holds.
- The duration, packet and packet-size limits are checked again on every packet read. The duration is taken from the furthest presentation time. A length that an MP4 or MOV file marks as unknown is not checked before reading, only per packet.
- Container elements and nesting depth are counted for every box or element that a reader opens while it parses.
- The MP4 and MOV reader also bounds the work that a file can ask of it against the file's size, and refuses a file past that as damaged.

The memory that these readers hold while they assemble pictures and PES packets is bounded by the packet size limit.

### Damaged and unreadable files

A file that is refused as damaged, or that holds a structure Iqleb does not read, has no `video-` kind. The error kind is `read-failed`, with the message `Failed while reading 'IN': DETAIL`. `DETAIL` is a text such as these:

| `DETAIL` | When |
|---|---|
| `the MP4 or MOV structure is damaged: ` and the problem | A box or table of the MP4 family is cut short or contradicts itself |
| `the Matroska structure is damaged: ` and the problem | The same for an MKV or WebM element |
| `the transport stream lost packet sync and did not recover` | More than 16 MiB skipped in one file while the reader searches for the next readable data |
| `the program stream lost its start codes and did not recover` | The same for a program stream |
| `no readable video picture was found at the start of the video stream` | No readable picture of the video stream in the 64 MiB that are read ahead, or before the file ends |
| `its video parameter sets change partway through the file, and Iqleb does not split or re-time a stream there` | An H.264 or HEVC stream in a transport or program stream [changes its parameter sets](#bitstream-adaptation) |

A file that ends in the middle of a read can instead give the error kind `io`, with a message that starts `Could not read 'IN': `.

A writer that cannot store a stream gives the error kind `write-failed`, with the message `Failed while writing 'OUT': DETAIL`. An [edit list that Matroska cannot express](#edit-lists-and-times-before-zero) is such a case.

### Other refusals

| Kind | Described in |
|---|---|
| `video-codec-not-carried` | [Codec not carried](#codec-not-carried-r2) |
| `video-no-video-stream`, `video-stream-not-found`, `video-stream-kind-mismatch` | [Stream selection](#stream-selection) |
| `video-timestamps` | [Timestamps](#timestamps) |
| `video-container-unsupported` | [Unsupported containers](#unsupported-containers-and-refusal-wording) |
| `video-fidelity-loss`, which the command line reports as `fidelity-loss` | [Refusing a loss](#refusing-a-loss) |
| `video-no-audio-stream`, `video-audio-codec-unavailable`, `video-audio-reencode-unavailable` | [Video to audio](#video-to-audio) |
| `video-protected` | [FairPlay files](#fairplay-files), and [Protected input and missing programs](#protected-input-and-missing-programs) for transport and program streams |
| `video-no-program` | [Protected input and missing programs](#protected-input-and-missing-programs) |

### What the video routes do not include

- Output containers other than MP4, MOV, MKV, WebM, 3GP, 3G2 and M4V, apart from the audio files of [Video to audio](#video-to-audio).
- Transport-style input other than MPEG-TS and MPEG-PS, and writing transport streams.
- The 3GPP2 vocoders EVRC, QCELP and SMV.
- DRM of any kind.
- Conversion between GIF and video.
- Subtitle conversion.
- Every transcode, apart from the sound that [Video to audio](#video-to-audio) decodes and encodes.

### Implementation and tests: limits

Refusals are typed: `iqleb_core::video::Refusal`, with a stable `kind()`. `VideoLimits` holds every value, so a caller or a test can lower them. The two limits that end a read as damaged are `max_resync_bytes` and `max_probe_bytes`, and the packet size limit is `max_packet_bytes`.

A demuxer declares its container elements and nesting depth in `ContainerInfo::elements` and `nesting_depth`. It enforces them while it parses with a `StructureGuard`, which it calls for every box or element it opens. A violation surfaces from `next_packet` and becomes the refusal.

## Inspection

`inspect` on an MP4, MOV, MKV, WebM, 3GP, 3G2, M4V, MPEG-TS or MPEG-PS file reports the container and its streams from the container's header, without reading a packet. A transport or program stream is the exception: it is read ahead for its first pictures and frames. `inspect --json` prints the report as `video`.

### Keys of the report

| Key | Content |
|---|---|
| `container` | The container of the file |
| `brand` | The `ftyp` major brand with trailing spaces removed, such as `3gp4`, `M4V` or `isom`; absent for Matroska and for files with no `ftyp` |
| `durationSeconds`, `bitrateBps` | The declared duration and bitrate |
| `streams` | The streams, with the keys in [Keys of a stream](#keys-of-a-stream) |
| `chapterCount`, `metadataCount` | The number of chapters and metadata fields |
| `remuxTargets` | In the order mp4, mov, mkv, webm, 3gp, 3g2, m4v, the beta containers other than the source that carry the chosen video and audio streams (MKV and WebM leave out timed text) |

`remuxTargets` is empty for an unsupported source container, a file with no video stream and a codec that no container carries.

### Keys of a stream

| Key | Streams | Content |
|---|---|---|
| `index`, `kind`, `codec` | all | The index in the container, the kind and the codec |
| `selected` | all | Whether the default selection copies the stream into at least one container; timed text goes into MP4, MOV, 3GP, 3G2 and M4V only |
| `leftOutBy` | a stream that some container copies | The names of the `remuxTargets` that leave the stream out; absent when none does |
| `bitrateBps`, `editListSegments` | all | The bitrate and the number of edit list segments |
| `language` | all | The language code that the container gives the stream, left out when it gives none; see the language rows in [Containers: readers and writers](#containers-readers-and-writers) and [MPEG transport and program streams](#mpeg-transport-and-program-streams) |
| `width`, `height`, `frameRate`, `rotationDegrees`, `colorRange`, `hdr` | video | `frameRate` holds `variable` and `fps` |
| `sampleRate`, `channels` | audio | The sample rate and the number of channels |

The text output of `inspect` shows `leftOutBy` as `(left out in mkv)`, and `(left out)` for a stream that no container copies.

### Implementation and tests: inspection

`VideoInspection::from_info` builds the video part of an `inspect` result from a container's declared properties, without reading a packet. It serializes with camel-case keys and fills `Inspection.video`.

Golden outputs are in `core/tests/video_pipeline/golden/`. Real files must produce the same JSON for the same properties. The golden outputs describe:

- an MP4 with H.264 and AAC
- an MKV with variable-rate rotated VP9 and Opus
- a WebM with HDR10 AV1
- a MOV with an HEVC edit list
- a video-only MP4
- a file with an unsupported container
- a file with a codec that no container carries
- an audio-only MKV
- an HEVC file with HLG and Dolby Vision flags

## Implementation

### The packet pipeline

`convert_video` in `iqleb_core::video` runs a `Demuxer` into a `Muxer`. Both are traits over packets, and neither decodes anything.

#### Packets, demuxers and muxers

A `Packet` holds the stream index, an optional `pts` and `dts` in the stream's timebase, the `duration`, a keyframe flag and the payload bytes.

| `Demuxer` method | What it returns |
|---|---|
| `info()` | The `ContainerInfo`: container name, streams, chapters, metadata, declared duration, bitrate and packet count, element count and nesting depth |
| `next_packet()` | The next packet in file order, or `None` |
| `working_set_bytes()` | The demuxer's own memory |

Each stream in `ContainerInfo` has a `StreamConfig`: codec configuration, source sample entry, language, mastering display, light level and Dolby Vision configuration.

| `Muxer` method | What it does |
|---|---|
| `caps()` | Returns the `MuxerCaps`: the container, the codecs, and whether chapters and metadata are held |
| `begin`, `write_packet`, `finish` | Write to the `MuxSink`, which the pipeline owns |

`MuxSink` allows reading, writing and seeking over the staging file, so a header can be patched and data moved at the end.

#### Timestamps

`Timebase` is a rational number of seconds per tick.

- `rescale` converts between timebases in 128-bit arithmetic, rounds half away from zero and saturates.
- `Timebase::compare` orders times in different timebases exactly, without rounding.
- `Timebase::to_micros` gives the presentation time in microseconds.

The pipeline copies timestamps as the reader gives them, and does not repair or invent any. [When times change](#when-times-change) lists what the readers and writers do. The packets of each chosen stream must meet these conditions, otherwise the file is refused (`video-timestamps`):

- A packet has a timestamp: `dts`, or else `pts`.
- A `dts` never goes back past the stream's previous `dts`.
- A `pts` is never before its `dts`.

A packet with only a `pts` (Matroska) is not checked for order, because presentation order differs from decode order when frames are reordered.

#### Packet queue

`PacketQueue` holds one lane for each chosen stream. It is bounded by packet count (`QUEUE_PACKETS`, 4,096) and by bytes (`QUEUE_BYTES`, 256 MiB).

The pipeline reads until every stream has a packet waiting, then writes the packet with the earliest decode time. Interleaving therefore follows time and not file order.

The queue can be full while a stream has nothing waiting, when a stream ends early or a file stores its streams far apart. The earliest packet is then written anyway: memory stays bounded and each stream keeps its own order.

#### Progress, cancellation and publishing

##### Progress

Progress follows presentation time. `VideoProgress` carries the furthest presentation time reached, which is the end of the latest copied packet in microseconds, and the declared duration. `fraction()` gives the ratio.

One report is made at the start, one each time the time passes another percent of the declared duration, and one after the commit. When the duration is undeclared, a report is made for each further second instead of each percent. Frames reordered by B-frame coding never move the progress backwards.

##### Cancellation

Cancellation is checked before every packet is read, before every packet is written and before the commit. The checks use the shared `ConversionCancellation` with the stage names `decode`, `encode` and `commit`. A canceled conversion publishes nothing and keeps an existing destination.

##### Publishing

Publishing is staged and atomic, as on every other route:

1. The output name is checked, and a staging file is reserved beside it before the first packet is read.
2. The muxer writes into the staging file.
3. The commit renames the staging file over the destination, or links it when an existing destination must be kept.

Any failure removes the staging file. Converting a file onto itself is refused (`output-is-input`) before it is read. A file with no packet is refused as an empty input (`empty-input`).

##### Disk space

Disk space is checked before anything is staged. The plan (`planned_output_bytes`) is the source size plus one sixteenth plus 1 MiB. The conversion is refused when the destination folder has fewer free bytes (`video-disk-space`).

The plan is an estimate and not a bound. A remux copies packets and rewrites only the container, so the output usually ends near the source's size, but nothing holds it to the plan. The only limit on the output is the output ceiling (`max_output_bytes`).

The pipeline asks a `DiskSpace` probe for the free bytes:

- `SystemDiskSpace` reads the free bytes of the volume that holds the destination folder. It uses the same lookup as the free-space check for archives (`sysinfo`'s disk support, no `unsafe`); see [which volumes it cannot see, and what parallel jobs do](archives/entries-limits-and-testing.md#free-disk-space). `convert` passes this probe for every MP4, MOV, MKV, WebM, 3GP, 3G2 and M4V remux.
- `UnknownDiskSpace` always reports that the free space is unknown.

When the lookup finds no volume or the folder cannot be resolved, `SystemDiskSpace` also reports unknown, and the check passes. A probe that fails never blocks a conversion. When the disk is full and the probe missed it, the write reports `write-failed` and the staging file is removed.

#### Memory

A ledger, the same as in the audio family, charges the queued bytes, the packet in flight and the working sets of the demuxer and the muxer after every packet. It records the peak (`VideoReport.peak_memory_bytes`). It refuses the conversion when the total exceeds the conversion's memory share (`VideoLimits.memory_bytes`), which comes from the memory cap that `IQLEB_MEMORY_BUDGET_MB` sets.

The total depends on the queue and the packet sizes, never on the file's length, with one exception: a container that keeps its sample table in memory. That memory grows with the packet count and never with the packet sizes.

| Part | Memory for each packet |
|---|---|
| MP4 and MOV reader | One entry of 40 bytes |
| MP4, MOV and Matroska writers | One index entry of a few dozen bytes |

The MP4 and MOV reader charges the sample table of each track, and the track runs of each fragment, to the same budget before it allocates them. A file that declares more samples than the budget holds is therefore refused (`video-needs-memory`) without the allocation. The text tags of an MP4 or MOV file are charged there too, for every copy that the conversion holds.

A Matroska block is refused when its header-stripping prefix, restored on every laced frame, would grow past the packet limit.

### Codec configuration bytes

A copy-only route carries the decoder configuration of each stream without checking its values. The configuration is in `avcC`, `hvcC`, `esds`, `dac3`, `dOps`, `dfLa`, `alac` and the other sample-entry boxes of MP4 and its family, and in `CodecPrivate` in Matroska.

The bytes of the configuration are copied unchanged, except where the container families store it differently:

| Codec | What changes |
|---|---|
| Opus | The values are rewritten between `dOps` and `OpusHead`, which use different byte orders. |
| FLAC | The `fLaC` marker is added for Matroska and removed for MP4 and its family. |
| ALAC | From an `alac` box or atom, only the 24 configuration bytes are kept. |
| VP8, VP9 | Matroska gets no `CodecPrivate`. The `vpcC` box for a VP9 stream from Matroska is made from the first keyframe. |
| AC-3, E-AC-3 | When a Matroska source has no `CodecPrivate` for the stream, the `dac3` or `dec3` box is made from the first syncframe. |

A copy-only route has no codec-level sanity check, for two reasons:

- A check would have to parse each codec's configuration, which is decoding work outside the product boundary.
- A refusal on a value that Iqleb does not use could reject a file that every player opens.

The only bound is the one that the container already enforces. The configuration is inside the movie header (`moov`, 1 GiB) or inside a Matroska header element (64 MiB), and both are read whole under the memory budget. A configuration that fills its header up to that size is copied unchanged, and one byte more is refused as a read failure.

The channel count that the container declares is read and checked against the [channel limit](#limits-and-refusals), because the plan, the preview and the inspection report it.

#### Implementation and tests: codec configuration

The tests are in `core/tests/video_hostile/codec_config.rs`.

### The plan description

The plan description says what a remux will do, or why it is refused, before any packet is copied. It is made by the same code that a conversion runs, so the line cannot name a different operation from the one that follows.

A remux reads like this:

`Remux to MKV (beta): copy video H.264 (1920x1080, 30 fps), copy audio AAC (48,000 Hz, 2 channels); leave out 1 audio stream; carry 3 chapters and 2 metadata fields.`

With an explicit selection, each copy names its source stream: `copy audio stream 2 AAC (48,000 Hz, 2 channels)`.

A refusal reads like this:

`Refuse: Cannot write 'OUT': WebM cannot carry H.264 streams, and Iqleb copies packets without re-encoding them. Choose a container that carries H.264.`

#### Implementation and tests: plan description

`describe` builds the plan without reading a packet and returns a `PlanDescription`, which has two variants:

- `Remux` holds the target, the tier, the streams copied, what is left out, and the chapters and metadata carried. It carries the copied and the left-out streams as `StreamRef` values (source index, kind, codec) as well as the sentences, so a caller can word them itself.
- `Refuse` holds the refusal.

`describe` runs the same `build` as a conversion, and a test checks every fixture and every target. The `Display` of a `PlanDescription` is the sentence that the plan preview prints. The desktop's `plan_video` command reports it with the `outcome` `remux` or `refuse`.

### Preview and preflight

The command-line dry run and the desktop app show the [plan description](#the-plan-description) and the preflight warnings before a remux.

The preview opens the container and builds the plan from its header and index. Two cases read more: a transport or program stream is read ahead for its first pictures and frames, and with `--strip-metadata` a timed-text track is read for [recording positions](#private-tags---strip-metadata) when the target carries timed text.

#### Warnings

| Warning | When |
|---|---|
| `LargeFile` | The input is at least 4 GiB. |
| `LowDisk` | The folder of the output reports less than twice the planned output as free. An unknown free size warns of nothing. |

A warning is advice. The run itself refuses only when less than the planned output is free (`video-disk-space`).

#### Preview of a video to audio conversion

For a [video to audio](#video-to-audio) target, the preview makes the choice of stream and route that the conversion itself makes, and returns its refusal. Examples are:

- no audio stream
- a codec that Iqleb cannot decode
- a setting that cannot apply to a copied stream
- a declared duration or size over a limit
- a number of channels that the sound cannot be mixed to
- a loss that `--fail-on-loss` refuses

The channels, rate and bit depth of FLAC, ALAC and Vorbis come from the codec's own header. MP3 has none, so the container's values count.

This check reads the header only, and the start of a transport or program stream. Damaged sound, and a speaker layout that the target cannot name, are found only by the run.

#### In the desktop app

The desktop app shows the plan line, the left-out streams and the warnings in a status region under the stream menus. They are translated in every locale from the structured plan. Convert is disabled while the plan is a refusal.

#### Implementation and tests: preview

- `iqleb_core::video::preview(input, output, target, options, disk)` returns the plan description with the preflight warnings. The desktop's `plan_video` command calls it. The command-line dry run calls `preview_remux`, which takes the same arguments and also refuses a pair of formats that has no route.
- For an audio target, `plan_video` and the dry run both call `iqleb_core::check_video_to_audio(input, output, options)` instead.
- `warnings(input_bytes, output, disk)` returns `LargeFile` and `LowDisk`. The thresholds are `LARGE_FILE_BYTES` and `LOW_DISK_HEADROOM`.

### Test harness

The video tests are in five folders of `core/tests/`, with the corpus in `core/tests/fixtures/video/` and four fuzz targets.

#### Pipeline tests

`core/tests/video_pipeline/` holds a test-only container (`IQTV`: a header that describes the streams, chapters and metadata, then packet records) with a demuxer and a muxer that register no route. It exercises the pipeline end to end:

- byte-exact remux of every packet and timestamp, B-frame reordering and preserved stream properties
- stream selection, and chapter and metadata mapping
- every plan outcome and refusal
- every limit at and over its value, declared and while reading
- the queue, timestamp faults, progress, and cancellation at every checkpoint
- atomic commit, memory accounting and the disk-space check

The golden JSON files are checked by `inspection.rs`. `IQLEB_BLESS_GOLDEN=1` rewrites them.

#### Container tests

`core/tests/video_formats/` runs the real readers and writers through `convert_video` over the corpus. It converts every fixture into every container and checks that packet count, order, payload bytes and keyframe flags are identical, and that each stream's presented times keep one constant offset (at most 12 µs of rounding) shared by audio and video. It also covers:

- properties: size, rotation, color, HDR, frame-rate kind, chapters and tags
- fast start, fragments, variable frame rate and clusters of unknown size
- refusals before writing, with the destination kept
- every limit
- truncated and corrupted files

#### Transport and program stream tests

`core/tests/video_mpeg/` runs the transport and program stream readers over the fixtures. It converts every fixture into every container and checks counts, payload bytes, keyframes, timing and the offset between audio and video. It also covers:

- stream properties and decoder configurations
- the 33-bit rollover, and timestamp resets and gaps
- lost, duplicated, damaged and garbage packets, with the damage note and `fail_on_loss`
- scrambled, CSS and program-less input
- subtitle and teletext streams
- every limit, and cancellation
- truncated, flipped and random input

#### Video to audio tests

`core/tests/video_audio/` covers [video to audio](#video-to-audio).

#### Hostile input and fuzzing

`core/tests/video_hostile/` attacks the readers and writers of both container families with hostile input; see [Video hardening](../../engineering/video-hardening.md).

| Fuzz target | What it drives |
|---|---|
| `bmff_remux` | The MP4-family reader into the Matroska writer. It also writes 3GP and M4V. Its corpus holds a 3GP with H.263, AMR and timed text, a 3G2, an M4V and a FairPlay-marked M4V. |
| `matroska_remux` | The Matroska reader into the MP4-family writer. |
| `ts_remux`, `ps_remux` | The transport and program stream readers into the MP4 and Matroska writers. |

`bmff_remux` and `matroska_remux` read again every file that they write.

#### General fixtures

The corpus is generated with ffmpeg 6.1 as a development tool, which is never linked or shipped. These files are 64 by 48 pixels (64 by 64 for AV1) and last one second at 10 frames per second, with a 440 Hz tone:

- H.264 with B-frames and AAC in MP4, also fragmented with `-movflags frag_keyframe+empty_moov+default_base_moof`, and with a variable frame rate from `setpts`
- H.264 with FLAC or Opus in MP4
- MPEG-2 with MP3 in MP4
- VP9 with Opus in MP4
- HEVC with AAC in MOV, rotated with `-display_rotation 90` (the phone case)
- MPEG-4 Visual with ALAC in MOV
- H.264 with FLAC in MKV
- VP9 with Opus in MKV, with BT.709 color, two chapters and tags
- VP9 Profile 1 with RGB color (`gbrp`) in MKV (`mkv-vp9-rgb.mkv`)
- AV1 10-bit with PQ HDR signaling and Vorbis in WebM
- VP8 with Vorbis in WebM, also with its Segment and Cluster sizes rewritten to unknown, as a browser recording stores them
- H.264 with two AAC tracks and an SRT subtitle in MKV

#### 3GPP and M4V fixtures

These files are also ffmpeg 6.1 output:

| File | Content |
|---|---|
| `phone-h263-amr.3gp` | 176 by 144, H.263 from ffmpeg's `h263` encoder, and AMR-NB frames at 12.2 kbit/s. The AMR payload is pseudo-random, because the ffmpeg build used has no AMR encoder: the packets are valid in framing but do not decode to sound. |
| `phone-h263-amr-text.3gp` | The same, with an SRT converted to `tx3g` |
| `phone-mpeg4-aac.3g2` | MPEG-4 Visual and AAC |
| `itunes-h264-aac.m4v` | H.264 Baseline and AAC from ffmpeg's `ipod` muxer, which writes the `M4V ` brand; not a file that iTunes wrote |
| `mp4-h264-aac-renamed.m4v` | A copy of the MP4 fixture, to test a mislabeled file |
| `mp4-h264-aac-timed-text.mp4` | H.264, AAC and timed text in MP4 |
| `itunes-h264-fairplay.m4v` | `itunes-h264-aac.m4v` with its audio sample entry renamed to `drms`. The file is synthetic: it has the FairPlay sample-entry marker and no encrypted data, because no protected file can be made for the corpus. |

The corpus holds no file from a real phone, camera, iTunes or screen recorder.

#### Transport and program stream fixtures

These files are generated the same way, 64 by 48 pixels (64 by 64 interlaced) and two seconds long (six for the rollover file), with a 440 Hz tone:

| File | Content |
|---|---|
| `ts-h264-aac-adts.ts` | H.264 and AAC in ADTS |
| `ts-h264-aac-latm.ts` | H.264 and AAC in LATM (`-mpegts_flags +latm`) |
| `m2ts-avchd-h264-ac3.m2ts` | Interlaced H.264 (`-flags +ilme+ildct`) and AC-3, with `-mpegts_m2ts_mode 1`: the AVCHD camcorder case |
| `ts-hevc-aac.ts` | HEVC and AAC |
| `ts-h264-eac3.ts` | H.264 and E-AC-3 |
| `ts-mpeg2-mp2.ts` | MPEG-2 and MP2 |
| `ts-satellite-mpeg2-ac3-mp2.ts` | MPEG-2 with AC-3 and a second MP2 audio stream: the satellite recording case |
| `ts-pts-rollover.ts` | PTS values that cross 2^33 (`-output_ts_offset 95441`) |
| `vob-mpeg2-ac3.vob` | MPEG-2 and AC-3 (`-f vob`), no encryption: the DVD case |
| `mpg-mpeg2-mp2.mpg` | MPEG-2 and MP2 (`-f dvd`) |
| `mpg-mpeg1-mp2.mpg` | MPEG-1 video and MP2 (`-f mpeg`) |

The corpus holds no file from a real camcorder, satellite receiver or DVD.
