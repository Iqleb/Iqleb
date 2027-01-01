# Beta routes

This page lists every beta conversion route with its limits, and says how a beta route behaves and what makes it stable.

A conversion route is an input format paired with an output format. Every registered route has a maturity tier, either Stable or Beta. The tier belongs to the route, not to the extension: one format can have stable routes and beta routes at the same time.

A beta route works offline and runs normally. It ships labeled, not hidden, because it has known limits that are still being documented or closed. It needs no setting, flag or account. The tier is a label, not telemetry: nothing is sent anywhere.

The routes are grouped by family:

- [Audio](#audio)
- [Sound from video files](#sound-from-video-files)
- [Video containers](#video-containers)
- [Images](#images)
- [SAS transport files](#sas-transport-files)
- [Geodata](#geodata)
- [Documents and mail](#documents-and-mail)
- [Fonts](#fonts)
- [3D models](#3d-models)
- [Tables to PDF](#tables-to-pdf)
- [Tables to Markdown](#tables-to-markdown)
- [PDF tables and PDF to EPUB](#pdf-tables-and-pdf-to-epub)
- [Archives](#archives)
- [Presentations](#presentations)

Each family section starts with the reason for the beta, the condition that ends it and the limits that its routes share. Every route then has an entry with its own limits. `iqleb formats` marks each beta route.

Some families wait for a primary-source check. This check records what the publisher of a format, or another first-hand source such as a standards body, states about the format's layout, license or patents. If such a source contradicts what the project has recorded, the route becomes unsupported. Passing the check does not make a route stable by itself: the route must also meet the [graduation checklist](#graduating-a-route-to-stable).

Video container routes are copy-only. They move the compressed video and audio streams, such as H.264, HEVC, Dolby Vision, AAC, VP9, AV1, Opus and AMR, and the streams of MPEG-TS and MPEG-PS files, into a new container and never encode or decode them. This is an accepted risk, not a legal clearance; see the [media engine decision](../architecture/decisions/media-engine.md#copy-only-routes-2026-11-18).

| Container | Read | Written |
|---|---|---|
| MP4, MOV, MKV, WebM, 3GP, 3G2, M4V | Yes | Yes |
| MPEG-TS, MPEG-PS | Yes, but not for WebM output, because WebM carries none of the codecs that their readers provide | No |

A route from a video file to an audio format copies the chosen audio stream when the target holds its codec. Otherwise it decodes the stream through the audio converter; see [Sound from video files](#sound-from-video-files).

To report a problem with a beta route, see [Support](../../.github/SUPPORT.md). Iqleb sends nothing itself: a report is only what you choose to submit.

## CLI behavior

A beta route converts exactly as a stable one does. Before the conversion starts, `convert` prints one line to standard error:

```
beta route: <input> to <output> runs normally but is still maturing; its limits are in docs/reference/beta-routes.md#<input>-to-<output>
```

The line appears once per route per run, however many files share the route. A run that uses several beta routes prints one line for each route. The line is also printed with `--json`, because standard error is not part of the JSON document.

The line has no anchor when the content of a video file is in another container than its extension names and the file is converted to the named container, such as an `.m4v` file that holds MP4 data to `m4v`:

```
beta route: video remuxing to <output> is still maturing. See docs/reference/beta-routes.md for its limits.
```

The limits for that case are under [Video containers](#video-containers).

The tier affects these options and results as follows:

- Exit codes do not change: the tier never turns a success into a failure or the reverse.
- `--fail-on-loss` judges a beta route by the same rules as a stable one. For some routes, such as PDF tables, it refuses before the conversion starts. The beta line is not a loss note, so it never causes a refusal. A refusal still leaves the destination and the source as they were. See [Fidelity policy](cli.md#fidelity-policy---fail-on-loss).
- `--dry-run` runs no conversion and prints no beta line.

## Desktop behavior

The target picker labels a beta entry. Choosing a beta route for a single file also shows a notice; a plan for several files shows the label only. The notice is shown until one of these actions records the route:

- You press its **Got it** button.
- You press Convert after the notice was visible: it was the first notice beside Convert, or you opened the list of notices for this file and target. Otherwise the notice stays for the next conversion.

The desktop app stores the recorded routes in `settings.json` as `betaNoticesSeen`, a list of `<input format>><target>` keys such as `csv>parquet`, and writes them the same way as every other preference. The notice then stays hidden in every language until the key is removed. If the settings file cannot be read, the app starts with no routes recorded, so the notice appears again.

The notice and the badge on the result are worded in every interface language. The Arabic route name is wrapped in Unicode isolates, so the format names keep their order inside right-to-left text.

## Audio

These routes convert WAV (`.wav`, `.wave`), AIFF (`.aiff`, `.aif`, `.aifc`), FLAC (`.flac`), M4A with Apple Lossless sound (`.m4a`), CAF (`.caf`), AU (`.au`, `.snd`), MP3 (`.mp3`) and Ogg Vorbis (`.ogg`, `.oga`) files. MP3 and Ogg Vorbis are input only. WAV and AIFF convert between each other as stable routes, which are not listed here.

[Audio formats](formats/audio.md) describes the formats, the notes and the [limits and refusals](formats/audio.md#limits-and-refusals) that apply to every audio route, such as the longest duration and the largest number of channels.

### Why the audio routes are beta

A route is beta while the reader or the writer of one of its two formats is beta. Each part below leaves beta when its primary source is recorded and it meets the [graduation checklist](#graduating-a-route-to-stable). The [media engine decision](../architecture/decisions/media-engine.md) holds the sources, and its [blocker table](../architecture/decisions/media-engine.md#graduation-decision-no-row-graduates) names the checklist items that were open at the last check.

| Part | Primary source | Still open |
|---|---|---|
| FLAC reader and writer | Recorded on 2026-11-15: the [Xiph statement](../architecture/decisions/media-engine.md#r1-findings-recorded-2026-11-15) that no known patent covers FLAC | The checklist, including the agreed fuzz CPU-hours for FLAC |
| Ogg reader and Vorbis decoder | Recorded on 2026-11-15: the [Xiph statement](../architecture/decisions/media-engine.md#r1-findings-recorded-2026-11-15) on Vorbis | The checklist; streams with more than two channels; public conformance files with verified licenses |
| MP3 decoder | Recorded on 2026-12-24: the [Fraunhofer statement](../architecture/decisions/media-engine.md#r2-findings-recorded-2026-12-24) on the end of MP3 licensing | The checklist |
| Apple Lossless (ALAC) decoder, for M4A input | Recorded on 2026-11-15: [Apple's license file](../architecture/decisions/media-engine.md#r1-findings-recorded-2026-11-15) and the origin of the decoder, a port of Apple's Apache-2.0 reference decoder | The checklist; tests with files from iTunes, Music and phone recorders, and with 20-bit and 32-bit files from Apple's encoder |
| ALAC encoder, for M4A output | Recorded on 2026-11-15: [Apple's license file](../architecture/decisions/media-engine.md#r1-findings-recorded-2026-11-15). Not recorded: a search for Apple patents, which has not been run. The next check is on 2027-04-25. | The patent search; the checklist |
| CAF and AU readers and writers | None of their own. The codecs that they carry are beta or follow the [media engine decision](../architecture/decisions/media-engine.md). | The checklist. The readers and writers are new. |

The ALAC encoder is a port of Apple's Apache-2.0 encoder; see [ALAC encoder](formats/alac-encoder.md).

### Limits by audio input

WAV and AIFF input is stable. Its formats and refusals are listed in [WAV, AIFF and FLAC](formats/audio.md#wav-aiff-and-flac).

Both can hold an ID3v2 tag in an `ID3 ` chunk. It fills the tag fields that the `LIST INFO` chunk of a WAV file or the text chunks of an AIFF file leave empty, so album artist, disc and cover art can come from either format.

#### FLAC input

- Every frame checksum and the MD5 signature are checked. A file whose signature or length disagrees with its samples is refused, so a damaged file is a read failure and not a partly converted file.
- A depth of 12 or 20 bits is read left-justified in 16 or 24 bits.

See [WAV, AIFF and FLAC](formats/audio.md#wav-aiff-and-flac).

#### M4A input

- Only Apple Lossless is read. AAC, MP3 and every other codec in an MP4 container are refused by name.
- A file with a video track, a fragmented MP4 file and an edit list with several segments are refused by name.
- The samples are decoded bit for bit. 20-bit ALAC is carried left-justified in 24 bits.
- Three to eight channels are reordered from ALAC's center-first order to the WAV order.
- A single edit or iTunes gapless data trims the priming and the padding, the extra samples that an encoder adds at the start and the end.

See [M4A (ALAC)](formats/audio.md#m4a-alac).

#### CAF input

- Linear PCM, FLAC, ALAC and MP3 are read. AAC and every other codec are refused by name.
- FLAC, ALAC and MP3 inside CAF use the same decoders as `.flac`, `.m4a` and `.mp3` files, and are beta on the same terms.
- MP3 inside CAF decodes to 32-bit float samples.

See [CAF and AU](formats/audio.md#caf-and-au).

#### AU input

PCM, G.711 µ-law and G.711 A-law are read. G.711 decodes to 16-bit samples. Every other encoding is refused by name. See [CAF and AU](formats/audio.md#caf-and-au).

#### MP3 input

- MPEG-1, MPEG-2 and MPEG-2.5 Layer III are decoded to 32-bit float samples. Free-format streams and Layer I and II audio are refused.
- A LAME or Info header trims the encoder delay and the padding, so the length matches what was encoded.
- Damaged frames are skipped or replaced with silence of their length. The result reports them in an `audioFramesSkipped` note with the count, and `--fail-on-loss` refuses the conversion after decoding.
- ID3v2 and ID3v1 tags are read.

See [MP3 input](formats/audio.md#mp3-input).

#### Ogg Vorbis input

- A file must hold one Vorbis stream. Opus, FLAC, Speex or Theora in Ogg, interleaved streams and chained streams are refused by name.
- Only mono and stereo are decoded. A stream with more channels is refused by name.
- A stream whose setup header asks for far more decoding work in each packet than usual encoders write is refused as unsupported.
- A damaged page, packet or setup header is refused and not skipped, so a partly damaged file does not convert.
- A file that ends on a whole page without an end-of-stream mark converts up to that page, with an `audioEndMissing` note.
- The samples are decoded to 32-bit float at the stream's own rate. The length is exactly the stream's final granule position.
- The decoder is built and tested on Linux only.

See [Ogg Vorbis](formats/audio.md#ogg-vorbis).

### Limits by audio output

Without `--sample-rate` or `--channels`, the sample rate and the channel count stay as they are, except where the table says otherwise. The samples are written bit for bit when the output holds their format.

| Output | Samples written | Channels and size |
|---|---|---|
| WAV | The depth of the source, integer or float | Output above 4 GiB is written as RF64. |
| AIFF | The depth of the source. Float samples are written as AIFF-C (`fl32` or `fl64`). | Output above 4 GiB is refused. |
| FLAC | 8, 16, 24 or 32-bit integers. 32-bit float is written as 24-bit integers and 64-bit float as 32-bit integers, each with a note. | More than 8 channels are refused. A rate above 655,350 Hz is resampled to 655,350 Hz, with a note. |
| M4A | Apple Lossless with 16, 24 or 32-bit integers. 8-bit samples are widened to 16 bits, without a note. 32-bit float is written at 24 bits and 64-bit float at 32 bits, each with a note. | More than 8 channels and some four, seven and eight-channel speaker layouts, such as quad and 7.1 with side speakers, are refused; see [ALAC encoder](formats/alac-encoder.md). |
| CAF | Little-endian linear PCM at the depth of the source, integer or float | No size limit of its own |
| AU | Big-endian PCM at the depth of the source, integer or float. `--au-encoding mulaw` or `--au-encoding alaw` writes 16-bit G.711 instead, which is lossy and is reported in a note. | Output above 4 GiB is refused. |

A float sample beyond full scale is clipped when it is written as an integer. A float source that is written as integers is reported as `audioBitDepthReduced`, which `--fail-on-loss` refuses. MP3 and Ogg Vorbis sources, and MP3 inside CAF, give no such note, because their samples come from a lossy codec.

Iqleb carries title, artist, album, album artist, track, disc, year, genre, comment and one cover picture. A field that the output cannot hold is left out and reported as a dropped tag field (`audioTagsDropped`), which `--fail-on-loss` refuses. Tags outside these ten fields, such as composer or lyrics, are not carried and not counted, so `--fail-on-loss` does not refuse them; see [Metadata](formats/audio.md#metadata).

| Output | Where the tags go | Fields that have no slot |
|---|---|---|
| WAV | `LIST INFO` chunk | Album artist, disc, cover art |
| AIFF | `NAME`, `AUTH` and `ANNO` chunks (title, artist, comment) | Album, album artist, track, disc, year, genre, cover art |
| FLAC | Vorbis comments and a `PICTURE` block | None |
| M4A | MP4 `ilst` atoms | Cover art that is not JPEG, PNG or BMP |
| CAF | `info` chunk | Album artist, disc, cover art |
| AU | Annotation field | Album artist, disc, cover art |

### wav-to-flac

WAV to FLAC. 8, 16, 24 and 32-bit integer samples are written bit for bit. 32-bit float samples are written as 24-bit integers, 64-bit float is reduced to 32-bit integers, and a rate above 655,350 Hz is resampled to it, each with a note. A source with more than 8 channels is refused. Tags are carried as Vorbis comments. See the [output limits](#limits-by-audio-output).

### wav-to-caf

WAV to CAF, written as little-endian linear PCM at the depth of the source, bit for bit. Album artist, disc and cover art are reported as dropped tag fields. See the [output limits](#limits-by-audio-output).

### wav-to-au

WAV to AU, written as big-endian PCM at the depth of the source. `--au-encoding mulaw` or `--au-encoding alaw` writes 16-bit G.711 instead, which is lossy and is reported in a note. Album artist, disc and cover art are reported as dropped tag fields. Output above 4 GiB is refused. See the [output limits](#limits-by-audio-output).

### wav-to-m4a

WAV to M4A (Apple Lossless). 16, 24 and 32-bit integer samples are written bit for bit. 8-bit samples are widened to 16 bits, without a note. 32-bit float samples are written at 24 bits and 64-bit float samples at 32 bits, each with a note. More than 8 channels, and speaker layouts such as quad and 7.1 with side speakers, are refused. Tags and cover art are carried. See the [output limits](#limits-by-audio-output).

### aiff-to-flac

AIFF or AIFF-C to FLAC. 8, 16, 24 and 32-bit integer samples are written bit for bit. 32-bit float samples are written as 24-bit integers, 64-bit float is reduced to 32-bit integers, and a rate above 655,350 Hz is resampled to it, each with a note. A source with more than 8 channels is refused. The text chunks `NAME`, `AUTH` and `ANNO` become the title, the artist and the comment. See the [output limits](#limits-by-audio-output).

### aiff-to-m4a

AIFF or AIFF-C to M4A (Apple Lossless). 16, 24 and 32-bit integer samples are written bit for bit. 8-bit samples are widened to 16 bits, without a note. 32-bit float samples are written at 24 bits and 64-bit float samples at 32 bits, each with a note. More than 8 channels, and speaker layouts such as quad and 7.1 with side speakers, are refused. Tags and cover art are carried. See the [output limits](#limits-by-audio-output).

### aiff-to-caf

AIFF or AIFF-C to CAF, written as little-endian linear PCM at the depth of the source, bit for bit. Album artist, disc and cover art are reported as dropped tag fields. See the [output limits](#limits-by-audio-output).

### aiff-to-au

AIFF or AIFF-C to AU, written as big-endian PCM at the depth of the source. `--au-encoding mulaw` or `--au-encoding alaw` writes 16-bit G.711 instead, which is lossy and is reported in a note. Album artist, disc and cover art are reported as dropped tag fields. Output above 4 GiB is refused. See the [output limits](#limits-by-audio-output).

### flac-to-wav

FLAC to WAV. The samples are written bit for bit. A file whose MD5 signature or length disagrees with its samples is refused. Album artist, disc and cover art are reported as dropped tag fields. See the [FLAC input limits](#flac-input) and the [output limits](#limits-by-audio-output).

### flac-to-aiff

FLAC to AIFF. The samples are written bit for bit. A file whose MD5 signature or length disagrees with its samples is refused. Album, album artist, track, disc, year, genre and cover art have no slot in AIFF and are reported as dropped tag fields. Output above 4 GiB is refused. See the [FLAC input limits](#flac-input) and the [output limits](#limits-by-audio-output).

### flac-to-m4a

FLAC to M4A (Apple Lossless). 16, 24 and 32-bit samples are written bit for bit; 8-bit samples are widened to 16 bits, without a note. A file whose MD5 signature or length disagrees with its samples is refused. Speaker layouts such as quad and 7.1 with side speakers are refused. Tags and cover art are carried. See the [FLAC input limits](#flac-input) and the [output limits](#limits-by-audio-output).

### flac-to-caf

FLAC to CAF, written as little-endian linear PCM at the depth of the source, bit for bit. A file whose MD5 signature or length disagrees with its samples is refused. Album artist, disc and cover art are reported as dropped tag fields. See the [FLAC input limits](#flac-input) and the [output limits](#limits-by-audio-output).

### flac-to-au

FLAC to AU, written as big-endian PCM at the depth of the source. A file whose MD5 signature or length disagrees with its samples is refused. `--au-encoding mulaw` or `--au-encoding alaw` writes 16-bit G.711 instead, which is lossy and is reported in a note. Album artist, disc and cover art are reported as dropped tag fields. Output above 4 GiB is refused. See the [FLAC input limits](#flac-input) and the [output limits](#limits-by-audio-output).

### flac-to-flac

FLAC to FLAC encodes the audio again at the compression level given by `--flac-level`, or at the sample rate or channel count given by `--sample-rate` or `--channels`. It is refused without one of them. At a new level alone the samples are unchanged. A new rate or channel count is reported in a note. Tags and the front cover are kept. A file whose MD5 signature or length disagrees with its samples is refused. See the [FLAC input limits](#flac-input) and the [output limits](#limits-by-audio-output).

### m4a-to-wav

M4A (Apple Lossless) to WAV. The samples are written bit for bit. Only Apple Lossless is read; an `.m4a` file with AAC is refused by name. Album artist, disc and cover art are reported as dropped tag fields. See the [M4A input limits](#m4a-input) and the [output limits](#limits-by-audio-output).

### m4a-to-aiff

M4A (Apple Lossless) to AIFF. The samples are written bit for bit. Only Apple Lossless is read; an `.m4a` file with AAC is refused by name. Album, album artist, track, disc, year, genre and cover art have no slot in AIFF and are reported as dropped tag fields. Output above 4 GiB is refused. See the [M4A input limits](#m4a-input) and the [output limits](#limits-by-audio-output).

### m4a-to-flac

M4A (Apple Lossless) to FLAC, the default output for an `.m4a` file. The samples are written bit for bit, and a 32-bit ALAC file is written as 32-bit FLAC. Every tag and the cover art are carried. Only Apple Lossless is read; an `.m4a` file with AAC is refused by name. See the [M4A input limits](#m4a-input) and the [output limits](#limits-by-audio-output).

### m4a-to-m4a

M4A (Apple Lossless) to M4A encodes the audio again at the sample rate or channel count given by `--sample-rate` or `--channels`. It is refused without one of them. Only Apple Lossless is read; an `.m4a` file with AAC is refused by name. See the [M4A input limits](#m4a-input) and the [output limits](#limits-by-audio-output).

### m4a-to-caf

M4A (Apple Lossless) to CAF, written as little-endian linear PCM at the depth of the source, bit for bit. Only Apple Lossless is read; an `.m4a` file with AAC is refused by name. Album artist, disc and cover art are reported as dropped tag fields. See the [M4A input limits](#m4a-input) and the [output limits](#limits-by-audio-output).

### m4a-to-au

M4A (Apple Lossless) to AU, written as big-endian PCM at the depth of the source. `--au-encoding mulaw` or `--au-encoding alaw` writes 16-bit G.711 instead, which is lossy and is reported in a note. Only Apple Lossless is read; an `.m4a` file with AAC is refused by name. Album artist, disc and cover art are reported as dropped tag fields. Output above 4 GiB is refused. See the [M4A input limits](#m4a-input) and the [output limits](#limits-by-audio-output).

### caf-to-wav

CAF (linear PCM, FLAC, ALAC or MP3) to WAV. The samples are written bit for bit; MP3 inside CAF decodes to 32-bit float. CAF with AAC is refused by name. Album artist, disc and cover art are reported as dropped tag fields. See the [CAF input limits](#caf-input) and the [output limits](#limits-by-audio-output).

### caf-to-aiff

CAF (linear PCM, FLAC, ALAC or MP3) to AIFF. CAF with AAC is refused by name. Album, album artist, track, disc, year, genre and cover art have no slot in AIFF and are reported as dropped tag fields. Output above 4 GiB is refused. See the [CAF input limits](#caf-input) and the [output limits](#limits-by-audio-output).

### caf-to-flac

CAF (linear PCM, FLAC, ALAC or MP3) to FLAC. Every tag field is carried. CAF with AAC is refused by name. 32-bit float samples are written as 24-bit integers, 64-bit float is reduced to 32-bit integers, and a rate above 655,350 Hz is resampled to it, each with a note. A source with more than 8 channels is refused. See the [CAF input limits](#caf-input) and the [output limits](#limits-by-audio-output).

### caf-to-caf

CAF to CAF reads the file and writes it again as linear PCM, which converts a FLAC, ALAC or MP3 stream inside it. Unlike WAV to WAV, it is not refused without an option. CAF with AAC is refused by name. Album artist, disc and cover art are reported as dropped tag fields. See the [CAF input limits](#caf-input) and the [output limits](#limits-by-audio-output).

### caf-to-au

CAF (linear PCM, FLAC, ALAC or MP3) to AU, written as big-endian PCM at the depth of the source. `--au-encoding mulaw` or `--au-encoding alaw` writes 16-bit G.711 instead, which is lossy and is reported in a note. CAF with AAC is refused by name. Album artist, disc and cover art are reported as dropped tag fields. Output above 4 GiB is refused. See the [CAF input limits](#caf-input) and the [output limits](#limits-by-audio-output).

### caf-to-m4a

CAF (linear PCM, FLAC, ALAC or MP3) to M4A (Apple Lossless). Tags are carried. CAF with AAC is refused by name. 8-bit samples are widened to 16 bits, without a note. 32-bit float samples are written at 24 bits and 64-bit float samples at 32 bits, each with a note. More than 8 channels, and speaker layouts such as quad and 7.1 with side speakers, are refused. See the [CAF input limits](#caf-input) and the [output limits](#limits-by-audio-output).

### au-to-wav

AU (PCM, G.711 µ-law or G.711 A-law) to WAV. The samples are written bit for bit; G.711 decodes to 16-bit samples. Every other AU encoding is refused by name. See the [AU input limits](#au-input) and the [output limits](#limits-by-audio-output).

### au-to-aiff

AU (PCM, G.711 µ-law or G.711 A-law) to AIFF. Album, album artist, track, disc, year, genre and cover art have no slot in AIFF and are reported as dropped tag fields. Output above 4 GiB is refused. Every other AU encoding is refused by name. See the [AU input limits](#au-input) and the [output limits](#limits-by-audio-output).

### au-to-flac

AU (PCM, G.711 µ-law or G.711 A-law) to FLAC. Every tag field is carried. 32-bit float samples are written as 24-bit integers, 64-bit float is reduced to 32-bit integers, and a rate above 655,350 Hz is resampled to it, each with a note. A source with more than 8 channels is refused. Every other AU encoding is refused by name. See the [AU input limits](#au-input) and the [output limits](#limits-by-audio-output).

### au-to-caf

AU (PCM, G.711 µ-law or G.711 A-law) to CAF, written as little-endian linear PCM. Every other AU encoding is refused by name. See the [AU input limits](#au-input) and the [output limits](#limits-by-audio-output).

### au-to-m4a

AU (PCM, G.711 µ-law or G.711 A-law) to M4A (Apple Lossless). Tags are carried. 8-bit samples are widened to 16 bits, without a note. 32-bit float samples are written at 24 bits and 64-bit float samples at 32 bits, each with a note. More than 8 channels, and speaker layouts such as quad and 7.1 with side speakers, are refused. Every other AU encoding is refused by name. See the [AU input limits](#au-input) and the [output limits](#limits-by-audio-output).

### au-to-au

AU to AU reads the file and writes it again as PCM or, with `--au-encoding mulaw` or `--au-encoding alaw`, as 16-bit G.711, which is lossy and is reported in a note. Unlike WAV to WAV, it is not refused without an option. Output above 4 GiB is refused. AU encodings other than PCM, µ-law and A-law are refused by name. See the [AU input limits](#au-input) and the [output limits](#limits-by-audio-output).

### mp3-to-wav

MP3 to WAV with 32-bit float samples. Free-format, Layer I and Layer II audio is refused. Damaged frames are skipped or replaced with silence and reported in an `audioFramesSkipped` note. Album artist, disc and cover art are reported as dropped tag fields. See the [MP3 input limits](#mp3-input) and the [output limits](#limits-by-audio-output).

### mp3-to-aiff

MP3 to AIFF, written as AIFF-C with 32-bit float samples (`fl32`). Free-format, Layer I and Layer II audio is refused. Damaged frames are skipped or replaced with silence and reported in an `audioFramesSkipped` note. Album, album artist, track, disc, year, genre and cover art have no slot in AIFF and are reported as dropped tag fields. Output above 4 GiB is refused. See the [MP3 input limits](#mp3-input) and the [output limits](#limits-by-audio-output).

### mp3-to-flac

MP3 to FLAC. The float samples are written as 24-bit integers, which have the same precision; samples beyond full scale are clipped. Every tag field is carried, and the front cover becomes a `PICTURE` block. Free-format, Layer I and Layer II audio is refused. Damaged frames are skipped or replaced with silence and reported in an `audioFramesSkipped` note. See the [MP3 input limits](#mp3-input) and the [output limits](#limits-by-audio-output).

### mp3-to-m4a

MP3 to M4A (Apple Lossless). The float samples are written at 24 bits, which have the same precision; samples beyond full scale are clipped. Every tag field and the front cover are carried. Free-format, Layer I and Layer II audio is refused. Damaged frames are skipped or replaced with silence and reported in an `audioFramesSkipped` note. See the [MP3 input limits](#mp3-input) and the [output limits](#limits-by-audio-output).

### mp3-to-caf

MP3 to CAF, written as little-endian linear PCM with 32-bit float samples. Free-format, Layer I and Layer II audio is refused. Damaged frames are skipped or replaced with silence and reported in an `audioFramesSkipped` note. Album artist, disc and cover art are reported as dropped tag fields. See the [MP3 input limits](#mp3-input) and the [output limits](#limits-by-audio-output).

### mp3-to-au

MP3 to AU, written as big-endian PCM with 32-bit float samples. `--au-encoding mulaw` or `--au-encoding alaw` writes 16-bit G.711 instead, which is lossy and is reported in a note. Free-format, Layer I and Layer II audio is refused. Damaged frames are skipped or replaced with silence and reported in an `audioFramesSkipped` note. Album artist, disc and cover art are reported as dropped tag fields. Output above 4 GiB is refused. See the [MP3 input limits](#mp3-input) and the [output limits](#limits-by-audio-output).

### oggvorbis-to-wav

Ogg Vorbis (`.ogg`, `.oga`) to WAV with 32-bit float samples at the rate of the stream. Opus and other codecs in Ogg, and Vorbis with more than two channels, are refused by name. A damaged page or packet is refused, not skipped. Album artist, disc and cover art are reported as dropped tag fields. See the [Ogg Vorbis input limits](#ogg-vorbis-input) and the [output limits](#limits-by-audio-output).

### oggvorbis-to-aiff

Ogg Vorbis (`.ogg`, `.oga`) to AIFF, written as AIFF-C with 32-bit float samples. Opus and other codecs in Ogg, and Vorbis with more than two channels, are refused by name. A damaged page or packet is refused, not skipped. Album, album artist, track, disc, year, genre and cover art have no slot in AIFF and are reported as dropped tag fields. Output above 4 GiB is refused. See the [Ogg Vorbis input limits](#ogg-vorbis-input) and the [output limits](#limits-by-audio-output).

### oggvorbis-to-caf

Ogg Vorbis (`.ogg`, `.oga`) to CAF, written as little-endian linear PCM with 32-bit float samples. Opus and other codecs in Ogg, and Vorbis with more than two channels, are refused by name. A damaged page or packet is refused, not skipped. Album artist, disc and cover art are reported as dropped tag fields. See the [Ogg Vorbis input limits](#ogg-vorbis-input) and the [output limits](#limits-by-audio-output).

### oggvorbis-to-au

Ogg Vorbis (`.ogg`, `.oga`) to AU, written as big-endian PCM with 32-bit float samples. `--au-encoding mulaw` or `--au-encoding alaw` writes 16-bit G.711 instead, which is lossy and is reported in a note. Opus and other codecs in Ogg, and Vorbis with more than two channels, are refused by name. A damaged page or packet is refused, not skipped. Album artist, disc and cover art are reported as dropped tag fields. Output above 4 GiB is refused. See the [Ogg Vorbis input limits](#ogg-vorbis-input) and the [output limits](#limits-by-audio-output).

### oggvorbis-to-flac

Ogg Vorbis (`.ogg`, `.oga`) to FLAC. FLAC holds no float samples, so the decoded samples are written as 24-bit integers. The Vorbis comments are carried, and the cover art (`METADATA_BLOCK_PICTURE`) becomes a `PICTURE` block. Opus and other codecs in Ogg, and Vorbis with more than two channels, are refused by name. A damaged page or packet is refused, not skipped. See the [Ogg Vorbis input limits](#ogg-vorbis-input) and the [output limits](#limits-by-audio-output).

### oggvorbis-to-m4a

Ogg Vorbis (`.ogg`, `.oga`) to M4A (Apple Lossless). ALAC holds no float samples, so the decoded samples are written as 24-bit integers. Tags and cover art are carried. Opus and other codecs in Ogg, and Vorbis with more than two channels, are refused by name. A damaged page or packet is refused, not skipped. See the [Ogg Vorbis input limits](#ogg-vorbis-input) and the [output limits](#limits-by-audio-output).

## Sound from video files

These routes write one sound stream of a video file as WAV, AIFF, FLAC, M4A, CAF or AU, without the video. [Video to audio](formats/video.md#video-to-audio) describes how the stream is chosen and converted.

### Why sound from video files is beta

The readers of the video containers are beta until the next primary-source check, on 2027-04-25, records the source in the table and the route meets the [graduation checklist](#graduating-a-route-to-stable). The source was not readable, or did not answer the question, on 2026-11-15 and 2026-12-24; see [Recheck dates](../architecture/decisions/media-engine.md#recheck-dates).

| Video file | What the primary-source check records |
|---|---|
| MP4, MOV, 3GP, 3G2, M4V | What became of the MPEG-4 Systems patent pool |
| MKV, WebM | The result of the IETF search for patent disclosures on Matroska (RFC 9559) |
| MPEG-TS, MPEG-PS | The patent records of AC-3, E-AC-3 and MP2. The list of the MPEG-2 Systems patent pool was recorded on 2026-12-24. |

Sound that is decoded or written as FLAC, M4A, CAF or AU also waits for the conditions in [Why the audio routes are beta](#why-the-audio-routes-are-beta).

### Limits of sound from video files

One sound stream is written: the first one, or the one that `--audio-stream` names by its index in the container. The stream is copied packet for packet when the output holds its codec. Otherwise it is decoded and written through the audio converter, which adds its own notes.

| Codec of the stream | To M4A | To FLAC | To WAV, AIFF, CAF or AU |
|---|---|---|---|
| AAC | Copied | Refused | Refused |
| ALAC | Copied | Decoded | Decoded |
| FLAC | Decoded | Copied | Decoded |
| MP3, and Vorbis in mono or stereo | Decoded | Decoded | Decoded |
| Opus, AC-3, E-AC-3, MP2, AMR, Vorbis with more than two channels, and every other codec | Refused | Refused | Refused |

A refusal comes before anything is written:

| Case | Refusal |
|---|---|
| AAC to any output but M4A | `video-codec-not-carried` |
| A codec that Iqleb cannot decode | `video-audio-codec-unavailable` |
| A file with no sound stream | `video-no-audio-stream` |
| AAC to M4A with a change of rate, channels or quality | `video-audio-reencode-unavailable`, because the change needs a decoder |

- A change of rate or channels, or `--flac-level` for FLAC output, turns a copy of ALAC or FLAC into a decode and encode.
- Vorbis sound is read from MKV and WebM files only, and FLAC and ALAC sound from every video file except MPEG-TS and MPEG-PS. In the other video files such a stream does not convert.
- PCM sound in a video file is not read.
- MP3, Ogg Vorbis, Opus and raw AAC output do not exist. AAC is written only as a copy in M4A.
- Title, artist, album, album artist, year, genre and comment are carried where the output holds them; see the [output limits](#limits-by-audio-output). A copy into M4A or FLAC carries the other metadata fields too. A decode counts them as dropped (`videoMetadataDropped`), also for FLAC and M4A.
- A decoded MP3 stream can be one frame longer than the sound in the video file, because the samples that the encoder added at the start are not trimmed.
- Cover art is not read from a video file, and no tags are read from MPEG-TS and MPEG-PS files. Track and disc numbers of an MP4, MOV, M4V, 3GP or 3G2 file are not carried either. No note names these numbers.
- Chapters are counted and left out (`videoChaptersDropped`).
- Sound, subtitle and other streams that were not chosen are listed in the `videoStreamsDropped` note. The video itself is not counted.
- AIFF and AU output above 4 GiB is refused.

### mp4-to-wav

Sound of an MP4 (`.mp4`) file to WAV. FLAC, ALAC and MP3 sound is decoded. AAC sound converts only to M4A and is refused here, as is every codec that Iqleb cannot decode, such as Opus and AC-3. Album artist has no slot in WAV and is reported as a dropped tag field. See [limits of sound from video files](#limits-of-sound-from-video-files).

### mp4-to-aiff

Sound of an MP4 (`.mp4`) file to AIFF. FLAC, ALAC and MP3 sound is decoded. AAC sound converts only to M4A and is refused here, as is every codec that Iqleb cannot decode, such as Opus and AC-3. Album, album artist, year and genre have no slot in AIFF and are reported as dropped tag fields. Output above 4 GiB is refused. See [limits of sound from video files](#limits-of-sound-from-video-files).

### mp4-to-flac

Sound of an MP4 (`.mp4`) file to FLAC. FLAC sound is copied frame for frame with its STREAMINFO block. ALAC and MP3 sound is decoded and encoded as FLAC. AAC sound converts only to M4A and is refused here, as is every codec that Iqleb cannot decode, such as Opus and AC-3. See [limits of sound from video files](#limits-of-sound-from-video-files).

### mp4-to-m4a

Sound of an MP4 (`.mp4`) file to M4A, the only output that AAC can reach. AAC and ALAC sound is copied packet for packet. FLAC and MP3 sound is decoded and written as Apple Lossless. Every codec that Iqleb cannot decode, such as Opus and AC-3, is refused. See [limits of sound from video files](#limits-of-sound-from-video-files).

### mp4-to-caf

Sound of an MP4 (`.mp4`) file to CAF. FLAC, ALAC and MP3 sound is decoded. AAC sound converts only to M4A and is refused here, as is every codec that Iqleb cannot decode, such as Opus and AC-3. Album artist has no slot in CAF and is reported as a dropped tag field. See [limits of sound from video files](#limits-of-sound-from-video-files).

### mp4-to-au

Sound of an MP4 (`.mp4`) file to AU. FLAC, ALAC and MP3 sound is decoded. AAC sound converts only to M4A and is refused here, as is every codec that Iqleb cannot decode, such as Opus and AC-3. Album artist has no slot in AU and is reported as a dropped tag field. Output above 4 GiB is refused. See [limits of sound from video files](#limits-of-sound-from-video-files).

### mov-to-wav

Sound of a MOV (`.mov`) file to WAV. FLAC, ALAC and MP3 sound is decoded. AAC sound converts only to M4A and is refused here, as is every codec that Iqleb cannot decode, such as Opus and AC-3. Album artist has no slot in WAV and is reported as a dropped tag field. See [limits of sound from video files](#limits-of-sound-from-video-files).

### mov-to-aiff

Sound of a MOV (`.mov`) file to AIFF. FLAC, ALAC and MP3 sound is decoded. AAC sound converts only to M4A and is refused here, as is every codec that Iqleb cannot decode, such as Opus and AC-3. Album, album artist, year and genre have no slot in AIFF and are reported as dropped tag fields. Output above 4 GiB is refused. See [limits of sound from video files](#limits-of-sound-from-video-files).

### mov-to-flac

Sound of a MOV (`.mov`) file to FLAC. FLAC sound is copied frame for frame with its STREAMINFO block. ALAC and MP3 sound is decoded and encoded as FLAC. AAC sound converts only to M4A and is refused here, as is every codec that Iqleb cannot decode, such as Opus and AC-3. See [limits of sound from video files](#limits-of-sound-from-video-files).

### mov-to-m4a

Sound of a MOV (`.mov`) file to M4A, the only output that AAC can reach. AAC and ALAC sound is copied packet for packet. FLAC and MP3 sound is decoded and written as Apple Lossless. Every codec that Iqleb cannot decode, such as Opus and AC-3, is refused. See [limits of sound from video files](#limits-of-sound-from-video-files).

### mov-to-caf

Sound of a MOV (`.mov`) file to CAF. FLAC, ALAC and MP3 sound is decoded. AAC sound converts only to M4A and is refused here, as is every codec that Iqleb cannot decode, such as Opus and AC-3. Album artist has no slot in CAF and is reported as a dropped tag field. See [limits of sound from video files](#limits-of-sound-from-video-files).

### mov-to-au

Sound of a MOV (`.mov`) file to AU. FLAC, ALAC and MP3 sound is decoded. AAC sound converts only to M4A and is refused here, as is every codec that Iqleb cannot decode, such as Opus and AC-3. Album artist has no slot in AU and is reported as a dropped tag field. Output above 4 GiB is refused. See [limits of sound from video files](#limits-of-sound-from-video-files).

### mkv-to-wav

Sound of an MKV (`.mkv`) file to WAV. FLAC, ALAC, MP3 and mono or stereo Vorbis sound is decoded. AAC sound converts only to M4A and is refused here, as is every codec that Iqleb cannot decode, such as Opus and AC-3. Album artist has no slot in WAV and is reported as a dropped tag field. See [limits of sound from video files](#limits-of-sound-from-video-files).

### mkv-to-aiff

Sound of an MKV (`.mkv`) file to AIFF. FLAC, ALAC, MP3 and mono or stereo Vorbis sound is decoded. AAC sound converts only to M4A and is refused here, as is every codec that Iqleb cannot decode, such as Opus and AC-3. Album, album artist, year and genre have no slot in AIFF and are reported as dropped tag fields. Output above 4 GiB is refused. See [limits of sound from video files](#limits-of-sound-from-video-files).

### mkv-to-flac

Sound of an MKV (`.mkv`) file to FLAC. FLAC sound is copied frame for frame with its STREAMINFO block. ALAC, MP3 and mono or stereo Vorbis sound is decoded and encoded as FLAC. AAC sound converts only to M4A and is refused here, as is every codec that Iqleb cannot decode, such as Opus and AC-3. See [limits of sound from video files](#limits-of-sound-from-video-files).

### mkv-to-m4a

Sound of an MKV (`.mkv`) file to M4A, the only output that AAC can reach. AAC and ALAC sound is copied packet for packet. FLAC, MP3 and mono or stereo Vorbis sound is decoded and written as Apple Lossless. Every codec that Iqleb cannot decode, such as Opus and AC-3, is refused. See [limits of sound from video files](#limits-of-sound-from-video-files).

### mkv-to-caf

Sound of an MKV (`.mkv`) file to CAF. FLAC, ALAC, MP3 and mono or stereo Vorbis sound is decoded. AAC sound converts only to M4A and is refused here, as is every codec that Iqleb cannot decode, such as Opus and AC-3. Album artist has no slot in CAF and is reported as a dropped tag field. See [limits of sound from video files](#limits-of-sound-from-video-files).

### mkv-to-au

Sound of an MKV (`.mkv`) file to AU. FLAC, ALAC, MP3 and mono or stereo Vorbis sound is decoded. AAC sound converts only to M4A and is refused here, as is every codec that Iqleb cannot decode, such as Opus and AC-3. Album artist has no slot in AU and is reported as a dropped tag field. Output above 4 GiB is refused. See [limits of sound from video files](#limits-of-sound-from-video-files).

### webm-to-wav

Sound of a WebM (`.webm`) file to WAV. FLAC, ALAC, MP3 and mono or stereo Vorbis sound is decoded. AAC sound converts only to M4A and is refused here, as is every codec that Iqleb cannot decode, such as Opus. Album artist has no slot in WAV and is reported as a dropped tag field. See [limits of sound from video files](#limits-of-sound-from-video-files).

### webm-to-aiff

Sound of a WebM (`.webm`) file to AIFF. FLAC, ALAC, MP3 and mono or stereo Vorbis sound is decoded. AAC sound converts only to M4A and is refused here, as is every codec that Iqleb cannot decode, such as Opus. Album, album artist, year and genre have no slot in AIFF and are reported as dropped tag fields. Output above 4 GiB is refused. See [limits of sound from video files](#limits-of-sound-from-video-files).

### webm-to-flac

Sound of a WebM (`.webm`) file to FLAC. FLAC sound is copied frame for frame with its STREAMINFO block. ALAC, MP3 and mono or stereo Vorbis sound is decoded and encoded as FLAC. AAC sound converts only to M4A and is refused here, as is every codec that Iqleb cannot decode, such as Opus. See [limits of sound from video files](#limits-of-sound-from-video-files).

### webm-to-m4a

Sound of a WebM (`.webm`) file to M4A, the only output that AAC can reach. AAC and ALAC sound is copied packet for packet. FLAC, MP3 and mono or stereo Vorbis sound is decoded and written as Apple Lossless. Every codec that Iqleb cannot decode, such as Opus, is refused. See [limits of sound from video files](#limits-of-sound-from-video-files).

### webm-to-caf

Sound of a WebM (`.webm`) file to CAF. FLAC, ALAC, MP3 and mono or stereo Vorbis sound is decoded. AAC sound converts only to M4A and is refused here, as is every codec that Iqleb cannot decode, such as Opus. Album artist has no slot in CAF and is reported as a dropped tag field. See [limits of sound from video files](#limits-of-sound-from-video-files).

### webm-to-au

Sound of a WebM (`.webm`) file to AU. FLAC, ALAC, MP3 and mono or stereo Vorbis sound is decoded. AAC sound converts only to M4A and is refused here, as is every codec that Iqleb cannot decode, such as Opus. Album artist has no slot in AU and is reported as a dropped tag field. Output above 4 GiB is refused. See [limits of sound from video files](#limits-of-sound-from-video-files).

### 3gp-to-wav

Sound of a 3GP (`.3gp`) file to WAV. FLAC, ALAC and MP3 sound is decoded. AAC sound converts only to M4A and is refused here, as is every codec that Iqleb cannot decode, such as AMR. Album artist has no slot in WAV and is reported as a dropped tag field. See [limits of sound from video files](#limits-of-sound-from-video-files).

### 3gp-to-aiff

Sound of a 3GP (`.3gp`) file to AIFF. FLAC, ALAC and MP3 sound is decoded. AAC sound converts only to M4A and is refused here, as is every codec that Iqleb cannot decode, such as AMR. Album, album artist, year and genre have no slot in AIFF and are reported as dropped tag fields. Output above 4 GiB is refused. See [limits of sound from video files](#limits-of-sound-from-video-files).

### 3gp-to-flac

Sound of a 3GP (`.3gp`) file to FLAC. FLAC sound is copied frame for frame with its STREAMINFO block. ALAC and MP3 sound is decoded and encoded as FLAC. AAC sound converts only to M4A and is refused here, as is every codec that Iqleb cannot decode, such as AMR. See [limits of sound from video files](#limits-of-sound-from-video-files).

### 3gp-to-m4a

Sound of a 3GP (`.3gp`) file to M4A, the only output that AAC can reach. AAC and ALAC sound is copied packet for packet. FLAC and MP3 sound is decoded and written as Apple Lossless. Every codec that Iqleb cannot decode, such as AMR, is refused. See [limits of sound from video files](#limits-of-sound-from-video-files).

### 3gp-to-caf

Sound of a 3GP (`.3gp`) file to CAF. FLAC, ALAC and MP3 sound is decoded. AAC sound converts only to M4A and is refused here, as is every codec that Iqleb cannot decode, such as AMR. Album artist has no slot in CAF and is reported as a dropped tag field. See [limits of sound from video files](#limits-of-sound-from-video-files).

### 3gp-to-au

Sound of a 3GP (`.3gp`) file to AU. FLAC, ALAC and MP3 sound is decoded. AAC sound converts only to M4A and is refused here, as is every codec that Iqleb cannot decode, such as AMR. Album artist has no slot in AU and is reported as a dropped tag field. Output above 4 GiB is refused. See [limits of sound from video files](#limits-of-sound-from-video-files).

### 3g2-to-wav

Sound of a 3G2 (`.3g2`) file to WAV. FLAC, ALAC and MP3 sound is decoded. AAC sound converts only to M4A and is refused here, as is every codec that Iqleb cannot decode, such as AMR. Album artist has no slot in WAV and is reported as a dropped tag field. See [limits of sound from video files](#limits-of-sound-from-video-files).

### 3g2-to-aiff

Sound of a 3G2 (`.3g2`) file to AIFF. FLAC, ALAC and MP3 sound is decoded. AAC sound converts only to M4A and is refused here, as is every codec that Iqleb cannot decode, such as AMR. Album, album artist, year and genre have no slot in AIFF and are reported as dropped tag fields. Output above 4 GiB is refused. See [limits of sound from video files](#limits-of-sound-from-video-files).

### 3g2-to-flac

Sound of a 3G2 (`.3g2`) file to FLAC. FLAC sound is copied frame for frame with its STREAMINFO block. ALAC and MP3 sound is decoded and encoded as FLAC. AAC sound converts only to M4A and is refused here, as is every codec that Iqleb cannot decode, such as AMR. See [limits of sound from video files](#limits-of-sound-from-video-files).

### 3g2-to-m4a

Sound of a 3G2 (`.3g2`) file to M4A, the only output that AAC can reach. AAC and ALAC sound is copied packet for packet. FLAC and MP3 sound is decoded and written as Apple Lossless. Every codec that Iqleb cannot decode, such as AMR, is refused. See [limits of sound from video files](#limits-of-sound-from-video-files).

### 3g2-to-caf

Sound of a 3G2 (`.3g2`) file to CAF. FLAC, ALAC and MP3 sound is decoded. AAC sound converts only to M4A and is refused here, as is every codec that Iqleb cannot decode, such as AMR. Album artist has no slot in CAF and is reported as a dropped tag field. See [limits of sound from video files](#limits-of-sound-from-video-files).

### 3g2-to-au

Sound of a 3G2 (`.3g2`) file to AU. FLAC, ALAC and MP3 sound is decoded. AAC sound converts only to M4A and is refused here, as is every codec that Iqleb cannot decode, such as AMR. Album artist has no slot in AU and is reported as a dropped tag field. Output above 4 GiB is refused. See [limits of sound from video files](#limits-of-sound-from-video-files).

### m4v-to-wav

Sound of an M4V (`.m4v`) file to WAV. FLAC, ALAC and MP3 sound is decoded. AAC sound converts only to M4A and is refused here, as is every codec that Iqleb cannot decode, such as AC-3. Album artist has no slot in WAV and is reported as a dropped tag field. See [limits of sound from video files](#limits-of-sound-from-video-files).

### m4v-to-aiff

Sound of an M4V (`.m4v`) file to AIFF. FLAC, ALAC and MP3 sound is decoded. AAC sound converts only to M4A and is refused here, as is every codec that Iqleb cannot decode, such as AC-3. Album, album artist, year and genre have no slot in AIFF and are reported as dropped tag fields. Output above 4 GiB is refused. See [limits of sound from video files](#limits-of-sound-from-video-files).

### m4v-to-flac

Sound of an M4V (`.m4v`) file to FLAC. FLAC sound is copied frame for frame with its STREAMINFO block. ALAC and MP3 sound is decoded and encoded as FLAC. AAC sound converts only to M4A and is refused here, as is every codec that Iqleb cannot decode, such as AC-3. See [limits of sound from video files](#limits-of-sound-from-video-files).

### m4v-to-m4a

Sound of an M4V (`.m4v`) file to M4A, the only output that AAC can reach. AAC and ALAC sound is copied packet for packet. FLAC and MP3 sound is decoded and written as Apple Lossless. Every codec that Iqleb cannot decode, such as AC-3, is refused. See [limits of sound from video files](#limits-of-sound-from-video-files).

### m4v-to-caf

Sound of an M4V (`.m4v`) file to CAF. FLAC, ALAC and MP3 sound is decoded. AAC sound converts only to M4A and is refused here, as is every codec that Iqleb cannot decode, such as AC-3. Album artist has no slot in CAF and is reported as a dropped tag field. See [limits of sound from video files](#limits-of-sound-from-video-files).

### m4v-to-au

Sound of an M4V (`.m4v`) file to AU. FLAC, ALAC and MP3 sound is decoded. AAC sound converts only to M4A and is refused here, as is every codec that Iqleb cannot decode, such as AC-3. Album artist has no slot in AU and is reported as a dropped tag field. Output above 4 GiB is refused. See [limits of sound from video files](#limits-of-sound-from-video-files).

### mpegts-to-wav

Sound of an MPEG transport stream (`.ts`, `.mts`, `.m2ts`) to WAV. MP3 sound is decoded. AAC sound converts only to M4A and is refused here; AC-3, E-AC-3 and MP2 sound is refused for every audio output. See [limits of sound from video files](#limits-of-sound-from-video-files).

### mpegts-to-aiff

Sound of an MPEG transport stream (`.ts`, `.mts`, `.m2ts`) to AIFF. MP3 sound is decoded. AAC sound converts only to M4A and is refused here; AC-3, E-AC-3 and MP2 sound is refused for every audio output. Output above 4 GiB is refused. See [limits of sound from video files](#limits-of-sound-from-video-files).

### mpegts-to-flac

Sound of an MPEG transport stream (`.ts`, `.mts`, `.m2ts`) to FLAC. MP3 sound is decoded and encoded as FLAC. AAC sound converts only to M4A and is refused here; AC-3, E-AC-3 and MP2 sound is refused for every audio output. See [limits of sound from video files](#limits-of-sound-from-video-files).

### mpegts-to-m4a

Sound of an MPEG transport stream (`.ts`, `.mts`, `.m2ts`) to M4A, the only output that AAC can reach. AAC sound is copied packet for packet. MP3 sound is decoded and written as Apple Lossless. AC-3, E-AC-3 and MP2 sound is refused for every audio output. See [limits of sound from video files](#limits-of-sound-from-video-files).

### mpegts-to-caf

Sound of an MPEG transport stream (`.ts`, `.mts`, `.m2ts`) to CAF. MP3 sound is decoded. AAC sound converts only to M4A and is refused here; AC-3, E-AC-3 and MP2 sound is refused for every audio output. See [limits of sound from video files](#limits-of-sound-from-video-files).

### mpegts-to-au

Sound of an MPEG transport stream (`.ts`, `.mts`, `.m2ts`) to AU. MP3 sound is decoded. AAC sound converts only to M4A and is refused here; AC-3, E-AC-3 and MP2 sound is refused for every audio output. Output above 4 GiB is refused. See [limits of sound from video files](#limits-of-sound-from-video-files).

### mpegps-to-wav

Sound of an MPEG program stream (`.mpg`, `.mpeg`, `.vob`) to WAV. MP3 sound is decoded. AAC sound converts only to M4A and is refused here; AC-3, E-AC-3 and MP2 sound is refused for every audio output. See [limits of sound from video files](#limits-of-sound-from-video-files).

### mpegps-to-aiff

Sound of an MPEG program stream (`.mpg`, `.mpeg`, `.vob`) to AIFF. MP3 sound is decoded. AAC sound converts only to M4A and is refused here; AC-3, E-AC-3 and MP2 sound is refused for every audio output. Output above 4 GiB is refused. See [limits of sound from video files](#limits-of-sound-from-video-files).

### mpegps-to-flac

Sound of an MPEG program stream (`.mpg`, `.mpeg`, `.vob`) to FLAC. MP3 sound is decoded and encoded as FLAC. AAC sound converts only to M4A and is refused here; AC-3, E-AC-3 and MP2 sound is refused for every audio output. See [limits of sound from video files](#limits-of-sound-from-video-files).

### mpegps-to-m4a

Sound of an MPEG program stream (`.mpg`, `.mpeg`, `.vob`) to M4A, the only output that AAC can reach. AAC sound is copied packet for packet. MP3 sound is decoded and written as Apple Lossless. AC-3, E-AC-3 and MP2 sound is refused for every audio output. See [limits of sound from video files](#limits-of-sound-from-video-files).

### mpegps-to-caf

Sound of an MPEG program stream (`.mpg`, `.mpeg`, `.vob`) to CAF. MP3 sound is decoded. AAC sound converts only to M4A and is refused here; AC-3, E-AC-3 and MP2 sound is refused for every audio output. See [limits of sound from video files](#limits-of-sound-from-video-files).

### mpegps-to-au

Sound of an MPEG program stream (`.mpg`, `.mpeg`, `.vob`) to AU. MP3 sound is decoded. AAC sound converts only to M4A and is refused here; AC-3, E-AC-3 and MP2 sound is refused for every audio output. Output above 4 GiB is refused. See [limits of sound from video files](#limits-of-sound-from-video-files).

## Video containers

These routes move the video and audio of a file from one container to another: MP4, MOV, MKV, WebM, 3GP, 3G2 and M4V in both directions, and MPEG transport streams (MPEG-TS) and MPEG program streams (MPEG-PS) as inputs only. They are copy-only routes: Iqleb copies video and audio streams, such as H.264, HEVC, Dolby Vision, AAC, VP9, AV1, Opus and AMR, and MPEG-TS and MPEG-PS streams, into a new container, and never encodes or decodes them.

[Video formats](formats/video.md) holds the full reference. A route from a video file to an audio file follows other rules; see [mp4-to-wav](#mp4-to-wav).

### Why the video routes are beta

Each container is beta until a primary-source check, which records what a named body publishes about patents on the container or its codecs, is done and the route meets the [graduation checklist](#graduating-a-route-to-stable). The next check is on 2027-04-25. A route waits for the check of its input and of its output:

| Container | What the check must record | State |
|---|---|---|
| MP4, MOV, 3GP, 3G2, M4V | What became of the MPEG-4 Systems patent pool | No page read on 2026-12-24 states it |
| MKV, WebM | The IETF search for patent disclosures on RFC 9559 (Matroska) | The search was not readable on 2026-12-24 |
| MPEG-TS (M2TS included), MPEG-PS | The patent records of AC-3, E-AC-3 and MP2 | The list of the MPEG-2 Systems patent pool was recorded on 2026-12-24. The primary records for the three codecs were not readable then, and the evidence for them is secondary |

Offering the copy-only routes is an [accepted risk and not a legal clearance](../architecture/decisions/media-engine.md#copy-only-routes-2026-11-18). The sources and dates are in the [media engine decision](../architecture/decisions/media-engine.md#recheck-dates).

### Limits of every video route

- One video stream and one audio stream are copied packet for packet: the first of each, or the ones that `--video-stream` and `--audio-stream` name.
- The first timed text stream (`tx3g`) is copied as well when the target is MP4, MOV, 3GP, 3G2 or M4V. Every other stream is left out and listed in a note, which `--fail-on-loss` refuses.
- The target must carry the codec of each copied stream. Otherwise the conversion is refused before anything is written; see [Codecs each video target carries](#codecs-each-video-target-carries).
- Rotation, color and HDR data, chapters and tags are carried when the target holds them. [Streams and what is preserved](formats/video.md#streams-and-what-is-preserved) lists the properties, and the tags about place and camera that `--strip-metadata` leaves out.
- A file without a video stream is refused. A file without an audio stream converts.
- The content of the file decides how it is read, not its extension. When the two differ, a `videoBrandFound` note names the container found. In the MP4 family, the `ftyp` brand decides.
- A file protected with FairPlay (`drms` or `drmi` sample entries, or a `sinf` naming the `itun` scheme) is refused by name (`video-protected`) and never decrypted.

The limits on duration, picture size, packets and memory are in [Limits and refusals](formats/video.md#limits-and-refusals).

### Codecs each video target carries

| Target | Video | Audio |
|---|---|---|
| MP4, M4V | H.264, HEVC, MPEG-2 video, MPEG-4 Visual, H.263, VP9, AV1 | AAC, MP3, Opus, FLAC, ALAC, AMR-NB, AMR-WB, MP2, AC-3, E-AC-3 |
| MOV | H.264, HEVC, MPEG-4 Visual, H.263 | AAC, MP3, ALAC, AMR-NB, AMR-WB |
| MKV | H.264, HEVC, MPEG-2 video, MPEG-4 Visual, VP8, VP9, AV1 | AAC, MP3, Opus, Vorbis, FLAC, ALAC, MP2, AC-3, E-AC-3 |
| WebM | VP8, VP9, AV1 | Opus, Vorbis |
| 3GP, 3G2 | H.264, MPEG-4 Visual, H.263 | AAC, AMR-NB, AMR-WB |

Any other codec is refused before anything is written, with the refusal `video-codec-not-carried`. The message names the target and the codec, for example:

- `Cannot write 'OUT': 3GP cannot carry HEVC streams, and Iqleb copies packets without re-encoding them. Choose a container that carries HEVC.`
- `Cannot write 'OUT': MKV cannot carry H.263 streams, and Iqleb copies packets without re-encoding them. Choose a container that carries H.263.`

Some routes connect two containers that share no codec. They exist so that the refusal names the codec.

### What each video target changes

The packets stay the same. The container data around them follows the target:

| Target | Brand | Movie header, edit lists and start times |
|---|---|---|
| MP4 | `isom` | Edit lists from the MP4 family are copied as they are. The movie header is at the front of the file |
| MOV | `qt  ` | As for MP4 |
| M4V | `M4V ` | As for MP4; the codec rules are those of MP4 |
| 3GP | `3gp6` with H.264, `3gp5` with AMR-WB and otherwise `3gp4` | As for MP4 |
| 3G2 | `3g2a` | As for MP4 |
| MKV, WebM | None | An edit list becomes a time shift. When the shift would start a stream before zero (AAC priming), every stream starts later by the same amount. An edit list with more than one segment after any leading empty ones, or with a rate other than 1, is refused |

See [Containers: readers and writers](formats/video.md#containers-readers-and-writers).

### Limits of MKV and WebM input

These limits add to the [limits of every video route](#limits-of-every-video-route).

- Matroska stores presentation times only. For a target of the MP4 family, Iqleb derives the decode times from them: the next presentation time in sorted order, moved earlier by the largest reorder delay of the stream. It adds an edit list for a late start or an Opus pre-skip.
- For an MKV or WebM target, blocks are copied with their timestamps.
- Subtitle and attachment streams and further video and audio streams are left out with a note.
- A track with encryption, or with content compression other than header stripping, is refused as an unknown codec.
- A browser recording with clusters of unknown size is read.

### Limits of MPEG-TS and MPEG-PS input

These limits add to the [limits of every video route](#limits-of-every-video-route). Both are read only: there is no output to a transport or program stream, and no route to WebM, which carries none of their codecs.

| Subject | Behavior |
|---|---|
| Streams | The first video and the first audio stream, unless `--video-stream` and `--audio-stream` name others. Only the first program of a transport stream is read |
| Codecs read | H.264, HEVC and MPEG-2 video; AAC, AC-3, E-AC-3, MP2 and MP3 audio |
| Codecs named, and refused when the stream to copy holds them | In a transport stream: DTS, LPCM, TrueHD, VC-1, MPEG-4 Visual and MPEG-1 video. In a program stream: DTS, LPCM and MPEG-1 video (VCD and early `.mpg` files) |
| Framing | H.264 and HEVC change from start codes to length prefixes, and their parameter sets move into the decoder configuration. ADTS and LATM AAC lose their headers. Every other stream is unchanged |
| Timestamps | Unwrapped across the 33-bit rollover and started at zero. The offset between audio and video is kept |
| Damage | Lost packets, damaged packets, timestamp resets and frames before the first keyframe are counted in a `videoStreamDamage` note. `--fail-on-loss` refuses the conversion at the end, because the counts are known only then |
| Scrambled streams | Refused as `video-protected`. A DVD file with scrambled packets is encrypted with CSS; Iqleb never decrypts or circumvents it |
| Transport stream without a program table, program stream without packets | Refused as `video-no-program` |

In a program stream, streams are found as their first packet appears. AC-3 in private stream 1 of a DVD is read, and DVD subpictures are left out and counted. Pictures without a timestamp (DVD B pictures) get theirs from the temporal reference.

See [MPEG transport and program streams](formats/video.md#mpeg-transport-and-program-streams).

### mp4-to-mov

MP4 to MOV. MOV carries only H.264, HEVC, MPEG-4 Visual, H.263, AAC, MP3, ALAC, AMR-NB and AMR-WB, so an MP4 with VP9, AV1, Opus, FLAC, MPEG-2 video, MP2, AC-3 or E-AC-3 is refused before anything is written. Edit lists are copied as they are. See [Limits of every video route](#limits-of-every-video-route).

### mp4-to-mkv

MP4 to MKV. MKV carries every codec that Iqleb reads from an MP4 except H.263, AMR-NB and AMR-WB, which are refused before anything is written. The edit list becomes a time shift, and an edit list with more than one segment after any leading empty ones is refused. Timed text is left out with a note. See [What each video target changes](#what-each-video-target-changes) and [Limits of every video route](#limits-of-every-video-route).

### mp4-to-webm

MP4 to WebM. WebM carries only VP8, VP9, AV1, Opus and Vorbis, so the usual H.264 and AAC file of a phone or camera is refused before anything is written. For a file that converts, the edit list becomes a time shift; an edit list with more than one segment after any leading empty ones is refused. Timed text is left out with a note. See [What each video target changes](#what-each-video-target-changes) and [Limits of every video route](#limits-of-every-video-route).

### mp4-to-3gp

MP4 to 3GP. 3GP carries only H.264, MPEG-4 Visual, H.263, AAC, AMR-NB and AMR-WB, so an MP4 with HEVC video, for example, is refused before anything is written. The brand depends on the codecs. See [What each video target changes](#what-each-video-target-changes) and [Limits of every video route](#limits-of-every-video-route).

### mp4-to-3g2

MP4 to 3G2. 3G2 carries only H.264, MPEG-4 Visual, H.263, AAC, AMR-NB and AMR-WB, so an MP4 with HEVC video, for example, is refused before anything is written. See [Limits of every video route](#limits-of-every-video-route).

### mp4-to-m4v

MP4 to M4V. The codec rules are those of MP4, and the packets and every other property are copied; the output has the `M4V ` brand. See [Limits of every video route](#limits-of-every-video-route).

### mov-to-mp4

MOV to MP4. The output keeps `hvc1` or `hev1`, the rotation, the color and the edit lists. QuickTime chapter text tracks are left out as text streams; Nero chapters are carried. A codec that MP4 does not carry, such as ProRes, is refused. See [Limits of every video route](#limits-of-every-video-route).

### mov-to-mkv

MOV to MKV. The rotation becomes a Matroska Projection roll, and the edit list becomes a time shift. H.263 video and AMR audio are refused before anything is written, and so is an edit list with more than one segment after any leading empty ones. Timed text is left out with a note. See [What each video target changes](#what-each-video-target-changes) and [Limits of every video route](#limits-of-every-video-route).

### mov-to-webm

MOV to WebM. None of the codecs that the MOV format carries fits WebM, which holds only VP8, VP9, AV1, Opus and Vorbis, so the usual MOV file is refused before anything is written. The route exists so that the refusal names the codec. See [Codecs each video target carries](#codecs-each-video-target-carries).

### mov-to-3gp

MOV to 3GP. 3GP carries only H.264, MPEG-4 Visual, H.263, AAC, AMR-NB and AMR-WB, so a MOV with HEVC video, for example, is refused before anything is written. The brand depends on the codecs. See [What each video target changes](#what-each-video-target-changes) and [Limits of every video route](#limits-of-every-video-route).

### mov-to-3g2

MOV to 3G2. 3G2 carries only H.264, MPEG-4 Visual, H.263, AAC, AMR-NB and AMR-WB, so a MOV with HEVC video, for example, is refused before anything is written. See [Limits of every video route](#limits-of-every-video-route).

### mov-to-m4v

MOV to M4V. The codec rules are those of MP4, and the packets and every other property are copied as for MP4, including `hvc1` or `hev1`, the rotation, the color and the edit lists. QuickTime chapter text tracks are left out; Nero chapters are carried. The output has the `M4V ` brand. See [Limits of every video route](#limits-of-every-video-route).

### mkv-to-mp4

MKV to MP4. Vorbis and VP8 are refused, because MP4 has no carriage for them. Subtitles are left out with a note. Decode times are derived from the presentation times. VP9 gets a `vpcC` built from the header of its first keyframe. See [Limits of MKV and WebM input](#limits-of-mkv-and-webm-input) and [Limits of every video route](#limits-of-every-video-route).

### mkv-to-mov

MKV to MOV. MOV carries only H.264, HEVC, MPEG-4 Visual, H.263, AAC, MP3, ALAC and AMR, so an MKV with VP8, VP9, AV1, Opus, Vorbis, FLAC, AC-3 or E-AC-3, for example, is refused before anything is written. Subtitles are left out with a note. See [Limits of MKV and WebM input](#limits-of-mkv-and-webm-input) and [Limits of every video route](#limits-of-every-video-route).

### mkv-to-webm

MKV to WebM. Blocks are copied with their timestamps. WebM carries only VP8, VP9, AV1, Opus and Vorbis, so an MKV with H.264, HEVC or AAC, for example, is refused before anything is written. Subtitles are left out with a note. See [Limits of MKV and WebM input](#limits-of-mkv-and-webm-input) and [Limits of every video route](#limits-of-every-video-route).

### mkv-to-3gp

MKV to 3GP. 3GP carries only H.264, MPEG-4 Visual, H.263, AAC, AMR-NB and AMR-WB, so an MKV with HEVC video, for example, is refused before anything is written. Subtitles are left out with a note. The brand depends on the codecs. See [What each video target changes](#what-each-video-target-changes), [Limits of MKV and WebM input](#limits-of-mkv-and-webm-input) and [Limits of every video route](#limits-of-every-video-route).

### mkv-to-3g2

MKV to 3G2. 3G2 carries only H.264, MPEG-4 Visual, H.263, AAC, AMR-NB and AMR-WB, so an MKV with HEVC video, for example, is refused before anything is written. Subtitles are left out with a note. See [Limits of MKV and WebM input](#limits-of-mkv-and-webm-input) and [Limits of every video route](#limits-of-every-video-route).

### mkv-to-m4v

MKV to M4V. The codec rules are those of MP4, so Vorbis and VP8 are refused, and the packets and every other property are copied as for MP4. Subtitles are left out with a note. Decode times are derived from the presentation times, and VP9 gets a `vpcC` built from the header of its first keyframe. The output has the `M4V ` brand. See [Limits of MKV and WebM input](#limits-of-mkv-and-webm-input) and [Limits of every video route](#limits-of-every-video-route).

### webm-to-mp4

WebM to MP4. VP9 and AV1 with Opus convert; Vorbis and VP8 are refused, because MP4 has no carriage for them. VP9 gets a `vpcC` built from the header of its first keyframe. A browser recording with clusters of unknown size is read. See [Limits of MKV and WebM input](#limits-of-mkv-and-webm-input) and [Limits of every video route](#limits-of-every-video-route).

### webm-to-mov

WebM to MOV. Every WebM codec is refused, because MOV carries none of VP8, VP9, AV1, Opus and Vorbis. The route exists so that the refusal names the codec. See [Codecs each video target carries](#codecs-each-video-target-carries).

### webm-to-mkv

WebM to MKV. MKV carries every WebM codec, and blocks are copied with their timestamps. Subtitles are left out with a note. See [Limits of MKV and WebM input](#limits-of-mkv-and-webm-input) and [Limits of every video route](#limits-of-every-video-route).

### webm-to-3gp

WebM to 3GP. Every WebM codec is refused before anything is written, because 3GP carries only H.264, MPEG-4 Visual, H.263, AAC, AMR-NB and AMR-WB. See [Codecs each video target carries](#codecs-each-video-target-carries).

### webm-to-3g2

WebM to 3G2. Every WebM codec is refused before anything is written, because 3G2 carries only H.264, MPEG-4 Visual, H.263, AAC, AMR-NB and AMR-WB. See [Codecs each video target carries](#codecs-each-video-target-carries).

### webm-to-m4v

WebM to M4V. The codec rules are those of MP4, and the packets and every other property are copied as for MP4: VP9 and AV1 with Opus convert, and Vorbis and VP8 are refused. VP9 gets a `vpcC` built from the header of its first keyframe. The output has the `M4V ` brand. See [Limits of MKV and WebM input](#limits-of-mkv-and-webm-input) and [Limits of every video route](#limits-of-every-video-route).

### mpegts-to-mp4

MPEG transport stream to MP4. The input is a `.ts` or `.mts` file, or an `.m2ts` camcorder or Blu-ray file with 192-byte packets. H.264, HEVC and MPEG-2 video with AAC, AC-3, E-AC-3, MP2 and MP3 audio fit MP4. DTS, LPCM, TrueHD, VC-1 and MPEG-4 Visual are named and refused before anything is written, and scrambled streams are refused. See [Limits of MPEG-TS and MPEG-PS input](#limits-of-mpeg-ts-and-mpeg-ps-input).

### mpegts-to-mov

MPEG transport stream (`.ts`, `.mts`, `.m2ts`) to MOV. Only H.264 and HEVC video with AAC or MP3 audio fits, so a transport stream with MPEG-2 video, AC-3, E-AC-3 or MP2 audio is refused before anything is written. Scrambled streams are refused. See [Limits of MPEG-TS and MPEG-PS input](#limits-of-mpeg-ts-and-mpeg-ps-input).

### mpegts-to-mkv

MPEG transport stream (`.ts`, `.mts`, `.m2ts`) to MKV. Every codec that the transport reader hands over fits MKV; `A_AC3`, `A_EAC3` and `A_MPEG/L2` carry AC-3, E-AC-3 and MP2 without a decoder configuration. DTS, LPCM, TrueHD, VC-1 and MPEG-4 Visual are named and refused before anything is written, and scrambled streams are refused. See [Limits of MPEG-TS and MPEG-PS input](#limits-of-mpeg-ts-and-mpeg-ps-input).

### mpegts-to-3gp

MPEG transport stream (`.ts`, `.mts`, `.m2ts`) to 3GP. Only H.264 video with AAC audio fits: HEVC, MPEG-2 video, MP3, MP2, AC-3 and E-AC-3 are refused before anything is written. Scrambled streams are refused. See [Limits of MPEG-TS and MPEG-PS input](#limits-of-mpeg-ts-and-mpeg-ps-input).

### mpegts-to-3g2

MPEG transport stream (`.ts`, `.mts`, `.m2ts`) to 3G2. Only H.264 video with AAC audio fits: HEVC, MPEG-2 video, MP3, MP2, AC-3 and E-AC-3 are refused before anything is written. Scrambled streams are refused. See [Limits of MPEG-TS and MPEG-PS input](#limits-of-mpeg-ts-and-mpeg-ps-input).

### mpegts-to-m4v

MPEG transport stream (`.ts`, `.mts`, `.m2ts`) to M4V. The codec rules are those of MP4: H.264, HEVC and MPEG-2 video with AAC, AC-3, E-AC-3, MP2 and MP3 audio fit. DTS, LPCM, TrueHD, VC-1 and MPEG-4 Visual are named and refused before anything is written, and scrambled streams are refused. The output has the `M4V ` brand. See [Limits of MPEG-TS and MPEG-PS input](#limits-of-mpeg-ts-and-mpeg-ps-input).

### mpegps-to-mp4

MPEG program stream (`.mpg`, `.mpeg`, DVD `.vob`) to MP4. H.264, HEVC and MPEG-2 video with AAC, AC-3, E-AC-3, MP2 and MP3 audio fit MP4. DTS, LPCM and MPEG-1 video (VCD and early `.mpg` files) are named and refused, and a DVD file encrypted with CSS is refused. DVD subpictures are left out and counted. See [Limits of MPEG-TS and MPEG-PS input](#limits-of-mpeg-ts-and-mpeg-ps-input).

### mpegps-to-mov

MPEG program stream (`.mpg`, `.mpeg`, `.vob`) to MOV. Only H.264 and HEVC video with AAC or MP3 audio fits, so a program stream with MPEG-2 video, AC-3, E-AC-3 or MP2 audio is refused before anything is written. A DVD file encrypted with CSS is refused. See [Limits of MPEG-TS and MPEG-PS input](#limits-of-mpeg-ts-and-mpeg-ps-input).

### mpegps-to-mkv

MPEG program stream (`.mpg`, `.mpeg`, `.vob`) to MKV. Every codec that the program reader hands over fits MKV; AC-3, E-AC-3 and MP2 are carried without a decoder configuration. DTS, LPCM and MPEG-1 video are named and refused, and a DVD file encrypted with CSS is refused. DVD subpictures are left out and counted. See [Limits of MPEG-TS and MPEG-PS input](#limits-of-mpeg-ts-and-mpeg-ps-input).

### mpegps-to-3gp

MPEG program stream (`.mpg`, `.mpeg`, `.vob`) to 3GP. Only H.264 video with AAC audio fits: HEVC, MPEG-2 video, MP3, MP2, AC-3 and E-AC-3 are refused before anything is written. A DVD file encrypted with CSS is refused. See [Limits of MPEG-TS and MPEG-PS input](#limits-of-mpeg-ts-and-mpeg-ps-input).

### mpegps-to-3g2

MPEG program stream (`.mpg`, `.mpeg`, `.vob`) to 3G2. Only H.264 video with AAC audio fits: HEVC, MPEG-2 video, MP3, MP2, AC-3 and E-AC-3 are refused before anything is written. A DVD file encrypted with CSS is refused. See [Limits of MPEG-TS and MPEG-PS input](#limits-of-mpeg-ts-and-mpeg-ps-input).

### mpegps-to-m4v

MPEG program stream (`.mpg`, `.mpeg`, `.vob`) to M4V. The codec rules are those of MP4: H.264, HEVC and MPEG-2 video with AAC, AC-3, E-AC-3, MP2 and MP3 audio fit. DTS, LPCM and MPEG-1 video are named and refused, and a DVD file encrypted with CSS is refused. DVD subpictures are left out and counted. The output has the `M4V ` brand. See [Limits of MPEG-TS and MPEG-PS input](#limits-of-mpeg-ts-and-mpeg-ps-input).

### 3gp-to-mp4

3GP to MP4. H.263 and AMR-NB or AMR-WB are carried as the 3GPP file format registers them (`s263`, `samr`, `sawb`), so an old phone clip converts with its packets unchanged. The first timed text stream is copied too. The `ftyp` brand decides what the file is, not the extension. See [Limits of every video route](#limits-of-every-video-route).

### 3gp-to-mov

3GP to MOV. MOV carries H.263 and AMR, so every 3GP codec fits. A timed text stream is written as a `tx3g` track with the `sbtl` handler; it was checked with ffprobe, not in QuickTime. See [Limits of every video route](#limits-of-every-video-route).

### 3gp-to-mkv

3GP to MKV. H.264, MPEG-4 Visual and AAC are copied. H.263 and AMR have no Matroska carriage, so an old phone clip that holds either is refused before anything is written. Timed text is left out with a note, and an edit list with more than one segment after any leading empty ones is refused. See [What each video target changes](#what-each-video-target-changes) and [Limits of every video route](#limits-of-every-video-route).

### 3gp-to-webm

3GP to WebM. Every 3GP codec is refused, because WebM carries none of H.263, MPEG-4 Visual, H.264, AAC and AMR. The route exists so that the refusal names the codec. See [Codecs each video target carries](#codecs-each-video-target-carries).

### 3gp-to-3g2

3GP to 3G2. Both carry the same codecs: H.264, MPEG-4 Visual, H.263, AAC, AMR-NB and AMR-WB. Any other codec in the file, such as HEVC, is refused before anything is written. See [Limits of every video route](#limits-of-every-video-route).

### 3gp-to-m4v

3GP to M4V. The codec rules are those of MP4, so H.263 and AMR are carried, but an Apple player may not play them. The output has the `M4V ` brand. See [Limits of every video route](#limits-of-every-video-route).

### 3g2-to-mp4

3G2 to MP4. H.263 and AMR-NB or AMR-WB are carried as the 3GPP file format registers them (`s263`, `samr`, `sawb`), so an old phone clip converts with its packets unchanged. The 3GPP2 voice codecs EVRC, QCELP and SMV are refused as an unknown codec. The first timed text stream is copied too. The `ftyp` brand decides what the file is, not the extension. See [Limits of every video route](#limits-of-every-video-route).

### 3g2-to-mov

3G2 to MOV. MOV carries H.263 and AMR; the 3GPP2 voice codecs EVRC, QCELP and SMV are refused as an unknown codec. A timed text stream is written as a `tx3g` track with the `sbtl` handler; it was checked with ffprobe, not in QuickTime. See [Limits of every video route](#limits-of-every-video-route).

### 3g2-to-mkv

3G2 to MKV. H.264, MPEG-4 Visual and AAC are copied. H.263 and AMR have no Matroska carriage, so an old phone clip that holds either is refused before anything is written, as is one with EVRC, QCELP or SMV audio. Timed text is left out with a note, and an edit list with more than one segment after any leading empty ones is refused. See [What each video target changes](#what-each-video-target-changes) and [Limits of every video route](#limits-of-every-video-route).

### 3g2-to-webm

3G2 to WebM. Every 3G2 codec is refused, because WebM carries none of H.263, MPEG-4 Visual, H.264, AAC and AMR. The route exists so that the refusal names the codec. See [Codecs each video target carries](#codecs-each-video-target-carries).

### 3g2-to-3gp

3G2 to 3GP. Both carry the same codecs: H.264, MPEG-4 Visual, H.263, AAC, AMR-NB and AMR-WB. Any other codec in the file, such as HEVC, EVRC, QCELP or SMV, is refused before anything is written. The brand depends on the codecs. See [What each video target changes](#what-each-video-target-changes) and [Limits of every video route](#limits-of-every-video-route).

### 3g2-to-m4v

3G2 to M4V. The codec rules are those of MP4, so H.263 and AMR are carried, but an Apple player may not play them. The 3GPP2 voice codecs EVRC, QCELP and SMV are refused as an unknown codec. The output has the `M4V ` brand. See [Limits of every video route](#limits-of-every-video-route).

### m4v-to-mp4

M4V to MP4. A file protected with FairPlay, as an iTunes file can be, is refused by name and never decrypted. An MP4 renamed `.m4v` is read as an MP4, and a `videoBrandFound` note names the container found. See [Limits of every video route](#limits-of-every-video-route).

### m4v-to-mov

M4V to MOV. A file protected with FairPlay is refused by name and never decrypted. MOV carries only H.264, HEVC, MPEG-4 Visual, H.263, AAC, MP3, ALAC and AMR, so an M4V with AC-3 audio, for example, is refused before anything is written. See [Limits of every video route](#limits-of-every-video-route).

### m4v-to-mkv

M4V to MKV. A file protected with FairPlay is refused by name and never decrypted. H.263 and AMR are refused before anything is written, and so is an edit list with more than one segment after any leading empty ones. Timed text is left out with a note. See [What each video target changes](#what-each-video-target-changes) and [Limits of every video route](#limits-of-every-video-route).

### m4v-to-webm

M4V to WebM. WebM carries only VP8, VP9, AV1, Opus and Vorbis, so the usual H.264 and AAC file is refused before anything is written. A file protected with FairPlay is refused by name and never decrypted. For a file that converts, the edit list becomes a time shift. See [What each video target changes](#what-each-video-target-changes) and [Limits of every video route](#limits-of-every-video-route).

### m4v-to-3gp

M4V to 3GP. 3GP carries only H.264, MPEG-4 Visual, H.263, AAC, AMR-NB and AMR-WB, so an M4V with HEVC video, for example, is refused before anything is written. A file protected with FairPlay is refused by name and never decrypted. The brand depends on the codecs. See [What each video target changes](#what-each-video-target-changes) and [Limits of every video route](#limits-of-every-video-route).

### m4v-to-3g2

M4V to 3G2. 3G2 carries only H.264, MPEG-4 Visual, H.263, AAC, AMR-NB and AMR-WB, so an M4V with HEVC video, for example, is refused before anything is written. A file protected with FairPlay is refused by name and never decrypted. See [Limits of every video route](#limits-of-every-video-route).

## Images

These routes read static SVG drawings, Photoshop files and camera RAW files. All three are input only: SVG converts to PNG and PDF, the other two to every image format Iqleb writes and to PDF.

Each input has its own section of shared limits: [SVG limits](#svg-limits), [Photoshop limits](#photoshop-limits) and [camera RAW limits](#camera-raw-limits). On every route, a refusal writes nothing.

The SVG and camera RAW routes also wait for a primary-source check. If a primary source contradicts what is recorded for a route, the route becomes unsupported.

### Beta image entries in file managers

The Linux file managers mark these routes in different ways:

| File manager | SVG | Photoshop and camera RAW |
|---|---|---|
| Thunar | `to PNG (beta)` and `to PDF (beta)` | One `(beta)` entry for each image target, ICO and ICNS included, and for PDF |
| Dolphin | `to PNG (beta)` and `to PDF (beta)` | No route, because no MIME type is registered for these files |
| Nautilus | Scripts keep their names, such as `Convert to PNG`; the notification says `(beta)` | The same |

A Thunar `(beta)` entry covers all beta inputs of its target. `to PNG (beta)` lists SVG, Photoshop, camera RAW and presentation files; `to ICO (beta)` and `to ICNS (beta)` list the Photoshop and camera RAW extensions. In Dolphin, `to PNG (beta)` lists SVG only. Other images have the unmarked entries, such as `to PNG`.

### SVG limits

Iqleb draws an SVG file (`.svg`) once, as a static picture. The full rules, sizes and refusal messages are in [Static SVG](formats/images/decoders-and-beta-formats.md#static-svg-beta).

The SVG routes are beta until the primary-source check, which records what the W3C publishes about its royalty-free commitment for SVG, is done, the test files for the format are complete and the routes meet the [graduation checklist](#graduating-a-route-to-stable). The check is open. The [image codec decision](../architecture/decisions/image-codec-backends.md) gives the background.

Refused:

- Text. Convert it to outlines or paths in the drawing program first. Text support in the renderer needs two libraries that have had no release in over five years. It is reconsidered when a release of the renderer drops them or a user asks for SVG text.
- Any reference outside the file.
- A picture, unless it is embedded once as a PNG, JPEG, GIF or WebP data URI within the [picture limits](formats/images/decoders-and-beta-formats.md#static-svg-beta). Linked, nested SVG, animated and repeated pictures are refused.
- A file with a `<!DOCTYPE>`, which some editors write. Remove the block.

Left out with a note: scripts, event handlers, animation and `foreignObject` content. The `svgFeaturesIgnored` note names them, and `--fail-on-loss` refuses the conversion.

Size: the picture has the SVG's own size at 96 dpi. `--svg-size` draws it at a scale or at a target width or height, and the output records `96 × scale` dpi. There is no other resolution setting.

Tested on Linux only.

### svg-to-png

SVG to PNG. The [SVG limits](#svg-limits) apply: a drawing that contains text, a linked picture or a `<!DOCTYPE>` is refused, and scripts and animation are left out with a loss note. Use `--svg-size` for a larger or smaller picture than the SVG's own size.

### svg-to-pdf

SVG to a one-page PDF. The [SVG limits](#svg-limits) apply: a drawing that contains text, a linked picture or a `<!DOCTYPE>` is refused, and scripts and animation are left out with a loss note.

`--svg-pdf` chooses how the drawing is written:

| Value | Result |
|---|---|
| `vector` (default) | PDF paths, gradients and clips that stay sharp when enlarged. What PDF cannot draw exactly, such as filters, masks and patterns, is placed as a picture in the same spot, with an `svgRasterisedInPlace` note that is not a loss |
| `image` | The rendered pixels. The PDF is raster, not vector |

- A file that needs too many pictures or objects for the `vector` route falls back to one picture.
- The report names the result `vector-pages`, `image-pages` or `vector-and-image-pages`. It never calls the raster route vector.
- The `vector` route is checked against Chromium in pdfium and poppler only.
- Page geometry, `--page-size` and `--margin` follow [Images to PDF](formats/images/decoders-and-beta-formats.md#images-to-pdf).

### Photoshop limits

Iqleb reads the flattened composite of a Photoshop file (`.psd` or `.psb`): the finished picture that Photoshop stores beside the layers when Maximize Compatibility is on. The full rules are in [Photoshop composite](formats/images/decoders-and-beta-formats.md#photoshop-composite-beta).

The Photoshop routes are beta until they meet the [graduation checklist](#graduating-a-route-to-stable) with files saved by Photoshop and Affinity.

Refused:

- A file without a stored composite. Iqleb never flattens layers. Save the file again in Photoshop with Maximize Compatibility on.
- Lab, duotone, multichannel, bitmap and 32-bit files.

Changed or left out:

- CMYK is converted to RGB with a fixed formula and without its profile. The `colorModeConverted` note reports it, and `--fail-on-loss` refuses the conversion.
- Extra channels other than the merged transparency are dropped without a note.
- The resolution is not carried.
- EXIF data, such as the camera, the date and the place, is not carried. A `cameraDataNotCarried` note, which is not a loss, reports it.

Every image output is written by the encoder that all other images use, so the [limits of the output format](formats/images/encoding-and-color.md#conversions-without---lossless) apply too.

Not tested: files saved by Photoshop and Affinity. Tested on Linux only. The test files come from ImageMagick and GIMP.

### psd-to-png

Photoshop (`.psd`, `.psb`) to PNG. The [Photoshop limits](#photoshop-limits) apply: a file without a stored composite and a Lab, duotone, multichannel, bitmap or 32-bit file are refused, and CMYK becomes RGB with a loss note.

### psd-to-jpg

Photoshop (`.psd`, `.psb`) to JPEG. The [Photoshop limits](#photoshop-limits) apply: a file without a stored composite and a Lab, duotone, multichannel, bitmap or 32-bit file are refused, and CMYK becomes RGB with a loss note. JPEG has no transparency, so transparent areas are [flattened onto white](formats/images/encoding-and-color.md#transparency-in-jpeg-output) with a note. The output has 8 bits per channel.

### psd-to-bmp

Photoshop (`.psd`, `.psb`) to BMP. The [Photoshop limits](#photoshop-limits) apply: a file without a stored composite and a Lab, duotone, multichannel, bitmap or 32-bit file are refused, and CMYK becomes RGB with a loss note. The output has 8 bits per channel and no color profile; a dropped profile is noted.

### psd-to-tiff

Photoshop (`.psd`, `.psb`) to TIFF. The [Photoshop limits](#photoshop-limits) apply: a file without a stored composite and a Lab, duotone, multichannel, bitmap or 32-bit file are refused, and CMYK becomes RGB with a loss note.

### psd-to-webp

Photoshop (`.psd`, `.psb`) to WebP. The [Photoshop limits](#photoshop-limits) apply: a file without a stored composite and a Lab, duotone, multichannel, bitmap or 32-bit file are refused, and CMYK becomes RGB with a loss note. The output has 8 bits per channel.

### psd-to-gif

Photoshop (`.psd`, `.psb`) to GIF. The [Photoshop limits](#photoshop-limits) apply: a file without a stored composite and a Lab, duotone, multichannel, bitmap or 32-bit file are refused, and CMYK becomes RGB with a loss note. The output has [at most 256 colors](formats/images/encoding-and-color.md#quantization-in-gif-output), [no partial transparency](formats/images/encoding-and-color.md#transparency-in-gif-output) and no color profile; a dropped profile is noted.

### psd-to-tga

Photoshop (`.psd`, `.psb`) to TGA. The [Photoshop limits](#photoshop-limits) apply: a file without a stored composite and a Lab, duotone, multichannel, bitmap or 32-bit file are refused, and CMYK becomes RGB with a loss note. The output has 8 bits per channel and no color profile; a dropped profile is noted.

### psd-to-pnm

Photoshop (`.psd`, `.psb`) to PNM. The [Photoshop limits](#photoshop-limits) apply: a file without a stored composite and a Lab, duotone, multichannel, bitmap or 32-bit file are refused, and CMYK becomes RGB with a loss note. The output has no color profile; a dropped profile is noted.

### psd-to-qoi

Photoshop (`.psd`, `.psb`) to QOI. The [Photoshop limits](#photoshop-limits) apply: a file without a stored composite and a Lab, duotone, multichannel, bitmap or 32-bit file are refused, and CMYK becomes RGB with a loss note. The output has 8 bits per channel and no color profile; a dropped profile is noted.

### psd-to-ico

Photoshop (`.psd`, `.psb`) to ICO. The composite must be at most 256 px wide and 256 px tall. Any other size is refused with the list of allowed sizes, because Iqleb does not resize; see [ICO and ICNS](formats/images/encoding-and-color.md#ico-and-icns).

The [Photoshop limits](#photoshop-limits) apply: a file without a stored composite and a Lab, duotone, multichannel, bitmap or 32-bit file are refused, and CMYK becomes RGB with a loss note. The output has no color profile; a dropped profile is noted.

### psd-to-icns

Photoshop (`.psd`, `.psb`) to ICNS. The composite must be square and exactly 16, 32, 64, 128, 256, 512 or 1024 px. Any other size is refused with the list of allowed sizes, because Iqleb does not resize; see [ICO and ICNS](formats/images/encoding-and-color.md#ico-and-icns).

The [Photoshop limits](#photoshop-limits) apply: a file without a stored composite and a Lab, duotone, multichannel, bitmap or 32-bit file are refused, and CMYK becomes RGB with a loss note. The output has no color profile; a dropped profile is noted.

### psd-to-pdf

Photoshop (`.psd`, `.psb`) to PDF. The composite is placed on a PDF page like any other picture. Page geometry, `--page-size` and `--margin` follow [Images to PDF](formats/images/decoders-and-beta-formats.md#images-to-pdf). The [Photoshop limits](#photoshop-limits) apply: a file without a stored composite and a Lab, duotone, multichannel, bitmap or 32-bit file are refused, and CMYK becomes RGB with a loss note.

### Camera RAW limits

Iqleb reads the largest JPEG preview that the camera stored in a RAW file (`.dng`, `.cr2`, `.cr3`, `.nef`, `.nrw`, `.pef` or `.srw`). It never reads the sensor data: there is no demosaic, white balance, color matrix or tone step. The full rules and refusal messages are in [Camera RAW preview](formats/images/decoders-and-beta-formats.md#camera-raw-preview-beta), and the [decision record](../architecture/decisions/camera-raw-embedded-preview.md) holds the measurements.

The camera RAW routes are beta until the primary-source check, which records what Adobe publishes about its DNG license and what the camera vendors publish about their patents, is done and the routes meet the [graduation checklist](#graduating-a-route-to-stable). The check is open.

Refused, with the camera model and the advice `export a JPEG or TIFF from your RAW tool`:

- A file whose preview does not cover the picture the camera recorded. Each side must be at least 95% of it.
- A file with no JPEG preview.
- A file that does not record its picture size, because a full-size preview cannot be told from a thumbnail.
- Nikon High Efficiency NEF.

Notes on the output:

- Every conversion carries a `rawPreviewOnly` note. It is a loss, so `--fail-on-loss` refuses every camera RAW conversion.
- A preview that declares a color space other than sRGB but has no profile is carried unchanged, with a `rawPreviewColourUntagged` loss note.
- EXIF data, such as the camera, the date and the place, is not carried. A `cameraDataNotCarried` note, which is not a loss, reports it.

Every image output is written by the encoder that all other images use, so the [limits of the output format](formats/images/encoding-and-color.md#conversions-without---lossless) apply too.

How likely a file is to convert depends on its container. Of the measured camera models that store a preview, this share stores it at full size:

| Container | Models with a full-size preview |
|---|---|
| NRW, PEF, SRW, CR3 | 100% |
| NEF | 96% |
| CR2 | 64% |
| DNG | 57% |

Sony ARW, Panasonic RW2 and Fujifilm RAF are not accepted, because at most 16% of their measured models with a preview store it at full size. They stay out until a new measurement shows a full-size preview in the majority of the models that store one.

Not tested: the desktop app and the file-manager menus. Tested on Linux only. The pinned test files come from the raw.pixls.us archive and are listed there as CC0. The measurement also read files listed as CC BY-NC-SA 4.0.

### raw-to-png

Camera RAW (`.dng`, `.cr2`, `.cr3`, `.nef`, `.nrw`, `.pef`, `.srw`) to PNG. The [camera RAW limits](#camera-raw-limits) apply: a file whose preview is missing or smaller than the picture is refused, as is a Nikon High Efficiency NEF, and every conversion carries a loss note that `--fail-on-loss` refuses.

### raw-to-jpg

Camera RAW (`.dng`, `.cr2`, `.cr3`, `.nef`, `.nrw`, `.pef`, `.srw`) to JPEG. The [camera RAW limits](#camera-raw-limits) apply: a file whose preview is missing or smaller than the picture is refused, as is a Nikon High Efficiency NEF, and every conversion carries a loss note that `--fail-on-loss` refuses.

### raw-to-bmp

Camera RAW (`.dng`, `.cr2`, `.cr3`, `.nef`, `.nrw`, `.pef`, `.srw`) to BMP. The [camera RAW limits](#camera-raw-limits) apply: a file whose preview is missing or smaller than the picture is refused, as is a Nikon High Efficiency NEF, and every conversion carries a loss note that `--fail-on-loss` refuses. The output has no color profile; a dropped profile is noted.

### raw-to-tiff

Camera RAW (`.dng`, `.cr2`, `.cr3`, `.nef`, `.nrw`, `.pef`, `.srw`) to TIFF. The [camera RAW limits](#camera-raw-limits) apply: a file whose preview is missing or smaller than the picture is refused, as is a Nikon High Efficiency NEF, and every conversion carries a loss note that `--fail-on-loss` refuses.

### raw-to-webp

Camera RAW (`.dng`, `.cr2`, `.cr3`, `.nef`, `.nrw`, `.pef`, `.srw`) to WebP. The [camera RAW limits](#camera-raw-limits) apply: a file whose preview is missing or smaller than the picture is refused, as is a Nikon High Efficiency NEF, and every conversion carries a loss note that `--fail-on-loss` refuses.

### raw-to-gif

Camera RAW (`.dng`, `.cr2`, `.cr3`, `.nef`, `.nrw`, `.pef`, `.srw`) to GIF. The [camera RAW limits](#camera-raw-limits) apply: a file whose preview is missing or smaller than the picture is refused, as is a Nikon High Efficiency NEF, and every conversion carries a loss note that `--fail-on-loss` refuses. The output has [at most 256 colors](formats/images/encoding-and-color.md#quantization-in-gif-output) and no color profile; a dropped profile is noted.

### raw-to-tga

Camera RAW (`.dng`, `.cr2`, `.cr3`, `.nef`, `.nrw`, `.pef`, `.srw`) to TGA. The [camera RAW limits](#camera-raw-limits) apply: a file whose preview is missing or smaller than the picture is refused, as is a Nikon High Efficiency NEF, and every conversion carries a loss note that `--fail-on-loss` refuses. The output has no color profile; a dropped profile is noted.

### raw-to-pnm

Camera RAW (`.dng`, `.cr2`, `.cr3`, `.nef`, `.nrw`, `.pef`, `.srw`) to PNM. The [camera RAW limits](#camera-raw-limits) apply: a file whose preview is missing or smaller than the picture is refused, as is a Nikon High Efficiency NEF, and every conversion carries a loss note that `--fail-on-loss` refuses. The output has no color profile; a dropped profile is noted.

### raw-to-qoi

Camera RAW (`.dng`, `.cr2`, `.cr3`, `.nef`, `.nrw`, `.pef`, `.srw`) to QOI. The [camera RAW limits](#camera-raw-limits) apply: a file whose preview is missing or smaller than the picture is refused, as is a Nikon High Efficiency NEF, and every conversion carries a loss note that `--fail-on-loss` refuses. The output has no color profile; a dropped profile is noted.

### raw-to-ico

Camera RAW (`.dng`, `.cr2`, `.cr3`, `.nef`, `.nrw`, `.pef`, `.srw`) to ICO. The preview must be at most 256 px wide and 256 px tall. A camera preview almost never is, so expect a refusal. Any other size is refused with the list of allowed sizes, because Iqleb does not resize; see [ICO and ICNS](formats/images/encoding-and-color.md#ico-and-icns).

The [camera RAW limits](#camera-raw-limits) apply: a file whose preview is missing or smaller than the picture is refused, as is a Nikon High Efficiency NEF, and every conversion carries a loss note that `--fail-on-loss` refuses. The output has no color profile; a dropped profile is noted.

### raw-to-icns

Camera RAW (`.dng`, `.cr2`, `.cr3`, `.nef`, `.nrw`, `.pef`, `.srw`) to ICNS. The preview must be square and exactly 16, 32, 64, 128, 256, 512 or 1024 px. A camera preview almost never is, so expect a refusal. Any other size is refused with the list of allowed sizes, because Iqleb does not resize; see [ICO and ICNS](formats/images/encoding-and-color.md#ico-and-icns).

The [camera RAW limits](#camera-raw-limits) apply: a file whose preview is missing or smaller than the picture is refused, as is a Nikon High Efficiency NEF, and every conversion carries a loss note that `--fail-on-loss` refuses. The output has no color profile; a dropped profile is noted.

### raw-to-pdf

Camera RAW (`.dng`, `.cr2`, `.cr3`, `.nef`, `.nrw`, `.pef`, `.srw`) to PDF. The preview is placed on a PDF page as decoded pixels, and its notes are carried onto the PDF. Page geometry, `--page-size` and `--margin` follow [Images to PDF](formats/images/decoders-and-beta-formats.md#images-to-pdf). The [camera RAW limits](#camera-raw-limits) apply: a file whose preview is missing or smaller than the picture is refused, as is a Nikon High Efficiency NEF, and every conversion carries a loss note that `--fail-on-loss` refuses.

## SAS transport files

These routes read SAS transport files (`.xpt`, version 5) and write every tabular output. Output to Markdown has its own entry, [xpt-to-markdown](#xpt-to-markdown).

The routes are beta until the primary-source check, which records what SAS publishes about the format and its use, is done and the route meets the [graduation checklist](#graduating-a-route-to-stable). The check is open: no patent or usage statement for the format is confirmed from a primary source. The record layout was checked against SAS's technical note TS-140 on 2026-10-27. If a primary source contradicts the implementation, the routes are fixed first or become unsupported.

### Limits of every SAS transport route

The routes convert normally within these limits. [SAS transport files](formats/tabular/stata-sas.md#sas-transport-files-xpt) describes the type mapping and every limit and refusal.

| Subject | Limit |
|---|---|
| Versions | Only transport version 5 is read. Version 8 (`LIBV8`), `PROC CPORT` and VAX/VMS files are refused by name, and `.sas7bdat` files are not read |
| Text | Without `--input-encoding`, a byte outside ASCII is refused. The option names the encoding of the whole file, except member names, which must be ASCII |
| Members | The first member is converted. A file with other members gives the `sheetChosen` note, which `--fail-on-loss` refuses. Choose with `--table` |
| Missing values | They are read as null, and the conversion reports how many cells of each kind it read |
| Labels | Parquet and Arrow IPC outputs keep variable labels as column metadata. Every other output leaves them out with the `labelsLeftOut` note, which `--fail-on-loss` refuses |
| Size | At most 9,999 variables in a member, 16 MiB in an observation and 10,000 members in a file |

The full list of refusals and limits is in [SAS refusals and limits](formats/tabular/stata-sas.md#sas-refusals-and-limits).

### xpt-to-parquet

SAS transport (`.xpt`, version 5) to Parquet. Variable labels are kept as column metadata. Text outside ASCII is refused without `--input-encoding`, and version 8 and `PROC CPORT` files are always refused. See the [limits of every SAS transport route](#limits-of-every-sas-transport-route).

### xpt-to-arrow

SAS transport (`.xpt`, version 5) to Arrow IPC. Variable labels are kept as column metadata. Text outside ASCII is refused without `--input-encoding`, and version 8 and `PROC CPORT` files are always refused. See the [limits of every SAS transport route](#limits-of-every-sas-transport-route).

### xpt-to-csv

SAS transport (`.xpt`, version 5) to CSV. Variable labels are left out with a `labelsLeftOut` note, which is a loss. Text outside ASCII is refused without `--input-encoding`, and version 8 and `PROC CPORT` files are always refused. See the [limits of every SAS transport route](#limits-of-every-sas-transport-route).

### xpt-to-tsv

SAS transport (`.xpt`, version 5) to TSV. Variable labels are left out with a `labelsLeftOut` note, which is a loss. Text outside ASCII is refused without `--input-encoding`, and version 8 and `PROC CPORT` files are always refused. See the [limits of every SAS transport route](#limits-of-every-sas-transport-route).

### xpt-to-psv

SAS transport (`.xpt`, version 5) to PSV. Variable labels are left out with a `labelsLeftOut` note, which is a loss. Text outside ASCII is refused without `--input-encoding`, and version 8 and `PROC CPORT` files are always refused. See the [limits of every SAS transport route](#limits-of-every-sas-transport-route).

### xpt-to-delimited-text

SAS transport (`.xpt`, version 5) to delimited text. Variable labels are left out with a `labelsLeftOut` note, which is a loss. Text outside ASCII is refused without `--input-encoding`, and version 8 and `PROC CPORT` files are always refused. See the [limits of every SAS transport route](#limits-of-every-sas-transport-route).

### xpt-to-json

SAS transport (`.xpt`, version 5) to JSON. Variable labels are left out with a `labelsLeftOut` note, which is a loss. Text outside ASCII is refused without `--input-encoding`, and version 8 and `PROC CPORT` files are always refused. See the [limits of every SAS transport route](#limits-of-every-sas-transport-route).

### xpt-to-jsonl

SAS transport (`.xpt`, version 5) to JSONL. Variable labels are left out with a `labelsLeftOut` note, which is a loss. Text outside ASCII is refused without `--input-encoding`, and version 8 and `PROC CPORT` files are always refused. See the [limits of every SAS transport route](#limits-of-every-sas-transport-route).

### xpt-to-msgpack

SAS transport (`.xpt`, version 5) to MessagePack. Variable labels are left out with a `labelsLeftOut` note, which is a loss. Text outside ASCII is refused without `--input-encoding`, and version 8 and `PROC CPORT` files are always refused. See the [limits of every SAS transport route](#limits-of-every-sas-transport-route).

### xpt-to-bson

SAS transport (`.xpt`, version 5) to BSON. Variable labels are left out with a `labelsLeftOut` note, which is a loss. Text outside ASCII is refused without `--input-encoding`, and version 8 and `PROC CPORT` files are always refused. See the [limits of every SAS transport route](#limits-of-every-sas-transport-route).

### xpt-to-cbor

SAS transport (`.xpt`, version 5) to CBOR. Variable labels are left out with a `labelsLeftOut` note, which is a loss. Text outside ASCII is refused without `--input-encoding`, and version 8 and `PROC CPORT` files are always refused. See the [limits of every SAS transport route](#limits-of-every-sas-transport-route).

### xpt-to-xlsx

SAS transport (`.xpt`, version 5) to XLSX. Variable labels are left out with a `labelsLeftOut` note, which is a loss. Text outside ASCII is refused without `--input-encoding`, and version 8 and `PROC CPORT` files are always refused. See the [limits of every SAS transport route](#limits-of-every-sas-transport-route).

### xpt-to-ods

SAS transport (`.xpt`, version 5) to ODS. Variable labels are left out with a `labelsLeftOut` note, which is a loss. Text outside ASCII is refused without `--input-encoding`, and version 8 and `PROC CPORT` files are always refused. See the [limits of every SAS transport route](#limits-of-every-sas-transport-route).

## Geodata

These routes read GeoJSON, GPX, KML, KMZ, Shapefile and GeoPackage files. They write every tabular output, one row per feature with the geometry as text, and GeoJSON, GPX, KML and KMZ. Output to Markdown has its own entries, such as [geojson-to-markdown](#geojson-to-markdown). Iqleb writes no Shapefile or GeoPackage files, and no such output is planned.

A route is beta until files saved by real devices and applications replace the fixtures of its format and have been exercised (for Shapefile and GeoPackage, files saved by real applications), and the route meets the [graduation checklist](#graduating-a-route-to-stable). The primary-source check of the formats is recorded: on 2026-10-27 for GeoJSON, GPX, KML and KMZ, and on 2026-10-30 for Shapefile and GeoPackage. A format whose source contradicts the recorded statement becomes unsupported. The [geodata model decision](../architecture/decisions/geodata-model.md) records the design.

### Limits of every geodata route

The routes convert normally within these limits. [Geodata](formats/tabular/geodata.md) describes each format in full.

| Subject | Limit |
|---|---|
| Geometry | The first column is `geometry`, text in WKT. Nothing is reprojected, simplified, repaired or fetched. An attribute named `geometry` is refused, except a GeoJSON property that is `null` in every feature |
| Coordinate system, tabular outputs | Parquet and Arrow IPC keep it as column metadata. The other outputs have no place for it, so the `geodataReport` note names it |
| Coordinate system, GeoJSON, GPX, KML and KMZ outputs | Only WGS 84 longitude and latitude is accepted. Any other system is refused, and the message names it |
| Coordinate system that a GeoJSON input declares | Only CRS84, which is WGS 84 with the longitude first, is accepted in a `crs` member. Any other name is refused, `EPSG:4326` included, because its axis order is ambiguous |
| Geometry types in GPX output | Points, lines and multi-part lines. Polygon, MultiPoint, MultiPolygon and collection geometries are refused, and rows without a geometry are dropped and counted |
| Content without a place in the table or the output | The `geodataDropped` note counts it, and `--fail-on-loss` refuses it |
| Several tables in a GPX or GeoPackage file | Without `--table`, only the first is converted. The `sheetChosen` note says how many others were not, and `--fail-on-loss` refuses it. For this note, `tracks` and `track_points` of a GPX file count as one table |
| GPX tracks | Without `--table`, a file whose first kind is tracks gives one row per track. The times and other values of its points are dropped and counted. `--table track_points` gives each point a row |
| XLSX and ODS outputs | A cell longer than [32,767 characters](formats/tabular/spreadsheet-output.md#cell-length-limit) is refused, and the geometry of a long line or a detailed polygon can be longer |
| Memory for GeoJSON, GPX, KML and KMZ inputs | 32 times the size of the document must fit the [memory share](formats/tabular/parquet-arrow.md#conversion-memory) of the conversion |
| Vertices | At most 100,000,000 in a file |

The limits and refusals of each input format are in these sections:

- GeoJSON, GPX, KML and KMZ: [Geodata files](formats/tabular/geodata.md#geodata-files-geojson-gpx-kml-kmz) and [Geodata refusals and limits](formats/tabular/geodata.md#geodata-refusals-and-limits)
- Shapefile: [Shapefile bundles](formats/tabular/geodata.md#shapefile-bundles-shp)
- GeoPackage: [GeoPackage](formats/tabular/geodata.md#geopackage-gpkg)
- Losses: [What is counted as dropped](formats/tabular/geodata.md#what-is-counted-as-dropped)

### geojson-to-parquet

GeoJSON (`.geojson`) to Parquet. The `geometry` column keeps its coordinate system as metadata. GeoJSON in a `.json` file is read the same way. A file that declares a coordinate system other than CRS84 is refused. See the [limits of every geodata route](#limits-of-every-geodata-route).

### geojson-to-arrow

GeoJSON (`.geojson`) to Arrow IPC. The `geometry` column keeps its coordinate system as metadata. GeoJSON in a `.json` file is read the same way. A file that declares a coordinate system other than CRS84 is refused. See the [limits of every geodata route](#limits-of-every-geodata-route).

### geojson-to-csv

GeoJSON (`.geojson`) to CSV. The coordinate system is named only in the `geodataReport` note. GeoJSON in a `.json` file is read the same way. A file that declares a coordinate system other than CRS84 is refused. See the [limits of every geodata route](#limits-of-every-geodata-route).

### geojson-to-tsv

GeoJSON (`.geojson`) to TSV. The coordinate system is named only in the `geodataReport` note. GeoJSON in a `.json` file is read the same way. A file that declares a coordinate system other than CRS84 is refused. See the [limits of every geodata route](#limits-of-every-geodata-route).

### geojson-to-psv

GeoJSON (`.geojson`) to PSV. The coordinate system is named only in the `geodataReport` note. GeoJSON in a `.json` file is read the same way. A file that declares a coordinate system other than CRS84 is refused. See the [limits of every geodata route](#limits-of-every-geodata-route).

### geojson-to-delimited-text

GeoJSON (`.geojson`) to delimited text. The coordinate system is named only in the `geodataReport` note. GeoJSON in a `.json` file is read the same way. A file that declares a coordinate system other than CRS84 is refused. See the [limits of every geodata route](#limits-of-every-geodata-route).

### geojson-to-json

GeoJSON (`.geojson`) to JSON. The coordinate system is named only in the `geodataReport` note. GeoJSON in a `.json` file does not convert to this output, because the file is already JSON; name the file `.geojson`. A file that declares a coordinate system other than CRS84 is refused. See the [limits of every geodata route](#limits-of-every-geodata-route).

### geojson-to-jsonl

GeoJSON (`.geojson`) to JSONL. The coordinate system is named only in the `geodataReport` note. GeoJSON in a `.json` file is read the same way. A file that declares a coordinate system other than CRS84 is refused. See the [limits of every geodata route](#limits-of-every-geodata-route).

### geojson-to-msgpack

GeoJSON (`.geojson`) to MessagePack. The coordinate system is named only in the `geodataReport` note. GeoJSON in a `.json` file is read the same way. A file that declares a coordinate system other than CRS84 is refused. See the [limits of every geodata route](#limits-of-every-geodata-route).

### geojson-to-bson

GeoJSON (`.geojson`) to BSON. The coordinate system is named only in the `geodataReport` note. GeoJSON in a `.json` file is read the same way. A file that declares a coordinate system other than CRS84 is refused. See the [limits of every geodata route](#limits-of-every-geodata-route).

### geojson-to-cbor

GeoJSON (`.geojson`) to CBOR. The coordinate system is named only in the `geodataReport` note. GeoJSON in a `.json` file is read the same way. A file that declares a coordinate system other than CRS84 is refused. See the [limits of every geodata route](#limits-of-every-geodata-route).

### geojson-to-xlsx

GeoJSON (`.geojson`) to XLSX. The coordinate system is named only in the `geodataReport` note. A geometry whose text is longer than 32,767 characters is refused. GeoJSON in a `.json` file is read the same way. A file that declares a coordinate system other than CRS84 is refused. See the [limits of every geodata route](#limits-of-every-geodata-route).

### geojson-to-ods

GeoJSON (`.geojson`) to ODS. The coordinate system is named only in the `geodataReport` note. A geometry whose text is longer than 32,767 characters is refused. GeoJSON in a `.json` file is read the same way. A file that declares a coordinate system other than CRS84 is refused. See the [limits of every geodata route](#limits-of-every-geodata-route).

### geojson-to-geojson

GeoJSON (`.geojson`) to GeoJSON. GeoJSON in a `.json` file does not convert to this output; name the file `.geojson`. M values are dropped and counted. A file that declares a coordinate system other than CRS84 is refused. See the [limits of every geodata route](#limits-of-every-geodata-route).

### geojson-to-gpx

GeoJSON (`.geojson`) to GPX. GeoJSON in a `.json` file does not convert to this output; name the file `.geojson`. Polygons, MultiPoints, MultiPolygons and collections are refused, and rows without a geometry and M values are dropped and counted. A file that declares a coordinate system other than CRS84 is refused. See the [limits of every geodata route](#limits-of-every-geodata-route).

### geojson-to-kml

GeoJSON (`.geojson`) to KML. GeoJSON in a `.json` file does not convert to this output; name the file `.geojson`. M values are dropped and counted. Multi-part geometries read back from the output as collections. A file that declares a coordinate system other than CRS84 is refused. See the [limits of every geodata route](#limits-of-every-geodata-route).

### geojson-to-kmz

GeoJSON (`.geojson`) to KMZ. GeoJSON in a `.json` file does not convert to this output; name the file `.geojson`. M values are dropped and counted. Multi-part geometries read back from the output as collections. A document of 4 GiB or more is refused; use KML output for it. A file that declares a coordinate system other than CRS84 is refused. See the [limits of every geodata route](#limits-of-every-geodata-route).

### gpx-to-parquet

GPX (`.gpx`) to Parquet. The `geometry` column keeps its coordinate system as metadata. A file that is not UTF-8, such as UTF-16, is refused. One kind of row is converted; choose another with `--table`. See the [limits of every geodata route](#limits-of-every-geodata-route).

### gpx-to-arrow

GPX (`.gpx`) to Arrow IPC. The `geometry` column keeps its coordinate system as metadata. A file that is not UTF-8, such as UTF-16, is refused. One kind of row is converted; choose another with `--table`. See the [limits of every geodata route](#limits-of-every-geodata-route).

### gpx-to-csv

GPX (`.gpx`) to CSV. The coordinate system is named only in the `geodataReport` note. A file that is not UTF-8, such as UTF-16, is refused. One kind of row is converted; choose another with `--table`. See the [limits of every geodata route](#limits-of-every-geodata-route).

### gpx-to-tsv

GPX (`.gpx`) to TSV. The coordinate system is named only in the `geodataReport` note. A file that is not UTF-8, such as UTF-16, is refused. One kind of row is converted; choose another with `--table`. See the [limits of every geodata route](#limits-of-every-geodata-route).

### gpx-to-psv

GPX (`.gpx`) to PSV. The coordinate system is named only in the `geodataReport` note. A file that is not UTF-8, such as UTF-16, is refused. One kind of row is converted; choose another with `--table`. See the [limits of every geodata route](#limits-of-every-geodata-route).

### gpx-to-delimited-text

GPX (`.gpx`) to delimited text. The coordinate system is named only in the `geodataReport` note. A file that is not UTF-8, such as UTF-16, is refused. One kind of row is converted; choose another with `--table`. See the [limits of every geodata route](#limits-of-every-geodata-route).

### gpx-to-json

GPX (`.gpx`) to JSON. The coordinate system is named only in the `geodataReport` note. A file that is not UTF-8, such as UTF-16, is refused. One kind of row is converted; choose another with `--table`. See the [limits of every geodata route](#limits-of-every-geodata-route).

### gpx-to-jsonl

GPX (`.gpx`) to JSONL. The coordinate system is named only in the `geodataReport` note. A file that is not UTF-8, such as UTF-16, is refused. One kind of row is converted; choose another with `--table`. See the [limits of every geodata route](#limits-of-every-geodata-route).

### gpx-to-msgpack

GPX (`.gpx`) to MessagePack. The coordinate system is named only in the `geodataReport` note. A file that is not UTF-8, such as UTF-16, is refused. One kind of row is converted; choose another with `--table`. See the [limits of every geodata route](#limits-of-every-geodata-route).

### gpx-to-bson

GPX (`.gpx`) to BSON. The coordinate system is named only in the `geodataReport` note. A file that is not UTF-8, such as UTF-16, is refused. One kind of row is converted; choose another with `--table`. See the [limits of every geodata route](#limits-of-every-geodata-route).

### gpx-to-cbor

GPX (`.gpx`) to CBOR. The coordinate system is named only in the `geodataReport` note. A file that is not UTF-8, such as UTF-16, is refused. One kind of row is converted; choose another with `--table`. See the [limits of every geodata route](#limits-of-every-geodata-route).

### gpx-to-xlsx

GPX (`.gpx`) to XLSX. The coordinate system is named only in the `geodataReport` note. A geometry whose text is longer than 32,767 characters is refused. A file that is not UTF-8, such as UTF-16, is refused. One kind of row is converted; choose another with `--table`. See the [limits of every geodata route](#limits-of-every-geodata-route).

### gpx-to-ods

GPX (`.gpx`) to ODS. The coordinate system is named only in the `geodataReport` note. A geometry whose text is longer than 32,767 characters is refused. A file that is not UTF-8, such as UTF-16, is refused. One kind of row is converted; choose another with `--table`. See the [limits of every geodata route](#limits-of-every-geodata-route).

### gpx-to-geojson

GPX (`.gpx`) to GeoJSON. A file that is not UTF-8, such as UTF-16, is refused. One kind of row is converted; choose another with `--table`. See the [limits of every geodata route](#limits-of-every-geodata-route).

### gpx-to-gpx

GPX (`.gpx`) to GPX. A file that is not UTF-8, such as UTF-16, is refused. One kind of row is converted; choose another with `--table`. See the [limits of every geodata route](#limits-of-every-geodata-route).

### gpx-to-kml

GPX (`.gpx`) to KML. Tracks read back from the output as collections. A file that is not UTF-8, such as UTF-16, is refused. One kind of row is converted; choose another with `--table`. See the [limits of every geodata route](#limits-of-every-geodata-route).

### gpx-to-kmz

GPX (`.gpx`) to KMZ. Tracks read back from the output as collections. A document of 4 GiB or more is refused; use KML output for it. A file that is not UTF-8, such as UTF-16, is refused. One kind of row is converted; choose another with `--table`. See the [limits of every geodata route](#limits-of-every-geodata-route).

### kml-to-parquet

KML (`.kml`) to Parquet. The `geometry` column keeps its coordinate system as metadata. A file that is not UTF-8, such as UTF-16, is refused. See the [limits of every geodata route](#limits-of-every-geodata-route).

### kml-to-arrow

KML (`.kml`) to Arrow IPC. The `geometry` column keeps its coordinate system as metadata. A file that is not UTF-8, such as UTF-16, is refused. See the [limits of every geodata route](#limits-of-every-geodata-route).

### kml-to-csv

KML (`.kml`) to CSV. The coordinate system is named only in the `geodataReport` note. A file that is not UTF-8, such as UTF-16, is refused. See the [limits of every geodata route](#limits-of-every-geodata-route).

### kml-to-tsv

KML (`.kml`) to TSV. The coordinate system is named only in the `geodataReport` note. A file that is not UTF-8, such as UTF-16, is refused. See the [limits of every geodata route](#limits-of-every-geodata-route).

### kml-to-psv

KML (`.kml`) to PSV. The coordinate system is named only in the `geodataReport` note. A file that is not UTF-8, such as UTF-16, is refused. See the [limits of every geodata route](#limits-of-every-geodata-route).

### kml-to-delimited-text

KML (`.kml`) to delimited text. The coordinate system is named only in the `geodataReport` note. A file that is not UTF-8, such as UTF-16, is refused. See the [limits of every geodata route](#limits-of-every-geodata-route).

### kml-to-json

KML (`.kml`) to JSON. The coordinate system is named only in the `geodataReport` note. A file that is not UTF-8, such as UTF-16, is refused. See the [limits of every geodata route](#limits-of-every-geodata-route).

### kml-to-jsonl

KML (`.kml`) to JSONL. The coordinate system is named only in the `geodataReport` note. A file that is not UTF-8, such as UTF-16, is refused. See the [limits of every geodata route](#limits-of-every-geodata-route).

### kml-to-msgpack

KML (`.kml`) to MessagePack. The coordinate system is named only in the `geodataReport` note. A file that is not UTF-8, such as UTF-16, is refused. See the [limits of every geodata route](#limits-of-every-geodata-route).

### kml-to-bson

KML (`.kml`) to BSON. The coordinate system is named only in the `geodataReport` note. A file that is not UTF-8, such as UTF-16, is refused. See the [limits of every geodata route](#limits-of-every-geodata-route).

### kml-to-cbor

KML (`.kml`) to CBOR. The coordinate system is named only in the `geodataReport` note. A file that is not UTF-8, such as UTF-16, is refused. See the [limits of every geodata route](#limits-of-every-geodata-route).

### kml-to-xlsx

KML (`.kml`) to XLSX. The coordinate system is named only in the `geodataReport` note. A geometry whose text is longer than 32,767 characters is refused. A file that is not UTF-8, such as UTF-16, is refused. See the [limits of every geodata route](#limits-of-every-geodata-route).

### kml-to-ods

KML (`.kml`) to ODS. The coordinate system is named only in the `geodataReport` note. A geometry whose text is longer than 32,767 characters is refused. A file that is not UTF-8, such as UTF-16, is refused. See the [limits of every geodata route](#limits-of-every-geodata-route).

### kml-to-geojson

KML (`.kml`) to GeoJSON. Styles and overlays are dropped and counted. A file that is not UTF-8, such as UTF-16, is refused. See the [limits of every geodata route](#limits-of-every-geodata-route).

### kml-to-gpx

KML (`.kml`) to GPX. Polygons and `MultiGeometry` elements are refused, and placemarks without a geometry are dropped and counted. Styles and overlays are dropped and counted. A file that is not UTF-8, such as UTF-16, is refused. See the [limits of every geodata route](#limits-of-every-geodata-route).

### kml-to-kml

KML (`.kml`) to KML. Styles and overlays are dropped and counted, so the output is not a copy of the input. A file that is not UTF-8, such as UTF-16, is refused. See the [limits of every geodata route](#limits-of-every-geodata-route).

### kml-to-kmz

KML (`.kml`) to KMZ. A document of 4 GiB or more is refused; use KML output for it. Styles and overlays are dropped and counted, so the output is not a copy of the input. A file that is not UTF-8, such as UTF-16, is refused. See the [limits of every geodata route](#limits-of-every-geodata-route).

### kmz-to-parquet

KMZ (`.kmz`) to Parquet. The `geometry` column keeps its coordinate system as metadata. An archive without a `.kml` entry is refused. See the [limits of every geodata route](#limits-of-every-geodata-route).

### kmz-to-arrow

KMZ (`.kmz`) to Arrow IPC. The `geometry` column keeps its coordinate system as metadata. An archive without a `.kml` entry is refused. See the [limits of every geodata route](#limits-of-every-geodata-route).

### kmz-to-csv

KMZ (`.kmz`) to CSV. The coordinate system is named only in the `geodataReport` note. An archive without a `.kml` entry is refused. See the [limits of every geodata route](#limits-of-every-geodata-route).

### kmz-to-tsv

KMZ (`.kmz`) to TSV. The coordinate system is named only in the `geodataReport` note. An archive without a `.kml` entry is refused. See the [limits of every geodata route](#limits-of-every-geodata-route).

### kmz-to-psv

KMZ (`.kmz`) to PSV. The coordinate system is named only in the `geodataReport` note. An archive without a `.kml` entry is refused. See the [limits of every geodata route](#limits-of-every-geodata-route).

### kmz-to-delimited-text

KMZ (`.kmz`) to delimited text. The coordinate system is named only in the `geodataReport` note. An archive without a `.kml` entry is refused. See the [limits of every geodata route](#limits-of-every-geodata-route).

### kmz-to-json

KMZ (`.kmz`) to JSON. The coordinate system is named only in the `geodataReport` note. An archive without a `.kml` entry is refused. See the [limits of every geodata route](#limits-of-every-geodata-route).

### kmz-to-jsonl

KMZ (`.kmz`) to JSONL. The coordinate system is named only in the `geodataReport` note. An archive without a `.kml` entry is refused. See the [limits of every geodata route](#limits-of-every-geodata-route).

### kmz-to-msgpack

KMZ (`.kmz`) to MessagePack. The coordinate system is named only in the `geodataReport` note. An archive without a `.kml` entry is refused. See the [limits of every geodata route](#limits-of-every-geodata-route).

### kmz-to-bson

KMZ (`.kmz`) to BSON. The coordinate system is named only in the `geodataReport` note. An archive without a `.kml` entry is refused. See the [limits of every geodata route](#limits-of-every-geodata-route).

### kmz-to-cbor

KMZ (`.kmz`) to CBOR. The coordinate system is named only in the `geodataReport` note. An archive without a `.kml` entry is refused. See the [limits of every geodata route](#limits-of-every-geodata-route).

### kmz-to-xlsx

KMZ (`.kmz`) to XLSX. The coordinate system is named only in the `geodataReport` note. A geometry whose text is longer than 32,767 characters is refused. An archive without a `.kml` entry is refused. See the [limits of every geodata route](#limits-of-every-geodata-route).

### kmz-to-ods

KMZ (`.kmz`) to ODS. The coordinate system is named only in the `geodataReport` note. A geometry whose text is longer than 32,767 characters is refused. An archive without a `.kml` entry is refused. See the [limits of every geodata route](#limits-of-every-geodata-route).

### kmz-to-geojson

KMZ (`.kmz`) to GeoJSON. Styles and overlays are dropped and counted. An archive without a `.kml` entry is refused. See the [limits of every geodata route](#limits-of-every-geodata-route).

### kmz-to-gpx

KMZ (`.kmz`) to GPX. Polygons and `MultiGeometry` elements are refused, and placemarks without a geometry are dropped and counted. Styles and overlays are dropped and counted. An archive without a `.kml` entry is refused. See the [limits of every geodata route](#limits-of-every-geodata-route).

### kmz-to-kml

KMZ (`.kmz`) to KML. Styles and overlays are dropped and counted, so the output is not a copy of the input. An archive without a `.kml` entry is refused. See the [limits of every geodata route](#limits-of-every-geodata-route).

### kmz-to-kmz

KMZ (`.kmz`) to KMZ. A document of 4 GiB or more is refused; use KML output for it. Styles and overlays are dropped and counted, so the output is not a copy of the input. An archive without a `.kml` entry is refused. See the [limits of every geodata route](#limits-of-every-geodata-route).

### shapefile-to-parquet

Esri Shapefile (`.shp`, with its `.shx` and `.dbf` beside it) to Parquet. The `geometry` column keeps its coordinate system as metadata. A bundle without its `.shx` or `.dbf`, a zipped bundle and MultiPatch shapes are refused. See the [limits of every geodata route](#limits-of-every-geodata-route).

### shapefile-to-arrow

Esri Shapefile (`.shp`, with its `.shx` and `.dbf` beside it) to Arrow IPC. The `geometry` column keeps its coordinate system as metadata. A bundle without its `.shx` or `.dbf`, a zipped bundle and MultiPatch shapes are refused. See the [limits of every geodata route](#limits-of-every-geodata-route).

### shapefile-to-csv

Esri Shapefile (`.shp`, with its `.shx` and `.dbf` beside it) to CSV. The coordinate system is named only in the `geodataReport` note. A bundle without its `.shx` or `.dbf`, a zipped bundle and MultiPatch shapes are refused. See the [limits of every geodata route](#limits-of-every-geodata-route).

### shapefile-to-tsv

Esri Shapefile (`.shp`, with its `.shx` and `.dbf` beside it) to TSV. The coordinate system is named only in the `geodataReport` note. A bundle without its `.shx` or `.dbf`, a zipped bundle and MultiPatch shapes are refused. See the [limits of every geodata route](#limits-of-every-geodata-route).

### shapefile-to-psv

Esri Shapefile (`.shp`, with its `.shx` and `.dbf` beside it) to PSV. The coordinate system is named only in the `geodataReport` note. A bundle without its `.shx` or `.dbf`, a zipped bundle and MultiPatch shapes are refused. See the [limits of every geodata route](#limits-of-every-geodata-route).

### shapefile-to-delimited-text

Esri Shapefile (`.shp`, with its `.shx` and `.dbf` beside it) to delimited text. The coordinate system is named only in the `geodataReport` note. A bundle without its `.shx` or `.dbf`, a zipped bundle and MultiPatch shapes are refused. See the [limits of every geodata route](#limits-of-every-geodata-route).

### shapefile-to-json

Esri Shapefile (`.shp`, with its `.shx` and `.dbf` beside it) to JSON. The coordinate system is named only in the `geodataReport` note. A bundle without its `.shx` or `.dbf`, a zipped bundle and MultiPatch shapes are refused. See the [limits of every geodata route](#limits-of-every-geodata-route).

### shapefile-to-jsonl

Esri Shapefile (`.shp`, with its `.shx` and `.dbf` beside it) to JSONL. The coordinate system is named only in the `geodataReport` note. A bundle without its `.shx` or `.dbf`, a zipped bundle and MultiPatch shapes are refused. See the [limits of every geodata route](#limits-of-every-geodata-route).

### shapefile-to-msgpack

Esri Shapefile (`.shp`, with its `.shx` and `.dbf` beside it) to MessagePack. The coordinate system is named only in the `geodataReport` note. A bundle without its `.shx` or `.dbf`, a zipped bundle and MultiPatch shapes are refused. See the [limits of every geodata route](#limits-of-every-geodata-route).

### shapefile-to-bson

Esri Shapefile (`.shp`, with its `.shx` and `.dbf` beside it) to BSON. The coordinate system is named only in the `geodataReport` note. A bundle without its `.shx` or `.dbf`, a zipped bundle and MultiPatch shapes are refused. See the [limits of every geodata route](#limits-of-every-geodata-route).

### shapefile-to-cbor

Esri Shapefile (`.shp`, with its `.shx` and `.dbf` beside it) to CBOR. The coordinate system is named only in the `geodataReport` note. A bundle without its `.shx` or `.dbf`, a zipped bundle and MultiPatch shapes are refused. See the [limits of every geodata route](#limits-of-every-geodata-route).

### shapefile-to-xlsx

Esri Shapefile (`.shp`, with its `.shx` and `.dbf` beside it) to XLSX. The coordinate system is named only in the `geodataReport` note. A geometry whose text is longer than 32,767 characters is refused. A bundle without its `.shx` or `.dbf`, a zipped bundle and MultiPatch shapes are refused. See the [limits of every geodata route](#limits-of-every-geodata-route).

### shapefile-to-ods

Esri Shapefile (`.shp`, with its `.shx` and `.dbf` beside it) to ODS. The coordinate system is named only in the `geodataReport` note. A geometry whose text is longer than 32,767 characters is refused. A bundle without its `.shx` or `.dbf`, a zipped bundle and MultiPatch shapes are refused. See the [limits of every geodata route](#limits-of-every-geodata-route).

### shapefile-to-geojson

Esri Shapefile (`.shp`, with its `.shx` and `.dbf` beside it) to GeoJSON. A coordinate system other than WGS 84 longitude and latitude is refused, and so is a bundle without a `.prj`. M values are dropped and counted. A bundle without its `.shx` or `.dbf`, a zipped bundle and MultiPatch shapes are refused. See the [limits of every geodata route](#limits-of-every-geodata-route).

### shapefile-to-gpx

Esri Shapefile (`.shp`, with its `.shx` and `.dbf` beside it) to GPX. A coordinate system other than WGS 84 longitude and latitude is refused, and so is a bundle without a `.prj`. Polygons and MultiPoint shapes are refused, and null shapes and M values are dropped and counted. A bundle without its `.shx` or `.dbf`, a zipped bundle and MultiPatch shapes are refused. See the [limits of every geodata route](#limits-of-every-geodata-route).

### shapefile-to-kml

Esri Shapefile (`.shp`, with its `.shx` and `.dbf` beside it) to KML. A coordinate system other than WGS 84 longitude and latitude is refused, and so is a bundle without a `.prj`. M values are dropped and counted. Multi-part geometries read back from the output as collections. A bundle without its `.shx` or `.dbf`, a zipped bundle and MultiPatch shapes are refused. See the [limits of every geodata route](#limits-of-every-geodata-route).

### shapefile-to-kmz

Esri Shapefile (`.shp`, with its `.shx` and `.dbf` beside it) to KMZ. A coordinate system other than WGS 84 longitude and latitude is refused, and so is a bundle without a `.prj`. M values are dropped and counted. Multi-part geometries read back from the output as collections. A document of 4 GiB or more is refused; use KML output for it. A bundle without its `.shx` or `.dbf`, a zipped bundle and MultiPatch shapes are refused. See the [limits of every geodata route](#limits-of-every-geodata-route).

### geopackage-to-parquet

GeoPackage (`.gpkg`) to Parquet. The `geometry` column keeps its coordinate system as metadata. A file without a feature table, and curve or surface geometries, are refused. One feature table is converted; choose another with `--table`. See the [limits of every geodata route](#limits-of-every-geodata-route).

### geopackage-to-arrow

GeoPackage (`.gpkg`) to Arrow IPC. The `geometry` column keeps its coordinate system as metadata. A file without a feature table, and curve or surface geometries, are refused. One feature table is converted; choose another with `--table`. See the [limits of every geodata route](#limits-of-every-geodata-route).

### geopackage-to-csv

GeoPackage (`.gpkg`) to CSV. The coordinate system is named only in the `geodataReport` note. A file without a feature table, and curve or surface geometries, are refused. One feature table is converted; choose another with `--table`. See the [limits of every geodata route](#limits-of-every-geodata-route).

### geopackage-to-tsv

GeoPackage (`.gpkg`) to TSV. The coordinate system is named only in the `geodataReport` note. A file without a feature table, and curve or surface geometries, are refused. One feature table is converted; choose another with `--table`. See the [limits of every geodata route](#limits-of-every-geodata-route).

### geopackage-to-psv

GeoPackage (`.gpkg`) to PSV. The coordinate system is named only in the `geodataReport` note. A file without a feature table, and curve or surface geometries, are refused. One feature table is converted; choose another with `--table`. See the [limits of every geodata route](#limits-of-every-geodata-route).

### geopackage-to-delimited-text

GeoPackage (`.gpkg`) to delimited text. The coordinate system is named only in the `geodataReport` note. A file without a feature table, and curve or surface geometries, are refused. One feature table is converted; choose another with `--table`. See the [limits of every geodata route](#limits-of-every-geodata-route).

### geopackage-to-json

GeoPackage (`.gpkg`) to JSON. The coordinate system is named only in the `geodataReport` note. A file without a feature table, and curve or surface geometries, are refused. One feature table is converted; choose another with `--table`. See the [limits of every geodata route](#limits-of-every-geodata-route).

### geopackage-to-jsonl

GeoPackage (`.gpkg`) to JSONL. The coordinate system is named only in the `geodataReport` note. A file without a feature table, and curve or surface geometries, are refused. One feature table is converted; choose another with `--table`. See the [limits of every geodata route](#limits-of-every-geodata-route).

### geopackage-to-msgpack

GeoPackage (`.gpkg`) to MessagePack. The coordinate system is named only in the `geodataReport` note. A file without a feature table, and curve or surface geometries, are refused. One feature table is converted; choose another with `--table`. See the [limits of every geodata route](#limits-of-every-geodata-route).

### geopackage-to-bson

GeoPackage (`.gpkg`) to BSON. The coordinate system is named only in the `geodataReport` note. A file without a feature table, and curve or surface geometries, are refused. One feature table is converted; choose another with `--table`. See the [limits of every geodata route](#limits-of-every-geodata-route).

### geopackage-to-cbor

GeoPackage (`.gpkg`) to CBOR. The coordinate system is named only in the `geodataReport` note. A file without a feature table, and curve or surface geometries, are refused. One feature table is converted; choose another with `--table`. See the [limits of every geodata route](#limits-of-every-geodata-route).

### geopackage-to-xlsx

GeoPackage (`.gpkg`) to XLSX. The coordinate system is named only in the `geodataReport` note. A geometry whose text is longer than 32,767 characters is refused. A file without a feature table, and curve or surface geometries, are refused. One feature table is converted; choose another with `--table`. See the [limits of every geodata route](#limits-of-every-geodata-route).

### geopackage-to-ods

GeoPackage (`.gpkg`) to ODS. The coordinate system is named only in the `geodataReport` note. A geometry whose text is longer than 32,767 characters is refused. A file without a feature table, and curve or surface geometries, are refused. One feature table is converted; choose another with `--table`. See the [limits of every geodata route](#limits-of-every-geodata-route).

### geopackage-to-geojson

GeoPackage (`.gpkg`) to GeoJSON. A coordinate system other than WGS 84 longitude and latitude is refused. M values are dropped and counted. A file without a feature table, and curve or surface geometries, are refused. One feature table is converted; choose another with `--table`. See the [limits of every geodata route](#limits-of-every-geodata-route).

### geopackage-to-gpx

GeoPackage (`.gpkg`) to GPX. A coordinate system other than WGS 84 longitude and latitude is refused. Polygons, MultiPoints, MultiPolygons and collections are refused, and rows without a geometry and M values are dropped and counted. A file without a feature table, and curve or surface geometries, are refused. One feature table is converted; choose another with `--table`. See the [limits of every geodata route](#limits-of-every-geodata-route).

### geopackage-to-kml

GeoPackage (`.gpkg`) to KML. A coordinate system other than WGS 84 longitude and latitude is refused. M values are dropped and counted. Multi-part geometries read back from the output as collections. A file without a feature table, and curve or surface geometries, are refused. One feature table is converted; choose another with `--table`. See the [limits of every geodata route](#limits-of-every-geodata-route).

### geopackage-to-kmz

GeoPackage (`.gpkg`) to KMZ. A coordinate system other than WGS 84 longitude and latitude is refused. M values are dropped and counted. Multi-part geometries read back from the output as collections. A document of 4 GiB or more is refused; use KML output for it. A file without a feature table, and curve or surface geometries, are refused. One feature table is converted; choose another with `--table`. See the [limits of every geodata route](#limits-of-every-geodata-route).

## Documents and mail

This family covers AsciiDoc and reStructuredText files, EML messages and MBOX mailboxes, macOS RTFD bundles and macOS text clippings. The [document conversion matrix](formats/documents.md#document-conversion-matrix) says when a document route is beta.

| Input | Outputs |
|---|---|
| AsciiDoc, reStructuredText | Word, Markdown, plain text, HTML |
| EML, MBOX | Markdown, plain text, HTML |
| RTFD, text clipping | Word, Markdown, plain text |

The reason for the beta and its end depend on the input. In each case the route must also pass the [graduation checklist](#graduating-a-route-to-stable).

| Input | Why it is beta | What ends the beta |
|---|---|---|
| AsciiDoc, reStructuredText | The reader parses a bounded subset and its grammar is heuristic. It is not Asciidoctor or Docutils | The checklist passed on real documentation trees |
| EML, MBOX | The reader is a bounded RFC 5322 and MIME parser, and real mail follows these specifications loosely | The checklist passed on mail from real clients |
| RTFD | Variants of the bundle are weakly specified | The checklist passed, with real TextEdit bundles and the desktop app and Finder checked on macOS |
| Text clipping | The container is weakly specified | The checklist passed, with real Safari, Notes and Finder clippings and resource forks checked on macOS |

The AsciiDoc, reStructuredText, EML and MBOX routes have been exercised on Linux only.

`--fail-on-loss` works only for the Word and Markdown outputs of this family, where it judges the document report. With HTML or plain-text output, the option refuses the conversion before it starts, whether or not anything would be lost; see [Document conversions](notes.md#document-conversions).

### AsciiDoc and reStructuredText limits

These limits apply to every route from `.adoc`, `.asciidoc` and `.rst` files:

- Only UTF-8 files are read. UTF-16 and UTF-32 files and compressed files such as `.adoc.gz` are refused.
- Input over 16 MiB is refused, and so is a document with more than 8 MiB of text.
- Includes, raw and passthrough blocks, macros, directives and attribute references are never evaluated. Each is dropped or kept literally, with a counted note.
- Nothing outside the file is read and no URL is fetched, so images become a text placeholder.
- Quotes, sidebars, definition lists, field lists, cell spans and callout numbering are flattened and reported.

[AsciiDoc and reStructuredText](formats/documents/word-markdown-and-markup.md#asciidoc-and-restructuredtext-beta) lists the constructs, and [its limits section](formats/documents/word-markdown-and-markup.md#limits) all size limits and refusals.

### EML and MBOX limits

These limits apply to every route from `.eml` and `.mbox` files:

- Encrypted messages are refused by name: PGP/MIME, inline PGP and S/MIME enveloped data. In a mailbox, the refusal covers that message only.
- Attachments are listed and counted, never extracted.
- Signatures are not verified, and nothing is fetched.
- `multipart/alternative` prefers plain text. HTML bodies go through the HTML reader.
- A charset that the reader does not decode keeps its ASCII characters and is reported.
- Files over 64 MiB, mailboxes with more than 10,000 messages and compressed files such as `inbox.mbox.gz` are refused.

A mailbox has these rules of its own:

- It becomes one output, with every message as a numbered section. A message that cannot be read, such as an encrypted one, is marked in place and counted. A mailbox in which no message can be read is refused.
- `--message all` writes one numbered output per message and `--message N` converts one message, where `N` is a number from 0 or a name that `iqleb inspect --list-sheets` lists, such as `0003` for the third message. A message that cannot be read then fails its own output. See [One output per message](formats/documents/html-ebooks-and-mail.md#one-output-per-message).

[Mail ingestion](formats/documents/html-ebooks-and-mail.md#mail-ingestion-eml-mbox-beta) describes the reader, and [Mail limits and refusals](formats/documents/html-ebooks-and-mail.md#mail-limits-and-refusals) lists every limit.

### RTFD bundle limits

An `.rtfd` document is a folder that holds `TXT.rtf` and its attachments. Iqleb reads the folder as one input, on every system. These limits apply to every route from it:

- PNG and JPEG attachments are read when they lie beside `TXT.rtf` and a `\NeXTGraphic` entry in it names them. Attachments of other types, missing attachments and attachments inside table cells are omitted and counted with `rtf-attachment-omitted`.
- Only regular files directly inside the bundle are read. Nested directories and symbolic links, at the bundle root or inside it, are refused.
- A flat single-file `.rtfd` is refused, and so is a bundle without `TXT.rtf`.
- Unsafe attachment names are refused: `.`, `..` and any name that contains `/`, `\` or NUL.
- A bundle over 1,024 entries, 64 MiB for `TXT.rtf`, 16 MiB for one attachment or 64 MiB in total is refused.

See [RTFD bundles](formats/documents/word-markdown-and-markup.md#rtfd-bundles-rtfd).

### Text clipping limits

A `.textClipping` file holds the same text in one or more flavors. These limits apply to every route from it:

- Binary (`bplist00`) and XML property-list clippings are read on every system. Older clippings that keep their content in a resource fork (`..namedfork/rsrc`) are read on macOS only.
- On other systems a clipping with an empty data fork is refused with `unsupported-feature`. The message explains that the content is in a macOS resource fork, which this system cannot read; the file is never reported as an empty input.
- One flavor is converted, the first that the file holds in the order below.
- Non-text flavors and source-application metadata are omitted and counted in a note.

| Clipping | Order of preference |
|---|---|
| Property list | `public.rtf`, `public.html`, `public.utf8-plain-text`, `public.utf16-plain-text`, `public.utf16-external-plain-text`, `public.plain-text`, `com.apple.traditional-mac-plain-text` (MacRoman) |
| Resource fork | `RTF `, `HTML`, `utf8`, `utxt`, `TEXT` |

See [macOS text clippings](formats/documents/word-markdown-and-markup.md#macos-text-clippings-textclipping).

### asciidoc-to-docx

AsciiDoc (`.adoc`, `.asciidoc`) to Word (`.docx`). Only UTF-8 files up to 16 MiB are read. Includes, passthrough blocks, macros and attribute references are never evaluated: they are dropped or kept literally with a counted note. See [AsciiDoc and reStructuredText limits](#asciidoc-and-restructuredtext-limits).

### asciidoc-to-markdown

AsciiDoc (`.adoc`, `.asciidoc`) to Markdown. Only UTF-8 files up to 16 MiB are read. Includes, passthrough blocks, macros and attribute references are never evaluated: they are dropped or kept literally with a counted note. See [AsciiDoc and reStructuredText limits](#asciidoc-and-restructuredtext-limits).

### asciidoc-to-plain-text

AsciiDoc (`.adoc`, `.asciidoc`) to plain text. Only UTF-8 files up to 16 MiB are read. Includes, passthrough blocks, macros and attribute references are never evaluated: they are dropped or kept literally with a counted note. The [plain-text writer](formats/documents/word-markdown-and-markup.md#plain-text-output---to-plain-text) also flattens layout and font styling. See [AsciiDoc and reStructuredText limits](#asciidoc-and-restructuredtext-limits).

### asciidoc-to-html

AsciiDoc (`.adoc`, `.asciidoc`) to HTML. Only UTF-8 files up to 16 MiB are read. Includes, passthrough blocks, macros and attribute references are never evaluated: they are dropped or kept literally with a counted note. The output follows the [HTML writer](formats/documents/html-ebooks-and-mail.md#html-output---to-html). See [AsciiDoc and reStructuredText limits](#asciidoc-and-restructuredtext-limits).

### rst-to-docx

reStructuredText (`.rst`) to Word (`.docx`). Only UTF-8 files up to 16 MiB are read. Includes, raw blocks and directives that the reader does not know are never evaluated: they are dropped with a counted note. See [AsciiDoc and reStructuredText limits](#asciidoc-and-restructuredtext-limits).

### rst-to-markdown

reStructuredText (`.rst`) to Markdown. Only UTF-8 files up to 16 MiB are read. Includes, raw blocks and directives that the reader does not know are never evaluated: they are dropped with a counted note. See [AsciiDoc and reStructuredText limits](#asciidoc-and-restructuredtext-limits).

### rst-to-plain-text

reStructuredText (`.rst`) to plain text. Only UTF-8 files up to 16 MiB are read. Includes, raw blocks and directives that the reader does not know are never evaluated: they are dropped with a counted note. The [plain-text writer](formats/documents/word-markdown-and-markup.md#plain-text-output---to-plain-text) also flattens layout and font styling. See [AsciiDoc and reStructuredText limits](#asciidoc-and-restructuredtext-limits).

### rst-to-html

reStructuredText (`.rst`) to HTML. Only UTF-8 files up to 16 MiB are read. Includes, raw blocks and directives that the reader does not know are never evaluated: they are dropped with a counted note. The output follows the [HTML writer](formats/documents/html-ebooks-and-mail.md#html-output---to-html). See [AsciiDoc and reStructuredText limits](#asciidoc-and-restructuredtext-limits).

### eml-to-markdown

EML message (`.eml`) to Markdown. An encrypted message is refused, and attachments are listed but not extracted. See [EML and MBOX limits](#eml-and-mbox-limits).

### eml-to-plain-text

EML message (`.eml`) to plain text. An encrypted message is refused, and attachments are listed but not extracted. The [plain-text writer](formats/documents/word-markdown-and-markup.md#plain-text-output---to-plain-text) also flattens layout and font styling. See [EML and MBOX limits](#eml-and-mbox-limits).

### eml-to-html

EML message (`.eml`) to HTML. An encrypted message is refused, and attachments are listed but not extracted. The output follows the [HTML writer](formats/documents/html-ebooks-and-mail.md#html-output---to-html). See [EML and MBOX limits](#eml-and-mbox-limits).

### mbox-to-markdown

MBOX mailbox (`.mbox`) to Markdown. The mailbox becomes one output with every message as a numbered section, or one output per message with `--message all`. Encrypted messages are not read, and attachments are listed but not extracted. See [EML and MBOX limits](#eml-and-mbox-limits).

### mbox-to-plain-text

MBOX mailbox (`.mbox`) to plain text. The mailbox becomes one output with every message as a numbered section, or one output per message with `--message all`. Encrypted messages are not read, and attachments are listed but not extracted. The [plain-text writer](formats/documents/word-markdown-and-markup.md#plain-text-output---to-plain-text) also flattens layout and font styling. See [EML and MBOX limits](#eml-and-mbox-limits).

### mbox-to-html

MBOX mailbox (`.mbox`) to HTML. The mailbox becomes one output with every message as a numbered section, or one output per message with `--message all`. Encrypted messages are not read, and attachments are listed but not extracted. The output follows the [HTML writer](formats/documents/html-ebooks-and-mail.md#html-output---to-html). See [EML and MBOX limits](#eml-and-mbox-limits).

### rtfd-to-docx

RTFD document bundle (`.rtfd`) to Word (`.docx`). A flat single-file `.rtfd`, a nested directory and a symbolic link are refused. Attachments other than PNG and JPEG are omitted and counted. See [RTFD bundle limits](#rtfd-bundle-limits).

### rtfd-to-markdown

RTFD document bundle (`.rtfd`) to Markdown. A flat single-file `.rtfd`, a nested directory and a symbolic link are refused. Attachments other than PNG and JPEG are omitted and counted. The output keeps structure and meaning, not page appearance. See [RTFD bundle limits](#rtfd-bundle-limits).

### rtfd-to-plain-text

RTFD document bundle (`.rtfd`) to plain text. A flat single-file `.rtfd`, a nested directory and a symbolic link are refused. Attachments other than PNG and JPEG are omitted and counted. The [plain-text writer](formats/documents/word-markdown-and-markup.md#plain-text-output---to-plain-text) also flattens layout and font styling. See [RTFD bundle limits](#rtfd-bundle-limits).

### text-clipping-to-docx

macOS text clipping (`.textClipping`) to Word (`.docx`). A clipping that keeps its content in a resource fork is read on macOS only and refused on other systems. See [Text clipping limits](#text-clipping-limits).

### text-clipping-to-markdown

macOS text clipping (`.textClipping`) to Markdown. A clipping that keeps its content in a resource fork is read on macOS only and refused on other systems. The output keeps structure and meaning, not page appearance. See [Text clipping limits](#text-clipping-limits).

### text-clipping-to-plain-text

macOS text clipping (`.textClipping`) to plain text. A clipping that keeps its content in a resource fork is read on macOS only and refused on other systems. The [plain-text writer](formats/documents/word-markdown-and-markup.md#plain-text-output---to-plain-text) also flattens layout and font styling. See [Text clipping limits](#text-clipping-limits).

## Fonts

These routes convert TrueType (`.ttf`), OpenType (`.otf`), WOFF (`.woff`) and WOFF2 (`.woff2`) files between each other, and read Embedded OpenType (`.eot`) and font collections (`.ttc`, `.otc`). They change the container only, never the outlines.

Every font route is beta until it meets the [graduation checklist](#graduating-a-route-to-stable). The container formats, the error kinds and the notes are described in [Font formats](formats/fonts.md).

### Limits shared by the font routes

- Table contents are carried byte for byte. Only the container, its checksums and its compression change.
- EOT and collections are input only.
- Limits on the size and number of tables are listed in [Limits and refusals](formats/fonts.md#limits-and-refusals). All tables of one font together, and the input file, may each take at most 256 MiB, or a quarter of the memory share when that is smaller.

| Case | Result |
|---|---|
| TrueType outlines to OTF, or CFF outlines to TTF | Refused with `font-outline-mismatch`. WOFF and WOFF2 hold both outline types. |
| A collection in a `.ttf`, `.otf`, `.woff`, `.woff2` or `.eot` file | Refused with `font-collection`. A collection that is not wrapped converts under the extension `.ttc` or `.otc`. |
| A WOFF or WOFF2 with extended metadata or private data, to TTF or OTF | The blocks are dropped, with one `fontBlocksDropped` note per block. WOFF and WOFF2 carry them between each other. |
| An EOT compressed with MicroType Express (MTX) | Refused with `font-eot-compressed`, because the patent status of MTX could not be verified. |
| An EOT with root strings, a signature or an EUDC font in its header | They are dropped for every target, with one `fontBlocksDropped` note each. |
| A member of a version 2.0 collection that carries a signature over the whole collection | The signature is dropped for every target, with a `fontBlocksDropped` note. |
| A collection converted without `--page` | The first member is written, with a `fontMemberChosen` note. |
| A WOFF2 target | The tables are compressed with Brotli. The `glyf` and `loca` transform is used only when it reproduces both tables exactly. |

`--fail-on-loss` refuses a conversion that would report a `fontBlocksDropped` note. WOFF2 uses the `brotli` crate for the Brotli codec.

### ttf-to-woff

TrueType (`.ttf`) to WOFF (`.woff`). Table contents are carried byte for byte. A collection in a `.ttf` file is refused with `font-collection`: give the file the extension `.ttc` or `.otc` to unpack it. See [Limits shared by the font routes](#limits-shared-by-the-font-routes).

### ttf-to-woff2

TrueType (`.ttf`) to WOFF2 (`.woff2`). Table contents are carried byte for byte. The `glyf` and `loca` transform is used only when it reproduces both tables exactly. A collection in a `.ttf` file is refused with `font-collection`: give the file the extension `.ttc` or `.otc` to unpack it. See [Limits shared by the font routes](#limits-shared-by-the-font-routes).

### otf-to-woff

OpenType (`.otf`) to WOFF (`.woff`). Table contents are carried byte for byte. A collection in an `.otf` file is refused with `font-collection`: give the file the extension `.ttc` or `.otc` to unpack it. See [Limits shared by the font routes](#limits-shared-by-the-font-routes).

### otf-to-woff2

OpenType (`.otf`) to WOFF2 (`.woff2`). Table contents are carried byte for byte. The `glyf` and `loca` transform is used only when it reproduces both tables exactly. A collection in an `.otf` file is refused with `font-collection`: give the file the extension `.ttc` or `.otc` to unpack it. See [Limits shared by the font routes](#limits-shared-by-the-font-routes).

### woff-to-ttf

WOFF (`.woff`) to TrueType (`.ttf`). A font with CFF outlines is refused with `font-outline-mismatch`. Extended metadata and private data are dropped, with one `fontBlocksDropped` note per block. A collection wrapped as WOFF is refused with `font-collection`. See [Limits shared by the font routes](#limits-shared-by-the-font-routes).

### woff-to-otf

WOFF (`.woff`) to OpenType (`.otf`). A font with TrueType outlines is refused with `font-outline-mismatch`. Extended metadata and private data are dropped, with one `fontBlocksDropped` note per block. A collection wrapped as WOFF is refused with `font-collection`. See [Limits shared by the font routes](#limits-shared-by-the-font-routes).

### woff-to-woff2

WOFF (`.woff`) to WOFF2 (`.woff2`). Table contents, extended metadata and private data are carried. The `glyf` and `loca` transform is used only when it reproduces both tables exactly. A collection wrapped as WOFF is refused with `font-collection`. See [Limits shared by the font routes](#limits-shared-by-the-font-routes).

### woff2-to-ttf

WOFF2 (`.woff2`) to TrueType (`.ttf`). A font with CFF outlines is refused with `font-outline-mismatch`. Extended metadata and private data are dropped, with one `fontBlocksDropped` note per block. A collection wrapped as WOFF2 is refused with `font-collection`. See [Limits shared by the font routes](#limits-shared-by-the-font-routes).

### woff2-to-otf

WOFF2 (`.woff2`) to OpenType (`.otf`). A font with TrueType outlines is refused with `font-outline-mismatch`. Extended metadata and private data are dropped, with one `fontBlocksDropped` note per block. A collection wrapped as WOFF2 is refused with `font-collection`. See [Limits shared by the font routes](#limits-shared-by-the-font-routes).

### woff2-to-woff

WOFF2 (`.woff2`) to WOFF (`.woff`). Table contents, extended metadata and private data are carried. A collection wrapped as WOFF2 is refused with `font-collection`. See [Limits shared by the font routes](#limits-shared-by-the-font-routes).

### eot-to-ttf

Embedded OpenType (`.eot`) to TrueType (`.ttf`). The EOT header is read, the optional XOR obfuscation is removed, and the font inside is carried as it is.

- An EOT compressed with MicroType Express (MTX) is refused with `font-eot-compressed`, because the patent status of MTX could not be verified.
- A font with CFF outlines is refused with `font-outline-mismatch`.
- Root strings, a signature and an EUDC font in the header are reported as dropped.

See [Limits shared by the font routes](#limits-shared-by-the-font-routes) and [Embedded OpenType](formats/fonts.md#embedded-opentype).

### eot-to-otf

Embedded OpenType (`.eot`) to OpenType (`.otf`). The EOT header is read, the optional XOR obfuscation is removed, and the font inside is carried as it is.

- An EOT compressed with MicroType Express (MTX) is refused with `font-eot-compressed`, because the patent status of MTX could not be verified.
- A font with TrueType outlines is refused with `font-outline-mismatch`.
- Root strings, a signature and an EUDC font in the header are reported as dropped.

See [Limits shared by the font routes](#limits-shared-by-the-font-routes) and [Embedded OpenType](formats/fonts.md#embedded-opentype).

### eot-to-woff

Embedded OpenType (`.eot`) to WOFF (`.woff`). The EOT header is read, the optional XOR obfuscation is removed, and the font inside is carried as it is.

- An EOT compressed with MicroType Express (MTX) is refused with `font-eot-compressed`, because the patent status of MTX could not be verified.
- Root strings, a signature and an EUDC font in the header are reported as dropped.

See [Limits shared by the font routes](#limits-shared-by-the-font-routes) and [Embedded OpenType](formats/fonts.md#embedded-opentype).

### eot-to-woff2

Embedded OpenType (`.eot`) to WOFF2 (`.woff2`). The EOT header is read, the optional XOR obfuscation is removed, and the font inside is carried as it is. The `glyf` and `loca` transform is used only when it reproduces both tables exactly.

- An EOT compressed with MicroType Express (MTX) is refused with `font-eot-compressed`, because the patent status of MTX could not be verified.
- Root strings, a signature and an EUDC font in the header are reported as dropped.

See [Limits shared by the font routes](#limits-shared-by-the-font-routes) and [Embedded OpenType](formats/fonts.md#embedded-opentype).

### ttc-to-ttf

TrueType collection (`.ttc`) to TrueType (`.ttf`). Each member of the collection becomes one output, a complete standalone font with the shared tables duplicated into it.

- `--page all` writes every member and `--page N` writes one, counted from zero. Without `--page`, the first member is written, with a `fontMemberChosen` note.
- A member with CFF outlines is refused with `font-outline-mismatch`, for that member alone.

See [Limits shared by the font routes](#limits-shared-by-the-font-routes) and [Collections](formats/fonts.md#collections).

### ttc-to-otf

TrueType collection (`.ttc`) to OpenType (`.otf`). Each member of the collection becomes one output, a complete standalone font with the shared tables duplicated into it.

- `--page all` writes every member and `--page N` writes one, counted from zero. Without `--page`, the first member is written, with a `fontMemberChosen` note.
- A member with TrueType outlines is refused with `font-outline-mismatch`, for that member alone.

See [Limits shared by the font routes](#limits-shared-by-the-font-routes) and [Collections](formats/fonts.md#collections).

### ttc-to-woff

TrueType collection (`.ttc`) to WOFF (`.woff`). Each member of the collection becomes one output, a complete standalone font with the shared tables duplicated into it.

- `--page all` writes every member and `--page N` writes one, counted from zero. Without `--page`, the first member is written, with a `fontMemberChosen` note.
- WOFF holds both outline types, so no member is refused for its outlines. A member with damaged tables fails alone.

See [Limits shared by the font routes](#limits-shared-by-the-font-routes) and [Collections](formats/fonts.md#collections).

### ttc-to-woff2

TrueType collection (`.ttc`) to WOFF2 (`.woff2`). Each member of the collection becomes one output, a complete standalone font with the shared tables duplicated into it. The `glyf` and `loca` transform is used only when it reproduces both tables exactly.

- `--page all` writes every member and `--page N` writes one, counted from zero. Without `--page`, the first member is written, with a `fontMemberChosen` note.
- WOFF2 holds both outline types, so no member is refused for its outlines. A member with damaged tables fails alone.

See [Limits shared by the font routes](#limits-shared-by-the-font-routes) and [Collections](formats/fonts.md#collections).

### otc-to-otf

OpenType collection (`.otc`) to OpenType (`.otf`). Each member of the collection becomes one output, a complete standalone font with the shared tables duplicated into it.

- `--page all` writes every member and `--page N` writes one, counted from zero. Without `--page`, the first member is written, with a `fontMemberChosen` note.
- A member with TrueType outlines is refused with `font-outline-mismatch`, for that member alone.

See [Limits shared by the font routes](#limits-shared-by-the-font-routes) and [Collections](formats/fonts.md#collections).

### otc-to-ttf

OpenType collection (`.otc`) to TrueType (`.ttf`). Each member of the collection becomes one output, a complete standalone font with the shared tables duplicated into it.

- `--page all` writes every member and `--page N` writes one, counted from zero. Without `--page`, the first member is written, with a `fontMemberChosen` note.
- A member with CFF outlines is refused with `font-outline-mismatch`, for that member alone.

See [Limits shared by the font routes](#limits-shared-by-the-font-routes) and [Collections](formats/fonts.md#collections).

### otc-to-woff

OpenType collection (`.otc`) to WOFF (`.woff`). Each member of the collection becomes one output, a complete standalone font with the shared tables duplicated into it.

- `--page all` writes every member and `--page N` writes one, counted from zero. Without `--page`, the first member is written, with a `fontMemberChosen` note.
- WOFF holds both outline types, so no member is refused for its outlines. A member with damaged tables fails alone.

See [Limits shared by the font routes](#limits-shared-by-the-font-routes) and [Collections](formats/fonts.md#collections).

### otc-to-woff2

OpenType collection (`.otc`) to WOFF2 (`.woff2`). Each member of the collection becomes one output, a complete standalone font with the shared tables duplicated into it. The `glyf` and `loca` transform is used only when it reproduces both tables exactly.

- `--page all` writes every member and `--page N` writes one, counted from zero. Without `--page`, the first member is written, with a `fontMemberChosen` note.
- WOFF2 holds both outline types, so no member is refused for its outlines. A member with damaged tables fails alone.

See [Limits shared by the font routes](#limits-shared-by-the-font-routes) and [Collections](formats/fonts.md#collections).

## 3D models

These routes convert triangle meshes between STL (`.stl`), OBJ (`.obj`) and PLY (`.ply`). They change the file format only.

The routes are beta until all of these conditions are met:

- The primary-source check, which records how the implemented layouts compare with the primary specifications, is done. It is open for STL, OBJ and PLY: no layout was compared with a primary specification.
- The primary-source check of the patent position is recorded. It is closed for STL and open for OBJ and PLY, which are offered as beta while it is open. See [What was and was not checked](formats/models.md#what-was-and-was-not-checked).
- The route meets the [graduation checklist](#graduating-a-route-to-stable).
- Maintainers have checked the output in two independent viewers.

glTF (`.gltf`) and GLB (`.glb`) belong to the same family but have no route yet. The graduation checklist is their only condition. The [3D model family decision](../architecture/decisions/3d-model-family.md) holds the contract, and [3D model formats](formats/models.md) describes what each format reads and writes.

### Limits shared by the 3D model routes

- Nothing is rescaled, re-oriented, welded or repaired.
- Every feature that the target cannot hold is dropped with a `modelFeaturesDropped` note that carries its count. `--fail-on-loss` refuses such a conversion. Comments in an OBJ file are left out without a note.
- Polygons are triangulated as fans and counted in a `modelRepresentationChanged` note.
- A file without a triangle or polygon, such as a point cloud, is refused with `model-no-faces`. A NaN or infinite coordinate is refused with `model-non-finite`.
- An ASCII STL with more than one solid is refused with `model-stl-multiple-solids`. A binary STL whose size does not match its triangle count is refused with `model-stl-size`.

| Limit | Value |
|---|---|
| Input file | 1 GiB, or a quarter of the memory share when that is smaller |
| Vertices and triangles | 20,000,000 each, or fewer when the memory share is small; an STL counts three vertices per triangle |
| Output file | 4 GiB, or a quarter of the memory share when that is smaller |
| Line in a text file | 64 KiB |

The full list, with the refusal for each limit, is in [Limits and refusals](formats/models.md#limits-and-refusals).

### stl-to-obj

Binary and ASCII STL to OBJ. Every STL triangle becomes three OBJ vertices and one face. Facet normals and header text are dropped, with notes. An ASCII file with more than one solid is refused with `model-stl-multiple-solids`. Nothing is rescaled, re-oriented, welded or repaired.

See [Limits shared by the 3D model routes](#limits-shared-by-the-3d-model-routes).

### stl-to-ply

Binary and ASCII STL to binary little-endian PLY. Every STL triangle becomes three PLY vertices and one face. Facet normals are dropped, with a note. An ASCII file with more than one solid is refused with `model-stl-multiple-solids`. Nothing is rescaled, re-oriented, welded or repaired.

See [Limits shared by the 3D model routes](#limits-shared-by-the-3d-model-routes).

### obj-to-stl

OBJ to binary STL. Polygons are triangulated as fans and counted, shared vertices are written once per triangle, and facet normals are computed from the winding. Vertex normals, texture coordinates, groups, materials and the `.mtl` file beside the input are dropped, with notes. Nothing is rescaled, re-oriented, welded or repaired.

See [Limits shared by the 3D model routes](#limits-shared-by-the-3d-model-routes).

### obj-to-ply

OBJ to binary little-endian PLY. Polygons are triangulated as fans and counted, and vertex normals are kept. Texture coordinates, groups, materials and the `.mtl` file beside the input are dropped, with notes. Nothing is rescaled, re-oriented, welded or repaired.

See [Limits shared by the 3D model routes](#limits-shared-by-the-3d-model-routes).

### ply-to-stl

ASCII or binary PLY of either byte order to binary STL. Polygons are triangulated and counted, shared vertices are written once per triangle, and facet normals are computed from the winding. Vertex normals, colors, and the properties and elements that are not vertices or faces are dropped, with notes. A point cloud is refused with `model-no-faces`. Nothing is rescaled, re-oriented, welded or repaired.

See [Limits shared by the 3D model routes](#limits-shared-by-the-3d-model-routes).

### ply-to-obj

ASCII or binary PLY of either byte order to OBJ. Polygons are triangulated and counted, and vertex normals are kept. Colors, header comments, and the properties and elements that are not vertices or faces are dropped, with notes. A point cloud is refused with `model-no-faces`. Nothing is rescaled, re-oriented, welded or repaired.

See [Limits shared by the 3D model routes](#limits-shared-by-the-3d-model-routes).

## Tables to PDF

These routes print the values of a delimited file or a workbook into paginated A4 or Letter pages with selectable text. [Printing a table to PDF](formats/tabular/pdf-print.md#printing-a-table-to-pdf-beta) describes the layout, the options and the messages.

The routes are beta for two reasons:

- They rest on a text stack for which the statements of primary sources are open. They stay beta until the primary-source check, which records what Adobe publishes about its ISO 32000-1 patent grant, what is published about patents on OpenType and TrueType and about the patent and license terms of the Unicode algorithms, and what the FAQ of the SIL Open Font License says, is done and the route meets the [graduation checklist](#graduating-a-route-to-stable). None of these sources was readable on 2026-10-25. A route whose source contradicts the recorded statement becomes unsupported. The [text layout decision](../architecture/decisions/text-layout-shaping-font-policy.md) lists the unverified items.
- Their layout options are still few.

### Limits of printed tables

Each limit in this table refuses the conversion. Nothing is truncated.

| Refused | Limit |
|---|---|
| Pages | More than 5,000, across all sheets of one PDF |
| Value text | More than 16 MiB, across all sheets of one PDF |
| Glyphs | More than 8,000,000, across all sheets of one PDF |
| One cell | More than 1,000,000 characters |
| One row | Taller than a page |

These limits apply to what is printed:

- Each value is the text that a CSV export carries (`1e3` prints as `1000.0`), never Excel display formatting. Formulas, charts, images, colors, borders, merged cells and column widths of the source are not reproduced.
- The bundled fonts cover Latin, Greek, Cyrillic, Arabic and Hebrew. CJK, Hangul, emoji and private-use characters print as a box and are reported in a `missingGlyphs` note, which `--fail-on-loss` refuses. The [font decision](../architecture/decisions/text-layout-shaping-font-policy.md#cjk-is-not-bundled) gives the reason why CJK is not bundled.
- Columns print left to right, except for a workbook sheet marked right-to-left (`.xlsx`, `.xls`, `.xlsb`, `.ods`), which prints with column 1 at the right edge. CSV and TSV have no such flag and always print left to right. A right-to-left cell is ordered inside its cell either way.
- `--verify` is refused for PDF output.
- The routes have been exercised on Linux only.

### Layout options of printed tables

| Option | Effect |
|---|---|
| `--page-size` | `a4`, `letter` or `original`, which means A4 for a table |
| `--margin` | The white space on every side |
| `--orientation` | `auto`, the default, turns landscape when the table is wider than a portrait page |
| `--no-repeat-header` | Prints the header row on the first page of each column band only |
| `--sheet` | Chooses the one sheet of a workbook that prints. The default is the first visible sheet |
| `--sheet all` | Prints every sheet into one PDF, each under its name |
| `--sheet all --split-sheets` | Writes one PDF per sheet |

There is no scaling to one page, print area, repeated column, header or footer, or cell formatting. The desktop app has the same controls, a page estimate and page progress.

### csv-to-pdf

A CSV file (`.csv`) printed as a table. The values print as a CSV export writes them, so `1e3` prints as `1000.0`. The columns always run left to right, because CSV has no right-to-left flag. A table over 5,000 pages or 16 MiB of text, or a row taller than a page, is refused, and CJK text prints as boxes; see [Limits of printed tables](#limits-of-printed-tables) and the [layout options](#layout-options-of-printed-tables).

### tsv-to-pdf

A TSV file (`.tsv`) printed as a table. The values print as a CSV export writes them, so `1e3` prints as `1000.0`. The columns always run left to right, because TSV has no right-to-left flag. A table over 5,000 pages or 16 MiB of text, or a row taller than a page, is refused, and CJK text prints as boxes; see [Limits of printed tables](#limits-of-printed-tables) and the [layout options](#layout-options-of-printed-tables).

### xlsx-to-pdf

An Excel workbook (`.xlsx`, `.xlsm` and the read-only template and add-in spellings `.xltx`, `.xltm` and `.xlam`) printed as a table. One sheet prints: the first visible one or the one chosen with `--sheet`. When other sheets are left out, a `sheetChosen` note says so, and `--fail-on-loss` refuses the conversion. `--sheet all` prints every sheet. Cell formatting, charts, images, merged cells and column widths are not reproduced, and a formula prints its stored result. A table over 5,000 pages or 16 MiB of text, or a row taller than a page, is refused, and CJK text prints as boxes; see [Limits of printed tables](#limits-of-printed-tables) and the [layout options](#layout-options-of-printed-tables).

### xls-to-pdf

A legacy Excel workbook (`.xls`) printed as a table. One sheet prints: the first visible one or the one chosen with `--sheet`. When other sheets are left out, a `sheetChosen` note says so, and `--fail-on-loss` refuses the conversion. `--sheet all` prints every sheet. Cell formatting, charts, images, merged cells and column widths are not reproduced, and a formula prints its stored result. A table over 5,000 pages or 16 MiB of text, or a row taller than a page, is refused, and CJK text prints as boxes; see [Limits of printed tables](#limits-of-printed-tables) and the [layout options](#layout-options-of-printed-tables).

### xlsb-to-pdf

An Excel binary workbook (`.xlsb`) printed as a table. One sheet prints: the first visible one or the one chosen with `--sheet`. When other sheets are left out, a `sheetChosen` note says so, and `--fail-on-loss` refuses the conversion. `--sheet all` prints every sheet. Cell formatting, charts, images, merged cells and column widths are not reproduced, and a formula prints its stored result. A table over 5,000 pages or 16 MiB of text, or a row taller than a page, is refused, and CJK text prints as boxes; see [Limits of printed tables](#limits-of-printed-tables) and the [layout options](#layout-options-of-printed-tables).

### ods-to-pdf

An OpenDocument spreadsheet (`.ods`) printed as a table. One sheet prints: the first visible one or the one chosen with `--sheet`. When other sheets are left out, a `sheetChosen` note says so, and `--fail-on-loss` refuses the conversion. `--sheet all` prints every sheet. Cell formatting, charts, images, merged cells and column widths are not reproduced, and a formula prints its stored result. A table over 5,000 pages or 16 MiB of text, or a row taller than a page, is refused, and CJK text prints as boxes; see [Limits of printed tables](#limits-of-printed-tables) and the [layout options](#layout-options-of-printed-tables).

## Tables to Markdown

These routes write a table as a Markdown pipe table, chosen with `--to markdown` or `--to md`. Every tabular input has one except `.txt`, which is read as a prose document instead. [Tables as Markdown](formats/tabular/markdown-tables.md) describes how each character is written.

The routes are beta because they are new. They leave beta when they meet the [graduation checklist](#graduating-a-route-to-stable).

### Limits of Markdown tables

- A cell holds the text that a CSV export of the same input carries, never Excel display formatting. CSV, TSV and PSV values are written as they are, without type inference.
- A null and an empty string both become an empty cell, and a line break becomes `<br>`.
- One table is written per file: the first sheet or table, or the one chosen with `--sheet` or `--table`. `--sheet all` writes one file per sheet and cannot be combined with standard output.
- There is no row limit. A wide or very long table is written in full and is not shortened to fit the context of an AI tool.
- The values are first written to a temporary file, so the temporary folder needs about the room of a CSV export, also for standard output.
- `--verify` is refused, because there is no check that reads this output back.

### csv-to-markdown

A CSV file (`.csv`) as a Markdown table. The values stay as written, so `00123` keeps its zeros. With `--no-header` the columns are `column_1` and so on. `--verify` is refused; see [Limits of Markdown tables](#limits-of-markdown-tables).

### arrow-to-markdown

An Arrow IPC or Feather file (`.arrow`, `.feather`) as a Markdown table, with each typed value as a CSV export renders it. `--verify` is refused; see [Limits of Markdown tables](#limits-of-markdown-tables).

### avro-to-markdown

An Avro file (`.avro`) as a Markdown table, with each typed value as a CSV export renders it. `--verify` is refused; see [Limits of Markdown tables](#limits-of-markdown-tables).

### bson-to-markdown

A BSON file (`.bson`) as a Markdown table, with each typed value as a CSV export renders it. `--verify` is refused; see [Limits of Markdown tables](#limits-of-markdown-tables).

### cbor-to-markdown

A CBOR file (`.cbor`) as a Markdown table, with each typed value as a CSV export renders it. `--verify` is refused; see [Limits of Markdown tables](#limits-of-markdown-tables).

### dbf-to-markdown

A dBase or FoxPro table (`.dbf`) as a Markdown table, with each typed value as a CSV export renders it. `--verify` is refused; see [Limits of Markdown tables](#limits-of-markdown-tables).

### fwf-to-markdown

Fixed-width text (`.fwf`, `.dat`) as a Markdown table. `--fixed-widths` is required, because a file without a layout is refused: see [Fixed-width text](formats/tabular/dbf-fixed-width.md#fixed-width-text). `--verify` is refused; see [Limits of Markdown tables](#limits-of-markdown-tables).

### geojson-to-markdown

A GeoJSON file (`.geojson`, and `.json` by content) as a Markdown table, one row per feature, with the geometry as text in the first column. Reading the format is beta too. `--verify` is refused; see [Limits of Markdown tables](#limits-of-markdown-tables). What the reader refuses is in [Geodata refusals and limits](formats/tabular/geodata.md#geodata-refusals-and-limits).

### geopackage-to-markdown

A GeoPackage (`.gpkg`) as a Markdown table, one row per feature, with the geometry as text in the first column. Reading the format is beta too. The first feature table is written unless `--table` chooses another. When others are left out, a `sheetChosen` note says so, and `--fail-on-loss` refuses the conversion. `--verify` is refused; see [Limits of Markdown tables](#limits-of-markdown-tables). What the reader refuses is in [GeoPackage](formats/tabular/geodata.md#geopackage-gpkg).

### gpx-to-markdown

A GPX file (`.gpx`) as a Markdown table, with the geometry as text in the first column. Reading the format is beta too. The first of `waypoints`, `routes`, `tracks` and `track_points` that has rows is written unless `--table` chooses another. When others are left out, a `sheetChosen` note says so, and `--fail-on-loss` refuses the conversion. `--verify` is refused; see [Limits of Markdown tables](#limits-of-markdown-tables). What the reader refuses is in [Geodata refusals and limits](formats/tabular/geodata.md#geodata-refusals-and-limits).

### html-tables-to-markdown

A table of an HTML page as a Markdown table. `--from html-tables` is required, and a file input also needs `-o` or `--output-dir`; without `--from`, an `.html` page is converted as a document. The first table is written unless `--table` chooses another. When others are left out, a `sheetChosen` note says so, and `--fail-on-loss` refuses the conversion. `--verify` is refused; see [Limits of Markdown tables](#limits-of-markdown-tables).

### icalendar-to-markdown

A calendar (`.ics`, `.ical`, `.icalendar`) as a Markdown table. The first of `events`, `todos` and `journals` that the file holds is written unless `--table` chooses another. When others are left out, a `sheetChosen` note says so, and `--fail-on-loss` refuses the conversion. `--verify` is refused; see [Limits of Markdown tables](#limits-of-markdown-tables).

### json-to-markdown

A JSON file (`.json`) as a Markdown table, with each typed value as a CSV export renders it. A `.json` file that holds GeoJSON is read as [GeoJSON](#geojson-to-markdown). `--verify` is refused; see [Limits of Markdown tables](#limits-of-markdown-tables).

### jsonl-to-markdown

A JSON Lines file (`.jsonl`, `.ndjson`) as a Markdown table, with each typed value as a CSV export renders it. `--verify` is refused; see [Limits of Markdown tables](#limits-of-markdown-tables).

### kml-to-markdown

A KML file (`.kml`) as a Markdown table, with the geometry as text in the first column. Reading the format is beta too. `--verify` is refused; see [Limits of Markdown tables](#limits-of-markdown-tables). What the reader refuses is in [Geodata refusals and limits](formats/tabular/geodata.md#geodata-refusals-and-limits).

### kmz-to-markdown

A KMZ archive (`.kmz`) as a Markdown table, with the geometry as text in the first column. Reading the format is beta too. `--verify` is refused; see [Limits of Markdown tables](#limits-of-markdown-tables). What the reader refuses is in [Geodata refusals and limits](formats/tabular/geodata.md#geodata-refusals-and-limits).

### msgpack-to-markdown

A MessagePack file (`.msgpack`, `.mpk`) as a Markdown table, with each typed value as a CSV export renders it. `--verify` is refused; see [Limits of Markdown tables](#limits-of-markdown-tables).

### ods-to-markdown

A sheet of an OpenDocument spreadsheet (`.ods`) as a Markdown table. The first visible sheet is written unless `--sheet` chooses another. When others are left out, a `sheetChosen` note says so, and `--fail-on-loss` refuses the conversion. Cells hold values, never display formatting. `--verify` is refused; see [Limits of Markdown tables](#limits-of-markdown-tables).

### orc-to-markdown

An ORC file (`.orc`) as a Markdown table, with each typed value as a CSV export renders it. `--verify` is refused; see [Limits of Markdown tables](#limits-of-markdown-tables).

### parquet-to-markdown

A Parquet file (`.parquet`) as a Markdown table, with each typed value as a CSV export renders it. `--verify` is refused; see [Limits of Markdown tables](#limits-of-markdown-tables).

### psv-to-markdown

A pipe-separated file (`.psv`) as a Markdown table. The values stay as written, and a pipe inside a value is escaped. With `--no-header` the columns are `column_1` and so on. `--verify` is refused; see [Limits of Markdown tables](#limits-of-markdown-tables).

### shapefile-to-markdown

A Shapefile bundle (`.shp` with its `.shx` and `.dbf`) as a Markdown table, one row per feature, with the geometry as text in the first column. Reading the format is beta too. A bundle without its `.shx` or `.dbf` is refused. `--verify` is refused; see [Limits of Markdown tables](#limits-of-markdown-tables). What the reader refuses is in [Shapefile bundles](formats/tabular/geodata.md#shapefile-bundles-shp).

### sqlite-to-markdown

A table of a SQLite database (`.db`, `.sqlite`, `.sqlite3`) as a Markdown table. The first table is written unless `--table` chooses another. When others are left out, a `sheetChosen` note says so, and `--fail-on-loss` refuses the conversion. `--verify` is refused; see [Limits of Markdown tables](#limits-of-markdown-tables).

### stata-to-markdown

A Stata data file (`.dta`) as a Markdown table, with each typed value as a CSV export renders it. `--verify` is refused; see [Limits of Markdown tables](#limits-of-markdown-tables).

### tsv-to-markdown

A TSV file (`.tsv`) as a Markdown table. The values stay as written, so `00123` keeps its zeros. With `--no-header` the columns are `column_1` and so on. `--verify` is refused; see [Limits of Markdown tables](#limits-of-markdown-tables).

### vcard-to-markdown

A contact file (`.vcf`, `.vcard`) as a Markdown table, one row per contact. `--verify` is refused; see [Limits of Markdown tables](#limits-of-markdown-tables).

### xls-to-markdown

A sheet of a legacy Excel workbook (`.xls`) as a Markdown table. The first visible sheet is written unless `--sheet` chooses another. When others are left out, a `sheetChosen` note says so, and `--fail-on-loss` refuses the conversion. Cells hold values, never display formatting. `--verify` is refused; see [Limits of Markdown tables](#limits-of-markdown-tables).

### xlsb-to-markdown

A sheet of an Excel binary workbook (`.xlsb`) as a Markdown table. The first visible sheet is written unless `--sheet` chooses another. When others are left out, a `sheetChosen` note says so, and `--fail-on-loss` refuses the conversion. Cells hold values, never display formatting. `--verify` is refused; see [Limits of Markdown tables](#limits-of-markdown-tables).

### xlsx-to-markdown

A sheet of an Excel workbook (`.xlsx`, `.xlsm`, `.xltx`, `.xltm`, `.xlam`) as a Markdown table. The first visible sheet is written unless `--sheet` chooses another. When others are left out, a `sheetChosen` note says so, and `--fail-on-loss` refuses the conversion. Cells hold values, never display formatting. `--verify` is refused; see [Limits of Markdown tables](#limits-of-markdown-tables).

### xml-to-markdown

An XML file of repeated records (`.xml`) as a Markdown table. When the children of the root element are not all the same element, the file is refused unless `--record` names the record element; see [Choosing the record element](formats/tabular/xml.md#choosing-the-record-element). `--verify` is refused; see [Limits of Markdown tables](#limits-of-markdown-tables).

### xpt-to-markdown

A SAS transport file (`.xpt`, version 5) as a Markdown table. Reading the format is beta too. The first member is written unless `--table` chooses another. When others are left out, a `sheetChosen` note says so, and `--fail-on-loss` refuses the conversion. `--verify` is refused; see [Limits of Markdown tables](#limits-of-markdown-tables). What the reader refuses is in [SAS refusals and limits](formats/tabular/stata-sas.md#sas-refusals-and-limits).

## PDF tables and PDF to EPUB

These routes read a PDF with the semantic import, which finds tables and text by rules about their position on the page. The table routes write the detected tables to a data file or a workbook, and the EPUB route writes the text as a book.

The routes are beta because the import is heuristic. They leave beta when they meet the [graduation checklist](#graduating-a-route-to-stable).

### Limits of PDF table detection

[Detection limits](formats/documents/pdf-conversion.md#detection-limits) gives the full rules, the detection rate and the misses. Detection runs in two steps:

1. Text alignment. A table is a run of consecutive rows whose cells sit on the same column positions. A row can have empty cells, and a page can hold several tables. Single full-width lines around a table are kept as paragraphs. Any other row of several cells refuses the page, apart from the exceptions in the full rules, such as clear prose columns.
2. Ruling lines. A grid of ruling lines becomes a table on a page where the alignment rule finds none, or where it joins several ruled tables into one.

| In the PDF | Result |
|---|---|
| No table | Refused with `no-table-detected` |
| Encrypted or malformed file | Refused |
| Only scanned pages | Refused |
| A scanned page that is one full-page JPEG, beside pages with a table | No table is found on it, so its content is missing. Some other scans refuse the whole file ([page fallbacks](formats/documents/pdf-layout.md#page-fallbacks)) |
| Text, pictures and anything else outside a table | Not written |
| Merged header or nested table | The PDF is refused as side-by-side text |
| Table continued on the next page | Two tables |
| Rotated page, or a table with two rows | Written with low confidence and named in a `pdfTablesLowConfidence` note |

`--fail-on-loss` refuses every route of this section before it starts, whether or not anything would be lost; see [Document conversions](notes.md#document-conversions).

Every cell is text. The table routes have been exercised on Linux only, and their output has not been opened in Microsoft Excel.

### One PDF table per file

The routes to CSV, TSV, PSV, JSON, JSONL, Parquet and Arrow write one table per file, with text columns named `c1`, `c2` and so on. [PDF tables to other formats](formats/documents/pdf-conversion.md#pdf-tables-to-csv-tsv-psv-json-jsonl-parquet-arrow-and-ods-beta) gives the file names and notes.

| Option | Tables written |
|---|---|
| none | The first table. The `pdfTablesDetected` note says how many were detected |
| `--table N` or `--table p3-t1` | That table, by its index from 0 or its name |
| `--table all` | Every table, one file each. It cannot be combined with `-o` |

### pdf-to-csv

One detected table of a PDF as a text-only CSV file with the columns `c1`, `c2` and so on. The first table is written unless `--table` chooses another or `all`; see [One PDF table per file](#one-pdf-table-per-file). A PDF with no table, a scanned or encrypted PDF, and a PDF with a merged header or a nested table are refused; see [Limits of PDF table detection](#limits-of-pdf-table-detection).

### pdf-to-tsv

One detected table of a PDF as a text-only TSV file with the columns `c1`, `c2` and so on. The first table is written unless `--table` chooses another or `all`; see [One PDF table per file](#one-pdf-table-per-file). A PDF with no table, a scanned or encrypted PDF, and a PDF with a merged header or a nested table are refused; see [Limits of PDF table detection](#limits-of-pdf-table-detection).

### pdf-to-psv

One detected table of a PDF as a text-only PSV file with the columns `c1`, `c2` and so on. The first table is written unless `--table` chooses another or `all`; see [One PDF table per file](#one-pdf-table-per-file). A PDF with no table, a scanned or encrypted PDF, and a PDF with a merged header or a nested table are refused; see [Limits of PDF table detection](#limits-of-pdf-table-detection).

### pdf-to-json

One detected table of a PDF as a text-only JSON file with the columns `c1`, `c2` and so on. The first table is written unless `--table` chooses another or `all`; see [One PDF table per file](#one-pdf-table-per-file). A PDF with no table, a scanned or encrypted PDF, and a PDF with a merged header or a nested table are refused; see [Limits of PDF table detection](#limits-of-pdf-table-detection).

### pdf-to-jsonl

One detected table of a PDF as a text-only JSONL file with the columns `c1`, `c2` and so on. The first table is written unless `--table` chooses another or `all`; see [One PDF table per file](#one-pdf-table-per-file). A PDF with no table, a scanned or encrypted PDF, and a PDF with a merged header or a nested table are refused; see [Limits of PDF table detection](#limits-of-pdf-table-detection).

### pdf-to-parquet

One detected table of a PDF as a text-only Parquet file with the columns `c1`, `c2` and so on. The first table is written unless `--table` chooses another or `all`; see [One PDF table per file](#one-pdf-table-per-file). A PDF with no table, a scanned or encrypted PDF, and a PDF with a merged header or a nested table are refused; see [Limits of PDF table detection](#limits-of-pdf-table-detection).

### pdf-to-arrow

One detected table of a PDF as a text-only Arrow IPC file with the columns `c1`, `c2` and so on. The first table is written unless `--table` chooses another or `all`; see [One PDF table per file](#one-pdf-table-per-file). A PDF with no table, a scanned or encrypted PDF, and a PDF with a merged header or a nested table are refused; see [Limits of PDF table detection](#limits-of-pdf-table-detection).

### pdf-to-ods

The detected tables of a PDF as an OpenDocument workbook. Without `--table`, every table becomes one text-only sheet named `p<page>-t<order>`, as in [pdf-to-xlsx](#pdf-to-xlsx), with no header row. With `--table`, each file holds one table with the columns `c1`, `c2` and so on; see [One PDF table per file](#one-pdf-table-per-file). A PDF with no table, a scanned or encrypted PDF, and a PDF with a merged header or a nested table are refused; see [Limits of PDF table detection](#limits-of-pdf-table-detection).

### pdf-to-epub

The text of a PDF as a reflowable EPUB 3 book. The route uses the same EPUB writer as the other document routes, and it is beta because it inherits the heuristic import. [PDF to EPUB](formats/documents/pdf-conversion.md#pdf-to-epub---to-epub-beta) gives the title, chapter and metadata rules.

- Columns, headers, footers, page numbers, coordinates, font sizes and pagination are not reproduced.
- Image-only pages and drawings are left out and counted.
- An encrypted PDF, one with active or external content, and one without text, such as a scan, are refused. Iqleb does not run OCR.
- A PDF is refused when one of its pages has text side by side that forms neither a detected table nor clear prose columns, such as a table with a merged header.

### pdf-to-xlsx

Every detected table of a PDF as one text-only sheet of an Excel workbook, named `p<page>-t<order>`. [PDF tables to XLSX](formats/documents/pdf-conversion.md#pdf-tables-to-xlsx-beta) describes the cells and the report.

- A PDF with no table is refused with `no-table-detected`. Scanned, encrypted and malformed PDFs are refused, and so is one with a merged header or a nested table; see [Limits of PDF table detection](#limits-of-pdf-table-detection).
- `--table` is refused, because the workbook always holds every table. To get one table, convert to another output; see [One PDF table per file](#one-pdf-table-per-file).
- A table continued on the next page is two sheets.
- The Linux menus label each input separately. Thunar and Dolphin list `to Excel (beta)` only for the inputs whose route to XLSX is beta (PDF, XPT and the geodata inputs) and a plain `to Excel` for the rest. Nautilus names the script beta only when every input is beta. The desktop app labels a target as beta from the route of the file that is open.

## Archives

This family covers two archive inputs, Windows cabinets (`.cab`) and ISO 9660 disc images (`.iso`). Both are repacked as ZIP, TAR, TAR.GZ or 7z, and neither is written.

| Input | Why it is beta | What ends the beta |
|---|---|---|
| CAB | The patent position of the cabinet format is not confirmed from a primary source | The project owner's decision on the patent record, and the [graduation checklist](#graduating-a-route-to-stable) |
| ISO 9660 | The reader is new. It was tested only with images from `xorriso`, `genisoimage` and Windows IMAPI2 and with hand-built hostile images, not with Windows installation media | The [graduation checklist](#graduating-a-route-to-stable) |

The check of Microsoft's patent map for CAB is [recorded](formats/archives/formats-and-routes.md#why-cab-is-beta-and-input-only): the map lists no patent for [MS-MCI] and has no entry for a cabinet format. No patent license for the container was found. If a later map names a patent, the CAB routes become unsupported.

[CAB and ISO 9660](formats/archives/formats-and-routes.md#cab-and-iso-9660-inputs-only-beta) describes both readers. Entry names, links, size limits and refusals follow the [archive rules](formats/archives/entries-limits-and-testing.md#limits-and-refusals).

### CAB limits

These limits apply to every route from a `.cab` file:

- Only cabinets whose folders are stored or use MSZIP compression are read. LZX and Quantum cabinets are refused by name.
- A cabinet that is one part of a spanned set is refused by name. Join the set first.

### ISO 9660 limits

These limits apply to every route from an `.iso` file:

- Rock Ridge, Joliet and plain ISO 9660 names are read. An `archiveIsoNames` note says which name set was used.
- A disc image that holds only a UDF file system is refused. An image that holds both file systems is read through ISO 9660, with an `archiveUdfNotRead` note that `--fail-on-loss` refuses.
- An image with an interleaved file is refused.
- Only the first session of a multi-session disc is read. Later sessions are not detected, so no note reports them.

### cab-to-zip

Windows cabinet (`.cab`) to ZIP. Only stored and MSZIP cabinets are read: LZX and Quantum cabinets and spanned sets are refused by name. The route is beta because no patent license for the container was found; see [Archives](#archives) for the check and [CAB limits](#cab-limits).

### cab-to-tar

Windows cabinet (`.cab`) to TAR. Only stored and MSZIP cabinets are read: LZX and Quantum cabinets and spanned sets are refused by name. See [CAB limits](#cab-limits).

### cab-to-targz

Windows cabinet (`.cab`) to TAR.GZ. Only stored and MSZIP cabinets are read: LZX and Quantum cabinets and spanned sets are refused by name. See [CAB limits](#cab-limits).

### cab-to-7z

Windows cabinet (`.cab`) to 7z. Only stored and MSZIP cabinets are read: LZX and Quantum cabinets and spanned sets are refused by name. See [CAB limits](#cab-limits).

### iso-to-zip

ISO 9660 disc image (`.iso`) to ZIP. UDF-only images and images with interleaved files are refused, and only the first session of a multi-session disc is read. See [ISO 9660 limits](#iso-9660-limits).

### iso-to-tar

ISO 9660 disc image (`.iso`) to TAR. UDF-only images and images with interleaved files are refused, and only the first session of a multi-session disc is read. See [ISO 9660 limits](#iso-9660-limits).

### iso-to-targz

ISO 9660 disc image (`.iso`) to TAR.GZ. UDF-only images and images with interleaved files are refused, and only the first session of a multi-session disc is read. See [ISO 9660 limits](#iso-9660-limits).

### iso-to-7z

ISO 9660 disc image (`.iso`) to 7z. UDF-only images and images with interleaved files are refused, and only the first session of a multi-session disc is read. See [ISO 9660 limits](#iso-9660-limits).

## Presentations

This family covers PowerPoint decks (`.pptx`, `.ppsx` slide shows and `.potx` templates) and OpenDocument presentations (`.odp` and the flat `.fodp`) to PDF, PNG and JPEG, and PDF documents and OpenDocument presentations to PowerPoint. [Presentation formats](formats/presentations.md) describes the readers and the writer.

All routes are beta because the primary sources on the file formats and the bundled fonts are not recorded, and because the fidelity of the drawn slides has been measured on Linux only. The beta ends when all of these conditions are met:

- The primary-source check, which is open, records Microsoft's Open Specification Promise for Office Open XML, the Ecma-376 patent statement, the OASIS statements on intellectual property for ODF, and the metric compatibility and licenses of the fonts that the [presentation rendering decision](../architecture/decisions/presentation-rendering.md#rechecks) lists. A route whose source contradicts that decision becomes unsupported.
- The [fidelity thresholds](../architecture/slide-rendering.md#fidelity-measurement) are met on Windows, macOS and Linux. This condition comes first: a release lists the routes, even as beta, only after it is met.
- The routes meet the [graduation checklist](#graduating-a-route-to-stable).

All of these routes have been exercised on Linux only.

| Routes | Shared limits |
|---|---|
| PPTX to PDF, PNG and JPG | [Limits of drawn slides](#limits-of-drawn-slides) |
| ODP to PDF, PNG and JPG | [Limits of drawn slides](#limits-of-drawn-slides) and [ODP reading limits](#odp-reading-limits) |
| PPTX and ODP to PNG and JPG | Also [Limits of slide images](#limits-of-slide-images) |
| ODP to PPTX | [ODP reading limits](#odp-reading-limits) and [odp-to-pptx](#odp-to-pptx) |
| PDF to PPTX | [pdf-to-pptx](#pdf-to-pptx) |

### Limits of drawn slides

These limits apply to every route from a deck to PDF, PNG or JPEG. One renderer draws the slides for all of them; its [contract](../architecture/slide-rendering.md) has the details.

#### Objects on a slide

Only 17 preset shapes, the [custom paths that the reader supports](formats/presentations.md#path-geometry), lines, PNG and JPEG pictures, tables and groups are drawn.

| Content | What happens | Note |
|---|---|---|
| Chart, SmartArt, OLE object, media, ink, 3D model, EMF or WMF picture, any other picture format, a picture that cannot be decoded, a shape with any other geometry | Drawn as a gray hatched box labeled with its kind. A shape keeps its text | `slideObjectsUnsupported`, by slide number |
| Group fills, pattern fills other than the hatch presets, gradient, hatch and picture fills that could not be read or decoded, picture backgrounds of a layout or master | Drawn as no fill | `slideContentNotDrawn` |
| Animations, transitions, speaker notes, comments | Not drawn | `slideContentNotDrawn` |
| Table cell fills other than solid and gradient (PPTX) or other than solid (ODP) | Dropped | `slideContentNotDrawn`, except a fill that comes from a table style |

`--fail-on-loss` refuses both notes. Notes pages and handouts are not rendered.

Hidden slides are written as authored and named in a `hiddenSlidesIncluded` note. No option skips them.

#### Gradients, tables and text details

- Gradient fills are drawn on shapes, on slide, layout and master backgrounds and on PPTX table cells. They can be linear or path gradients with up to 16 stops, and theme colors are resolved. Color transforms on a stop (tint, shade, luminance) are not applied.
- A rectangular or shape-following path gradient is drawn circular and listed in `slideContentNotDrawn`.
- Table grid widths, row heights and cell fills are drawn.
- A PPTX table style is read when the deck defines it or when it is the default Medium Style 2 Accent 1. This covers its solid fills, borders and text colors. Other built-in styles that the deck does not define are not read.
- Picture crop, superscript and subscript are drawn. Tab stops are drawn with left alignment only, and other tab stops are listed in `slideContentNotDrawn`.

#### Fonts in drawn slides

The fonts are a fixed table, never the fonts of the computer:

| Font in the deck | Drawn with |
|---|---|
| Calibri, Calibri Light | Carlito |
| Arial, Helvetica | Arimo |
| Any other | The Noto Sans chain (Latin, Greek, Cyrillic, Arabic, Hebrew) |

- Each substitution is listed with its slides in a `slideFontsSubstituted` note, because line breaks can differ. The note is not a loss.
- Bold or italic without a bundled face is never synthesized. It is listed in `slideContentNotDrawn`.
- Characters that no bundled face covers (CJK, Hangul, emoji) print as a box and are reported in a `missingGlyphs` note, which `--fail-on-loss` refuses.

#### Size limits of drawn slides

The conversion is refused when a deck exceeds one of these limits:

| Limit | Value |
|---|---|
| Slides | 5,000 |
| Objects on one slide | 20,000 (for ODP, 5,000 shapes on one page) |
| Slide text | 16 MiB |
| Characters in one paragraph | 1,000,000 |
| Glyphs | 8,000,000 |
| One picture | 50,000,000 pixels |
| Slide side | 14,400 pt |

The [package checks](formats/presentations.md#package-and-xml-safety) also refuse a PowerPoint deck for their own size limits, active content, external resources or encryption; for OpenDocument files, see [ODP reading limits](#odp-reading-limits). Nothing is truncated. A refusal or a cancellation leaves the source and an existing destination as they were.

Macro-enabled decks (`.pptm`, `.ppsm`, `.potm`) are recognized only to be refused, with `active-content`.

### Limits of slide images

These limits apply to the PNG and JPEG routes from a deck, in addition to the [limits of drawn slides](#limits-of-drawn-slides). See [Converting slides to images](formats/presentations.md#converting-slides-to-images-beta).

- Each image holds one slide. `--page` selects it:

  | Option | Result |
  |---|---|
  | No `--page` | The first slide, with a `slideChosen` note |
  | `--page N` | Slide N + 1 |
  | `--page all` | Every slide, as `deck-001.png`, `deck-002.png` and so on |

- `--dpi` sets the resolution, from 36 to 600 with a default of 96.
- A slide over 16,384 pixels on a side or 100 million pixels, a `--page all` run over the [limits](formats/presentations.md#converting-slides-to-images-beta) of 10,000 files and 32 GiB of output or a resolution outside the range is refused before any file is written. The message names the limit.
- The output is sRGB with the profile embedded, on opaque white.
- A failed or canceled `--page all` run removes the images that it wrote. Files that existed before the run are never removed. `--keep-partial` keeps the slides already written; each one is complete.
- Macro-enabled decks are listed by the file pickers but refused by name with `active-content` before the conversion starts.

The desktop app works the same way through “Convert every slide” and “Keep the slides already written if the run fails or is cancelled”, with these differences:

- It follows the numbered-name rule of the app: when `deck-001.png` is taken, it writes `deck-001-1.png`. The command line refuses the collision instead.
- It shows `slideChosen` only when a single slide was converted.

### ODP reading limits

These limits apply to every route from `.odp` and `.fodp` files. The mapping is in [OpenDocument presentations](formats/presentations.md#opendocument-presentations-beta).

- Gradient, hatch and bitmap fills that could not be read, geometry other than the 17 preset shapes, lines and the [paths that the reader supports](formats/presentations.md#path-geometry), charts, embedded objects, media, animations and transitions are not reproduced. Each is listed by slide in a loss note.
- A table cell keeps only a solid fill.
- An `.odp` package that holds macros or scripts (`Basic/`, `Scripts/`) or is encrypted is refused. A file with a document type declaration is refused.
- Macros inside a flat `.fodp` file do not refuse the file. They are ignored and never run.
- A linked picture is never fetched or opened. It is treated as an unsupported object. Nothing in the file is run.
- A page with more than 5,000 shapes is refused. The [package rules](formats/presentations.md#odp-safety-and-limits) list the other limits of the reader.

The reader was tested with LibreOffice Impress 24 output, converted from PowerPoint decks, and with hand-written packages. No Google Slides export and no OpenOffice 1.x or 2.x deck was tested.

### pptx-to-pdf

PowerPoint deck (`.pptx`, `.ppsx` slide show and `.potx` template) to PDF: one page per slide, each the size of its slide. Charts, SmartArt, media and other unsupported objects become labeled gray boxes, animations, transitions and speaker notes are left out, and macro-enabled decks are refused. [Limits of drawn slides](#limits-of-drawn-slides) lists everything that is replaced, left out or refused, and [Printing a deck to PDF](formats/presentations.md#printing-a-deck-to-pdf-beta) has the rules of the route.

#### Deck to PDF rules

These rules apply to `pptx-to-pdf` and `odp-to-pdf`:

- Text stays real text. Font subsets are embedded and a Unicode map is written, so the PDF is searchable and selectable. Right-to-left lines are marked, so Arabic and Hebrew extract in logical order.
- Hyperlinks (`http`, `https`, `mailto`) become link annotations over the text. The deck title and author fill the PDF information.
- No creation date is written, so identical input gives identical bytes.
- PDF/A and tagged PDF are not claimed.
- A PDF over 9,999,999,999 bytes is refused.
- A `--page-size` other than `original`, a non-zero `--margin` and `--verify` are refused: the page is always the slide, and PDF output cannot be verified.
- Progress is reported per slide.

### pptx-to-png

PowerPoint deck (`.pptx`, `.ppsx` and `.potx`) to PNG, one image per slide. Without `--page`, only the first slide is written; `--page all` writes every slide. Charts, SmartArt, media and other unsupported objects become labeled gray boxes, and macro-enabled decks are refused. See [Limits of slide images](#limits-of-slide-images) and [Limits of drawn slides](#limits-of-drawn-slides).

### pptx-to-jpg

PowerPoint deck (`.pptx`, `.ppsx` and `.potx`) to JPEG, one image per slide. Without `--page`, only the first slide is written; `--page all` writes every slide. Charts, SmartArt, media and other unsupported objects become labeled gray boxes, and macro-enabled decks are refused. `--quality` sets the JPEG quality, and `--max-size` is refused. See [Limits of slide images](#limits-of-slide-images) and [Limits of drawn slides](#limits-of-drawn-slides).

### pdf-to-pptx

PDF document to PowerPoint (`.pptx`): one slide per page, each the size of its page, built from the positioned text and pictures of the page. The route is beta until the primary-source check that [Presentations](#presentations) describes is done. The rules are in [Converting PDF to PowerPoint](formats/presentations.md#converting-pdf-to-powerpoint-beta).

What the result holds:

- The text and pictures of each page are at their positions. No master, layout, placeholder or editable structure is recovered, and a `pdfSlidesPositioned` note says so on every conversion.
- Text carries the font of the PDF by name only, because no font is embedded. It also carries bold, italic and an RGB fill color, and its size comes from the line height. See [Fonts and colors](formats/presentations.md#fonts-and-colors-in-pdf-to-pptx).
- Text boxes are 25 percent wider than the measured text, so a wider substituted font does not wrap.
- Text side by side is kept. A two-column article becomes separate boxes, the left column first. The other [PDF routes](formats/documents/pdf-conversion.md) refuse a page whose side-by-side text forms neither a detected table nor clear prose columns.
- Vector drawings, shadings and other painting are not reproduced. No region is turned into a picture, because [PDF page rendering](../architecture/decisions/pdf-page-rendering.md) is unsupported. A `pdfGraphicsNotReproduced` note counts the pages. It is a loss, which `--fail-on-loss` refuses before anything is written.

What is refused:

- An encrypted or malformed PDF, and one with active or external content, as in the other PDF routes. A scanned page is not refused: it becomes a full-page picture, and no text is recognized in it.
- Pages of different sizes, because a deck has one slide size, and rotated pages. Nothing is rescaled or rotated.
- More than 5,000 pages, more than 20,000 objects on one page, a package over 512 MiB, or a page outside 1 to 56 inches.

Nothing is truncated, and a refusal leaves an existing destination as it was.

PowerPoint, Keynote and Google Slides have not been exercised with the output. Iqleb's own PPTX reader reopens it, the tests check its structure, and LibreOffice and python-pptx opened one written deck ([record](../engineering/deck-interop.md#what-iqleb-writes)). A manual check in each application is not recorded yet.

### odp-to-pdf

OpenDocument presentation (`.odp` and the flat `.fodp`) to PDF: one page per slide, each the size of its slide. Charts, embedded objects and media become labeled gray boxes, and `.odp` files with macros or encryption are refused. A table cell fill that is not solid is dropped and listed in a note. See [Limits of drawn slides](#limits-of-drawn-slides), [ODP reading limits](#odp-reading-limits) and the [deck to PDF rules](#deck-to-pdf-rules).

### odp-to-png

OpenDocument presentation (`.odp` and `.fodp`) to PNG, one image per slide. Without `--page`, only the first slide is written; `--page all` writes every slide. Charts, embedded objects and media become labeled gray boxes, and `.odp` files with macros or encryption are refused. See [Limits of slide images](#limits-of-slide-images), [Limits of drawn slides](#limits-of-drawn-slides) and [ODP reading limits](#odp-reading-limits).

### odp-to-jpg

OpenDocument presentation (`.odp` and `.fodp`) to JPEG, one image per slide. Without `--page`, only the first slide is written; `--page all` writes every slide. Charts, embedded objects and media become labeled gray boxes, and `.odp` files with macros or encryption are refused. `--quality` sets the JPEG quality, and `--max-size` is refused. See [Limits of slide images](#limits-of-slide-images), [Limits of drawn slides](#limits-of-drawn-slides) and [ODP reading limits](#odp-reading-limits).

### odp-to-pptx

OpenDocument presentation (`.odp` and `.fodp`) to PowerPoint (`.pptx`): one slide per page, each the size of its page. `.odp` files with macros or encryption are refused, as [ODP reading limits](#odp-reading-limits) lists. The rules are in [Converting ODP to PPTX](formats/presentations.md#converting-odp-to-pptx-beta).

| Content | What happens | Note |
|---|---|---|
| Geometry outside the supported subset | Written as a rectangle | `slideContentNotDrawn` |
| Speaker notes, comments, animations, transitions, table cell fills other than solid, and gradient, hatch and bitmap fills that could not be read | Not written | `slideContentNotDrawn` |
| Charts, embedded objects, media, and pictures that are linked, missing or in another format | Not written | `slideObjectsUnsupported` |

- Both notes list the content by slide, and `--fail-on-loss` refuses them.
- The decorations of a master page are drawn into each slide. The written masters carry no shapes, so editing a master in PowerPoint does not change the decorations.
- A deck with more than 5,000 slides or a slide outside 1 to 56 inches, or whose package would be over 512 MiB, is refused. [Writing a PowerPoint package](formats/presentations.md#writing-a-powerpoint-package) lists all limits of the writer.
- `--dpi` is refused, because a slide resolution does not apply to PPTX output. `--verify` is refused too.

PowerPoint, Keynote and Google Slides have not been exercised with the output. The only evidence that PowerPoint opens the file without a repair prompt is that Iqleb's own PPTX reader reopens it and that the tests check its structure. A manual check in each application is not recorded yet.

## Graduating a route to Stable

A route moves from Beta to Stable in one pull request that does three things:

1. Changes `Beta` to `Stable` in the route's `matrix_row!` row (see [Where the tier is declared](#where-the-tier-is-declared)).
2. Regenerates the generated files.
3. Removes the route's entry from its family section on this page.

The pull request records evidence for every item:

- [ ] Corpus pass: the route passes the [conformance corpus](../engineering/conformance-corpus.md) with no unexplained difference.
- [ ] Fuzz CPU-hours: the reader and the writer of the route have run under the fuzz targets for the agreed CPU-hours without a new crash, recorded in [`fuzz-runs.md`](../engineering/fuzz-runs.md). The budget is set only for the [routes between MP4, MOV, MKV and WebM](../engineering/video-hardening.md#beta-graduation-checklist): 60 clean minutes plus 8 clean hours for each target.
- [ ] Three operating systems: a manual test of the route on Windows, macOS and Linux, each recorded with its date and build, or an explicit note that names the platform that could not be run.
- [ ] No open P0 to P2 bugs: no open issue for the route has priority P0 (critical), P1 (high) or P2 (medium).
- [ ] Complete fidelity notes: every known representational change on the route has a documented note kind in [Conversion notes](notes.md) and in the format reference.

Some families have further conditions, such as the primary-source check. The family section states them.

Anyone can report a problem with a beta route through the channels in [Support](../../.github/SUPPORT.md). A report that raises a P0 to P2 bug blocks graduation until the bug is closed.

## Where the tier is declared

The `matrix_row!` rows in `core-formats/src/` are the only source of the tier. They are in `matrix.rs` and in the family files `archive.rs`, `audio.rs`, `font.rs`, `model.rs`, `presentation.rs`, `subtitle.rs` and `video.rs`.

Each row lists its outputs as `Output: Stable` or `Output: Beta`, so a route without a maturity does not compile. `cargo test -p iqleb-formats` also asserts that every route in `allowed_outputs` declares a maturity, and that the declared routes and the allowed outputs are the same list in the same order.

Every other surface reads that declaration:

| Surface | What it shows |
|---|---|
| `iqleb formats --json` | `formats[].maturity`, one entry per `allowedOutputs` value in the same order; see [`formats --json`](cli/json-schemas.md#formats---json) |
| `iqleb formats` | `<output> (beta)` in the allowed-outputs column |
| `iqleb convert` | One line on standard error per beta route per run; `maturity` on each converted `--json` result |
| Desktop target picker | `<name> (beta)` on the entry, and a notice per route until it is recorded as seen |
| Desktop result row | A "Beta" badge with a screen-reader sentence, on the single-file result |
| Windows Explorer menus (`src-tauri/src/shell`, `src-tauri/shell-ext`) | `(beta)` after the entry title when the route from any selected input to that target is beta |
| Thunar and Dolphin actions on Linux (`cargo xtask gen-linux-actions`) | A separate `(beta)` entry after the target, filtered to the inputs whose route is beta, beside the unmarked entry for the stable inputs |
| Nautilus scripts on Linux (`cargo xtask gen-linux-actions`) | The scripts cannot filter by input. The script name carries `(beta)` only when every input is beta; the notification carries it when the route of a selected file is beta |
| `src/formats.generated.ts` | `BETA_TARGETS`, from `cargo xtask gen-frontend-formats` |

The desktop `Maturity` type is in `src/ipc.generated.ts`, from `cargo xtask gen-ipc-contract`.

## Anchors for beta routes

Each beta route has a heading on this page whose slug is `<input>-to-<output>`, and the line that `convert` prints links to it. The two names are spelled as follows:

- The input is spelled as `iqleb formats` spells it, except `3gp` and `3g2`, which `iqleb formats` spells `threegp` and `threeg2`.
- The output is spelled as `--to` spells it, without dots: `targz` for `tar.gz`.

A pull request that registers a beta route adds its entry to the family section on this page, with the known limits and the fidelity notes of the route. A test in `cli/src/maturity/tests.rs` fails when a beta route has no such heading.
