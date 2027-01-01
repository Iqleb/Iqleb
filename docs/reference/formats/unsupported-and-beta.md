# Unsupported and beta formats

This page lists the formats that Iqleb does not convert, with the reason for each, and explains what a beta route is. `iqleb formats` lists every format and route that is available.

Most reasons follow from the [rules for choosing a dependency](../../engineering/dependency-policy.md#choosing-a-dependency). A statement about a license, patent or restriction that no primary source confirms counts as not free, so the format stays unsupported until a primary source confirms it. For images, PDF pages, audio, video and presentations, the linked decision pages hold the evidence and list what would reopen a format.

## Formats Iqleb does not convert, and why

### Images and pictures

Image codecs are pure Rust only: no helper process, no native library and no operating-system codec. The [image codec decision](../../architecture/decisions/image-codec-backends.md) holds the evidence for HEIC, AVIF, JPEG XL and JPEG 2000.

| Format | Reason |
|---|---|
| HEIC and HEIF | HEVC patent-pool claims. Every engine is copyleft, native, operating-system proprietary or unvetted. |
| AVIF | AV1 patent-pool claims (Sisvel, Access Advance). The encoder candidate also fails `cargo xtask deny`. |
| JPEG XL | A disputed Microsoft ANS patent claim. No covenant or ISO declaration was found. |
| JPEG 2000 | Its patent status rests on secondary sources, so it cannot be verified. |
| Camera RAW sensor data (DNG, CR2, CR3, NEF, ARW, ORF, RW2, RAF and the rest) | No specification fixes how sensor counts become pixels; see [Camera RAW sensor data](#camera-raw-sensor-data). |
| PDF to image | The page renderer chosen for this route does not meet every condition yet. The route is approved as beta but not implemented; the [PDF page rendering decision](../../architecture/decisions/pdf-page-rendering.md) lists the conditions. |

#### Camera RAW sensor data

Turning sensor counts into pixels needs demosaicing, white balance, a color matrix and a tone curve that no specification fixes. Any such pipeline is a fixed edit rather than a conversion, and the [product boundary](../../architecture/product-boundaries.md) does not allow edits.

Iqleb reads only the camera's own embedded preview, as a [beta input](images.md#camera-raw-preview-beta). The [embedded preview decision](../../architecture/decisions/camera-raw-embedded-preview.md) gives the reasons. These RAW files are refused:

| File | Refusal |
|---|---|
| `.arw`, `.rw2`, `.raf` or `.orf` | By name, with the reason above |
| Any other RAW file that is not registered | As an unrecognized extension |
| A registered RAW file whose preview is smaller than the picture | By camera model |

### Audio and video

Audio and video engines are in-process Rust only: no FFmpeg helper, no operating-system codec, no lossy encoder and no video codec. Video is stream-copy remux only. The [audio and video engine decision](../../architecture/decisions/media-engine.md) covers every row except free-format MP3.

| Format | Reason |
|---|---|
| AAC (AAC-LC, HE-AAC), raw ADTS (`.aac`) and AAC inside CAF | An active Via LA patent pool. The notice of the only candidate encoder says that patent licenses are not granted. An `.m4a` file that holds AAC is refused by name; only [M4A with ALAC](audio.md#m4a-alac) converts. AAC sound in a video can only be [copied into an M4A](video.md#video-to-audio) or a video container. |
| Opus | Known Vectis pool and Dolby claims, and no published Symphonia decoder. `.opus` is not a registered input, and an `.ogg` file that carries Opus is refused by name. |
| AMR | No qualifying engine. [VoiceAge](https://voiceage.com/Patent-Portfolio.html) lists its last AMR-WB patent family as ending in 2024 (read 2026-12-22); no such list was found for AMR-NB. |
| WMA, WMV and ASF | No qualifying engine. Microsoft formats are proprietary, and only reverse-engineered LGPL implementations exist. |
| H.264 and HEVC | Active patent pools, and no codec route is built. Packet copy inside a remux is the only handling. |
| VP8, VP9 and AV1 | Known pool claims and no qualifying codec crate. Packet copy inside a remux is the only handling. |
| AVI | No qualifying demuxer. |
| FLV and OGV | No qualifying engine. The license of the FLV specification is unread, and OGV needs Theora. |
| MPEG-TS and MPEG-PS output | Writing transport or program streams is not offered; it is a possible addition if there is demand. [Reading them](video.md#mpeg-transport-and-program-streams) is beta. |
| MP3 encode | The available encoders are LGPL and are never linked, and a clean-room encoder is not small. [MP3 decode](audio.md#mp3-input) is beta. |
| Vorbis encode | No qualifying engine: the candidate wraps compiled C, and its builds on systems other than Linux were not exercised. [Vorbis decode](audio.md#ogg-vorbis) is beta. |
| WavPack and Monkey's Audio | No candidate qualified on 2026-10-25: the nearest crates are too narrow, too new or lack a required notice. The [WavPack project](https://www.wavpack.com/) says that it avoids patented methods (read 2026-12-22); no such statement was read for Monkey's Audio. |
| Free-format MP3 (bitrate index 0) | Refused as `read-failed`, with "the file is a free-format MP3, which Iqleb does not read"; see [Free-format MP3](#free-format-mp3). |

#### Free-format MP3

Symphonia 0.6.1, the newest `symphonia-bundle-mp3` on crates.io, rejects bitrate index 0 itself, so no upstream support exists.

Rewriting each header to a standard bitrate index cannot work for every file. Iqleb computes the length of a frame from bitrate, rate and padding. The length of a free-format frame is set by the distance between sync words, and it need not equal the length for any standard index.

Free-format MP3 can be reconsidered when a Symphonia release reads free bitrates.

### Documents, decks, archives and data files

| Format | Reason |
|---|---|
| Pages, Numbers and Keynote | Apple has published no specification and no patent statement. The Rust readers found fail `cargo xtask deny` or bundle schemas with no provenance, and the native reader cannot be linked. The [presentation decision](../../architecture/decisions/presentation-rendering.md) covers Keynote. |
| Legacy PPT | The binary format needs a large parser for hostile input, and no maintained crate qualifies ([presentation decision](../../architecture/decisions/presentation-rendering.md)). Its patent terms can be read: the [Open Specification Promise](https://learn.microsoft.com/en-us/openspecs/dev_center/ms-devcentlp/1c24c7c8-28b0-4ce1-a47d-95fe1ff504bc) names [MS-PPT] (read 2026-12-22). |
| Legacy DOC (`.doc`) | The binary Word format is not DOCX, and no reader is built in. A reader needs its own [dependency, licensing and platform decision](../../architecture/document-formats/6-dependency-selection-gate.md#prerequisites-of-a-new-document-route). Save the document as DOCX with another tool, then convert it. |
| Outlook MSG (`.msg`) | An OLE container that is out of scope for mail import. No reader is built in. |
| RAR | No patent or clean-room provenance statement could be verified from a primary source. The readers found are copyleft, restricted, very young or native C. |
| DjVu | The one primary patent text read grants rights only to GPL-derived code, and the expiry of the patents is not confirmed. Google Patents shows [US 6,058,214](https://patents.google.com/patent/US6058214A/en) as expired on 2019-01-19 (read 2026-12-22), but it says that its status is not a legal conclusion. No patent office record was read, and no complete list of the DjVu patents was found. A decoder candidate is prepared. |
| XPS | Faithful pages depend on the page renderer that is unsupported (see PDF to image under [Images and pictures](#images-and-pictures)). Microsoft's [license page](https://learn.microsoft.com/en-us/previous-versions/windows/hardware/design/dn641614(v=vs.85)) can be read (2026-12-22): a royalty-free patent license to read, write and render, with a required source notice and a covenant not to sue for some companies. |
| Access (MDB, ACCDB) | Microsoft has published no specification, so no patent coverage can be shown. A reader written for Iqleb would be a large parser for hostile input. |
| SPSS (`.sav`, `.zsav`) | No Rust reader qualifies. [`ambers`](https://crates.io/crates/ambers) is permissive but dates from 2026-02-18, has one owner and is little used (read 2026-12-22). [`sav`](https://crates.io/crates/sav) is a vector library that does not read SPSS. C bindings are excluded, and a reader written for Iqleb would not be small. |
| Kindle (MOBI, AZW3, PRC) | No published specification or patent statement exists. The containers are known only by reverse engineering, so no primary source can confirm their patent status; the check of primary sources is open. DRM is never circumvented. Convert the book to EPUB with another tool, then convert the EPUB with Iqleb. |
| SAS (`.sas7bdat`) | The format is reverse-engineered, so no primary source can confirm its patent status. The one crate found has a single maintainer and memory-maps its input. |

### What an add-on can lift

An [add-on](../add-ons/README.md) is a separate program that you install and
enable yourself. Iqleb decides which conversions an add-on may do. They are the
only refusals on this page an add-on can lift. Iqleb does not contain these
formats and has no add-on to offer, and add-ons run
[only on some systems](../add-ons/README.md#use-an-add-on):

| Input | Outputs |
|---|---|
| HEIC and HEIF (`.heic`, `.heif`) | PNG, JPEG, BMP, TIFF, WebP |
| AAC (`.aac`) | WAV, AIFF, FLAC, MP3 |
| WAV, AIFF, FLAC, M4A, Ogg Vorbis | AAC (in `.m4a`), MP3 |
| MP3 | AAC (in `.m4a`) |

`iqleb formats` prints this list. Each route names the check its output must pass.
No route that Iqleb converts itself is in the list.

Without an installed add-on, or while add-ons are off, a `.heic`, `.heif` or
`.aac` input is refused with the kind `missing-addon`, and the message says why
Iqleb does not convert it itself. AAC or MP3 as the output, such as
`iqleb convert song.wav --to mp3`, is refused the same way.

### What Iqleb names

When a file of one of these formats is dropped, opened or given to the command
line, Iqleb names the format and the reason instead of reporting an
unrecognized extension. On the command line the error kind is
`unsupported-input`, for example
`'talk.ppt': Iqleb doesn't convert PPT. It isn't built in because no reader for PPT meets Iqleb's rules.`
HEIC and AAC get the [`missing-addon`](#what-an-add-on-can-lift) message there
instead. There are four reason categories:

| Reason category | Reason in the message | Formats named |
|---|---|---|
| `patent` | "{format} isn't confirmed free of patent claims." | HEIC and HEIF, AVIF, JPEG XL, JPEG 2000, AAC, Opus, DjVu, XPS |
| `would-edit-content` | "turning {format} sensor data into a picture means editing it, which Iqleb never does." | Camera RAW files with no registered reader (`.arw`, `.rw2`, `.raf`, `.orf`) |
| `no-qualifying-engine` | "no reader for {format} meets Iqleb's rules." | AMR, WMA, WMV, ASF, AVI, FLV, OGV, WavPack, Monkey's Audio, PPT, DOC, Outlook MSG, RAR, SPSS |
| `no-specification` | "{format} has no published specification." | Pages, Numbers, Keynote, Access, Kindle, SAS |

The `patent` category covers both a known claim (HEIC, AVIF, AAC, Opus) and a
patent status that could not be confirmed (JPEG XL, JPEG 2000, DjVu, XPS),
so the message never says that the format is patented.

Some extensions differ from the name of the format: `.jxl` is JPEG XL; `.jp2`,
`.j2k`, `.jpf` and `.jpx` are JPEG 2000; `.wv` is WavPack; `.ape` is Monkey's
Audio; `.key` is Keynote; `.djv` is DjVu; `.oxps` is XPS.

A format in the tables above whose extension a registered format already owns,
or which has no extension of its own, is not in this list. The screen in the
desktop app is described under
[Refusal block](../../design/components-controls-and-feedback/action-bar-and-progress.md#refusal-block).

## Beta routes

A route is an input format paired with an output format. A beta route works offline and runs normally. It is marked beta because it has known limits that are still being documented or closed.

[Beta routes](../beta-routes.md) lists every beta route with its limits and says what each family still needs to become stable:

- [Audio](../beta-routes.md#audio)
- [Sound from video files](../beta-routes.md#sound-from-video-files)
- [Video containers](../beta-routes.md#video-containers)
- [Images](../beta-routes.md#images)
- [SAS transport files](../beta-routes.md#sas-transport-files)
- [Geodata](../beta-routes.md#geodata)
- [Documents and mail](../beta-routes.md#documents-and-mail)
- [Fonts](../beta-routes.md#fonts)
- [3D models](../beta-routes.md#3d-models)
- [Tables to PDF](../beta-routes.md#tables-to-pdf)
- [Tables to Markdown](../beta-routes.md#tables-to-markdown)
- [PDF tables and PDF to EPUB](../beta-routes.md#pdf-tables-and-pdf-to-epub)
- [Archives](../beta-routes.md#archives)
- [Presentations](../beta-routes.md#presentations)

To report a problem with a beta route, see [Support](../../../.github/SUPPORT.md). Iqleb sends nothing itself: a report is only what you choose to submit.

## Implementation and tests

- The formats that Iqleb names are `KNOWN_UNSUPPORTED` in `core-formats/src/unsupported.rs`. Each entry holds the exact extensions, the name shown and one of the four reason categories. `cargo xtask gen-frontend-formats` writes the list into `src/formats.generated.ts`.
- `core-formats/tests/known_unsupported.rs` pins every entry (extensions, name and reason) and checks that no entry claims an extension that a registered input format owns.
- The conversions that an add-on may do are `ADDON_ROUTES` in `core-formats/src/addon.rs`.
- `core/src/audio/mp3/frame.rs` computes the length of an MP3 frame.

## Related

- [Product boundaries](../../architecture/product-boundaries.md) and the [families and routes decision](../../architecture/decisions/product-boundary-families-and-routes.md).
- [CI status and gates](../../ci.md).
