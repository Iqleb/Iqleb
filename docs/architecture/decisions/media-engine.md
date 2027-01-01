# Audio and video engine decision

This record states which engines read and write audio and video in Iqleb, which codecs and containers are supported, and the patent and license evidence behind each. It is not legal advice.

Status: accepted. Dated 2026-10-25. The crate, license and patent evidence comes from two independent analyses. Later findings carry their own dates. R1 and R2 are rechecks of the patent and license sources, and R3 is a check of the graduation checklist. [Recheck dates](#recheck-dates) gives the scope and result of each, and the later rechecks.

## Decision

Option A applies: in-process Rust only. Iqleb uses no FFmpeg helper, no operating-system codec, no lossy encoder and no video codec. Symphonia 0.6.1 is the approved library for demuxing and decoding, and Iqleb writes the small formats itself. Where the two analyses differ, the more conservative reading applies. [What the build contains](#what-the-build-contains) says which parts of Symphonia are used.

- The helper program is not selected. A separate process cures the license of H.264, HEVC, AAC and MP3 encoders but not their patents (rule 3), so no route needs it.
- Operating-system codecs are proprietary (rule 6) and excluded.
- Video is stream-copy remux only. Transcoding is unsupported.
- `symphonia` is approved in advance (rule 8) with `default-features = false`, enabling only the features a route needs. The `aac` feature stays off.
- These packages are not adopted: `vorbis_rs` and every other native-C wrapper (builds on systems other than Linux not exercised, patent statement unverified), `mp3lame-encoder`, `shine-rs`, `fdk-aac`, and the stale pure-Rust demuxers.

## Rules applied

The rule numbers in this record are those of [Choosing a dependency](../../engineering/dependency-policy.md#choosing-a-dependency). The license list is in [`deny.toml`](../../../deny.toml). The [product boundary](../product-boundaries.md) is offline conversion only.

- A statement that could not be confirmed from a primary source counts as not free.
- The environment in which the evidence was collected reached only crates.io, GitHub and raw GitHub files directly. Other pages were seen through search excerpts, which are marked below.
- Every change that implements a row saves a snapshot of each primary page it relies on.

## Options

MSRV is the minimum supported Rust version.

| Option | License (allowed by `deny.toml`?) | Patents | Size | Security surface | MSRV (repo 1.90.0), platforms | Verdict |
|---|---|---|---|---|---|---|
| A1 build in-house: WAV, AIFF, FLAC encoder, MP4 and MKV/WebM muxers | own | WAV and AIFF predate any live patent | WAV 120 to 300, AIFF 300, FLAC encoder 500 to 800, MP4 muxer 900 to 1,000, EBML muxer 700 lines (estimates) | safe Rust, fuzzable | pure Rust, all three | adopt |
| A2 Symphonia 0.6.1 | MPL-2.0 on all 15 crates, yes | per codec below | replaces about 55,000 to 58,000 lines | `forbid(unsafe_code)` in the codec and format crates inspected; `isomp4` has no `forbid` but no `unsafe` token; no native code; ships a fuzz crate | 1.85; pure Rust, all three | adopt |
| A3 single-purpose crates | see crate table | per codec | n/a | `vorbis_rs` and `opus` wrap C | see crate table | reject all |
| B packaged LGPL FFmpeg helper | LGPL-2.1+ with GPL-2+ parts; may not be linked into Iqleb or distributed with it (rule 5) | unchanged in a sidecar | per-OS builds, sandbox, notices | native code on hostile input | three builds | reject: fails rule 3 |
| C OS frameworks | proprietary | platform-licensed | n/a | closed | no Linux bundle | reject: rule 6 |
| D unsupported | n/a | n/a | 0 | none | n/a | adopt for the rows below |

### Crates evaluated (crates.io API, 2026-10-25)

| Crate | License | MSRV | Latest release | Finding |
|---|---|---|---|---|
| `symphonia` 0.6.1 and 14 sub-crates | MPL-2.0 | 1.85 | 2026-08-12 | adopt; no RustSec advisory in advisory-db (cloned 2026-10-25) |
| `vorbis_rs` 0.5.6 | BSD-3-Clause | 1.87 | 2026-07-30 | reject: compiled C (libvorbis, libogg), builds on systems other than Linux not exercised |
| `flac-codec` 1.3.3, `flac-bound` 0.5.0 | MIT/Apache-2.0, MIT | 1.88, none | 2026-08-26, 2024-11-05 | reject: low adoption, or libFLAC C code where about 500 in-house lines suffice |
| `flacenc` 0.5.1 | Apache-2.0 | none | 2025-12-18 | swap in for the in-house FLAC encoder only if its graph passes `cargo xtask deny` |
| `claxon`, `lewton` | Apache-2.0, MIT/Apache-2.0 | none | 2020, 2021 | reject: unmaintained; `claxon` has RUSTSEC-2018-0004 (patched) |
| `mp4-atom`, `re_mp4`, `mp4parse`, `mp4` | MIT/Apache-2.0, MIT, MPL-2.0, MIT | none, 1.92, none, none | 2026-10, 2026-07, 2023, 2023 | reject: extra graph, MSRV above 1.90.0, or no release in over three years |
| `matroska-demuxer`, `webm` | Zlib/MIT/Apache-2.0, MPL-2.0 | 1.70, none | 2026-08 | not adopted: Symphonia also reads MKV, and remux uses an in-house reader instead (see [Why remux uses in-house readers](#why-remux-uses-in-house-readers)); `webm` wraps C++ libwebm |
| `rav1e` 0.8.1 | BSD-2-Clause | 1.83 | 2025-06-16 | not adopted: encode only, nasm assembly, AV1 pool claims below, and `ravif` over it fails `cargo xtask deny` (`NCSA` license in `libfuzzer-sys`, per the image ADR) |
| `opus` 0.4.0, `opus-rs`, `opus-decoder` | MIT/Apache-2.0 or BSD-3-Clause | none to 1.85 | 2026 | reject: Opus unsupported |
| `mp3lame-encoder` 0.2.5, `shine-rs` 0.1.5 | LGPL-3.0, LGPL-2.0 | 1.65, none | 2026-08, 2026-09 | reject: copyleft, never linked |
| `fdk-aac` 0.8.0 | MIT wrapper over Fraunhofer FDK | none | 2025-09-25 | reject: the FDK NOTICE says patent licenses are not granted |
| `alac` 0.5.0 | MIT/Apache-2.0 | none | 2018-02-18 | reject: unmaintained |
| `ffmpeg-next`, `ac-ffmpeg`, `ffmpeg-sidecar` | WTFPL, MIT, MIT | none to 1.88 | 2025 to 2026 | reject: bind FFmpeg, which is option B |

Symphonia 0.6.1 only decodes and demuxes. It has no encoder, no muxer and no Opus decoder: the `symphonia-codec-opus` directory is in its repository, but the crate is not on crates.io, and [issue #8](https://github.com/pdeljanov/Symphonia/issues/8) of that project has been open since 2020-04-11. Source: its [README](https://github.com/pdeljanov/Symphonia/blob/v0.6.1/README.md), read 2026-10-25.

### Dependency evidence

Each analysis used a scratch crate outside the tree, `cargo-deny 0.20.2` with a copy of `deny.toml`, and `rust-version = 1.90.0` declared.

| Graph | Crates | Licenses | Result |
|---|---|---|---|
| `symphonia =0.6.1` with `aac alac flac isomp4 mkv mp3 ogg pcm vorbis wav aiff` (first analysis, the base of this record) | 30 | 15 MPL-2.0, 15 MIT or Apache-2.0 including one Zlib via `bytemuck` | no license, advisory, ban or source failure |
| The same without `aac` (second analysis) | 25 | none rejected | no license, advisory, ban or source failure |
| The same without `aac`, with `vorbis_rs =0.5.6` (second analysis) | 41 | MPL-2.0 for the Symphonia crates, and BSD-3-Clause plus MIT or Apache-2.0; none rejected | no license, advisory, ban or source failure |

- For the graphs of the second analysis, `cargo build` succeeded on Linux with rustc 1.97.0 only.
- The only `cargo deny` failures in both analyses were unused-allowance entries, because the scratch graphs are smaller than Iqleb's. No `deny.toml` change is needed.
- Only Linux was exercised, and no compile with Rust 1.90, the minimum supported version, was run.

## Patent and license evidence

Each source was read on 2026-10-25 unless its row gives another date. "Excerpt" means that the primary page was unreachable and the statement came through search. Both analyses agree on every row.

| Codec or container | Finding | Source and status |
|---|---|---|
| FLAC | Xiph says no known patent covers FLAC or Ogg FLAC and there are no fees; IETF RFC 9639 (2024-12) | [xiph/flac-website `license.html`](https://raw.githubusercontent.com/xiph/flac-website/main/license.html) (primary, read 2026-11-15, see R1 findings); IETF IPR search unreachable |
| Vorbis | Vorbis README: public domain, no license fee, royalty or patent concerns; a maintainer statement, not a declaration | [xiph/vorbis README](https://raw.githubusercontent.com/xiph/vorbis/master/README.md) (primary) |
| Opus | Royalty-free grants from Xiph, Microsoft, Broadcom (IETF IPR 1524, 1914, 1526), but the Vectis pool (Dolby, Fraunhofer, NTT, 300+ patents, EUR 0.15 per unit, 2023) and a Dolby UPC suit against Acer (2025-12) are known claims | [xiph/opus COPYING](https://raw.githubusercontent.com/xiph/opus/main/COPYING) (primary pointer); [Managing IP](https://www.managingip.com/article/2b5ljtmb61r9fpyvsiha8/exclusive-dolby-backed-opus-pool-reveals-royalty-demands), [LWN 2022](https://lwn.net/Articles/910848/) (excerpts) |
| MP3 | Technicolor and Fraunhofer ended the licensing program on 2017-04-23, when "the last of the core mp3 patents which were part of the licensing program" expired. Fraunhofer adds that "there might still be some implementation–specific patents (or patents for other functional enhancements) that have not expired" | [Fraunhofer Audio Blog, 2017-05-18](https://www.audioblog.iis.fraunhofer.com/mp3-software-patents-licenses) and [Fraunhofer IIS mp3 page](https://www.iis.fraunhofer.de/en/ff/amm/consumer-electronics/mp3.html) (primary, read 2026-12-24, see R2 findings) |
| AAC | Via LA AAC pool active, patent list 26Q2; FDK NOTICE says patent licenses come separately | [Via LA list](https://www.via-la.com/wp-content/uploads/2026/07/26Q2-AAC-Patent-List-website.pdf) (excerpt), [FDK NOTICE](https://raw.githubusercontent.com/mstorsjo/fdk-aac/master/NOTICE) (primary) |
| ALAC | Apple's reference code is Apache-2.0 (2011), whose section 3 grants a patent license for Apple's own patents; Symphonia's decoder is an independent reimplementation, so the grant supports but does not cover it. Iqleb does not use that decoder: its ALAC decoder and encoder are ports of Apple's reference code (see [R1 findings](#r1-findings-recorded-2026-11-15)) | [macosforge/alac LICENSE](https://raw.githubusercontent.com/macosforge/alac/master/LICENSE) (primary, read in the first analysis) |
| AMR, WMA, WMV, ASF | AMR pools administered by VoiceAge, no expiry source; Microsoft formats proprietary, only reverse-engineered LGPL implementations | no primary source found |
| H.264 | Via LA AVC pool active; one report puts the last major US patent about 2027-11-29, but Google Patents shows US 8,374,237 as active until 2031-05-22 (read 2026-12-22); other jurisdictions unconfirmed | [Tech Times 2026-07-19](https://www.techtimes.com/articles/320983/20260719/last-mpeg-4-visual-patent-expires-today-freeing-divx-xvid-globally.htm) (excerpt), [US 8,374,237](https://patents.google.com/patent/US8374237B2/en) |
| HEVC | HEVC Advance 29,000+ patents; Access Advance bought the Via LA HEVC/VVC pool administrator (2025-12); rates held through 2030 | [Business Wire 2026-01-26](https://www.businesswire.com/news/home/20260126799824/en/Access-Advance-Extends-HEVC-Advance-Rate-Increase-Deadline) (excerpt) |
| VP8, VP9 | Google grants a perpetual, royalty-free, irrevocable license to its implementations, ending if the licensee sues | [libvpx PATENTS](https://raw.githubusercontent.com/webmproject/libvpx/main/PATENTS) (primary) |
| AV1 | AOMedia Patent License 1.0: royalty-free, irrevocable, defensive termination | [rav1e PATENTS](https://raw.githubusercontent.com/xiph/rav1e/master/PATENTS) (primary) |
| VP9, AV1 pools | Sisvel runs VP9 and AV1 pools and says it may sue non-payers; Access Advance opened an AV1/AV2 pool exploration (2026-08-25); known claims, so rule 3 fails | [Sisvel](https://sisvel.com/licensing-programmes/audio-and-video-coding-decoding/video-coding-platform-av1), [Streaming Media](https://www.streamingmedia.com/Articles/News/Online-Video-News/Sisvel-Launches-Patent-Pools-for-VP9-and-AV1-130840.aspx) (excerpts) |
| MPEG-2, MPEG-4 Visual | last US MPEG-2 video patent expired 2018-02-13; last MPEG-4 Visual pool patent reported expired 2026-07-19; other jurisdictions unconfirmed | [Gigazine 2018](https://gigazine.net/gsc_news/en/20180215-mpeg2-patent-expired), [Its FOSS](https://itsfoss.com/news/mpeg-4-visual-patent-expiry/) (excerpts) |
| MP4, MOV | MPEG LA offered an MPEG-4 Systems license; a 2004 message says a player decoding MP4 owes USD 0.15; no expiry source. On 2026-12-24 the Via LA program list named no MPEG-4 Systems program, and no page read says what became of it (see R2 findings) | [MPEG-IF 2004-11](https://mpegif.org/lists-sub/pipermail/discuss/2004-November/000594.html) (excerpt) |
| MKV, WebM | Matroska is IETF RFC 9559, whose text carries no patent statement; the IETF IPR search is not readable, so whether a disclosure exists is unknown | [RFC 9559](https://www.rfc-editor.org/rfc/rfc9559.txt) (primary, read 2026-12-24); no primary IPR page reached (see R2 findings) |
| AVI, FLV | AVI predates any live patent; FLV specification license unread | none read |
| MPEG-TS, M2TS, MPEG-PS | The Via LA MPEG-2 Systems pool is still open: "the last US patent expired February 13, 2018, and patents are presently active in Malaysia". Its list of 2026-01-01 gives US 7,334,248 the expiry 2018-02-13 and names two patents outside its expired list, MY 163465-A and MY 177139-A. Via LA gives no assurance that the license includes every essential patent | [Via LA MPEG-2 Systems page](https://www.via-la.com/licensing-programs/mpeg-2-systems/) and [Attachment 1](https://www.via-la.com/wp-content/uploads/2026/01/Final-January-1-2026-MPEG-2-Systems-Attachment-1.pdf) (primary, read 2026-12-24, see R2 findings) |
| AC-3, E-AC-3, MP2 | AC-3 core patents reported expired 2017-03-20; last E-AC-3 US patent US 7,516,064 reported expired 2026-01-30; no MP2 source read. The printed patent gives the filing date and term adjustment of US 7,516,064, not its status or what it covers | [Phoronix 2026-01-31](https://www.phoronix.com/news/Dolby-Digital-Plus-E-AC3-2026) (secondary, excerpt), [US 7,516,064](https://image-ppubs.uspto.gov/dirsearch-public/print/downloadPdf/7516064) (primary for its dates only, read 2026-12-24, see R2 findings) |
| FFmpeg, x264, x265, libheif, LAME | FFmpeg LGPL-2.1+ with GPL-2+ parts; x264 and x265 GPL-2.0; libheif LGPL-3.0; LAME LGPL (via the `mp3lame-encoder` crate) | [FFmpeg LICENSE.md](https://raw.githubusercontent.com/FFmpeg/FFmpeg/master/LICENSE.md), [x264 COPYING](https://raw.githubusercontent.com/mirror/x264/master/COPYING), [x265 COPYING](https://raw.githubusercontent.com/videolan/x265/master/COPYING), [libheif COPYING](https://raw.githubusercontent.com/strukturag/libheif/master/COPYING) |

## Codec and container table

The tiers are stable, beta (ships marked beta) and unsupported. A beta row graduates to stable only when a recheck (R1, R2 or the one of 2027-04-25, see [Recheck dates](#recheck-dates)) records the named primary source in this record and the [graduation checklist](../../reference/beta-routes.md#graduating-a-route-to-stable) holds. A row whose source cannot be recorded stays beta, or becomes unsupported if the source contradicts it.

The sources that the beta rows of this decision need are:

| Row | Named primary source | Recorded |
|---|---|---|
| FLAC, Ogg container, Vorbis decode | Xiph's patent statement | yes, R1 |
| MP3 decode | Fraunhofer's statement on the end of the licensing program | yes, R2 |
| ALAC decode | Apple's license file, with the provenance of the decoder | yes, R1 |
| ALAC encode | Apple's license file and the Apple patent search | license file only, R1 |
| MKV, WebM | IETF IPR search for RFC 9559 | no |
| MP4, MOV, 3GP, 3G2, M4V | MPEG-4 Systems pool list with its expiry | no |
| MPEG-TS, M2TS, MPEG-PS | MPEG-2 Systems pool list, and primary records of the AC-3, E-AC-3 and MP2 expiry | MPEG-2 Systems only, R2 |

The CAF and AU containers are not in this list: this record names no primary source for them.

For the FLAC, Ogg, Vorbis, MP3 and ALAC rows, "checklist open" refers to the [blocker table](#graduation-decision-no-row-graduates).

| Codec or container | Direction | Engine | Tier |
|---|---|---|---|
| WAV | read, write | in-house reader and writer | stable |
| AIFF | read, write | in-house reader and writer | stable |
| FLAC | read | in-house reader | beta; R1 recorded 2026-11-15, checklist open |
| FLAC | write | in-house encoder; `flacenc` only if its graph passes the rule | beta; R1 recorded 2026-11-15, checklist open |
| Ogg container | read | in-house page reader (rule 9) instead of Symphonia `ogg` | beta; R1 recorded 2026-11-15, checklist open |
| Vorbis | decode | Symphonia `vorbis` | beta; R1 recorded 2026-11-15, checklist open |
| Vorbis | encode | none: `vorbis_rs` rejected, no qualifying engine | unsupported |
| MP3 | decode | Symphonia `mp3` | beta; R2 recorded 2026-12-24, checklist open |
| MP3 | encode | none: LAME and shine are LGPL; a clean-room encoder is not a few hundred lines | unsupported |
| ALAC | decode | in-house port of Apple's Apache-2.0 reference decoder and in-house M4A reader (rule 9) | beta; R1 recorded 2026-11-15, checklist open |
| ALAC | encode | in-house port of Apple's Apache-2.0 encoder and in-house M4A muxer | beta; R1 license file recorded 2026-11-15, patent search and checklist open |
| CAF | read, write | in-house reader and writer; reads linear PCM, FLAC, ALAC and MP3 with the decoders of those rows, writes linear PCM only | beta |
| AU | read, write | in-house reader and writer for PCM, float and G.711 | beta |
| AAC-LC, HE-AAC, also as raw AAC files | decode, encode | none: active Via LA pool, FDK non-free | unsupported |
| Opus | decode, encode | none: known Vectis and Dolby claims, no published Symphonia decoder | unsupported |
| AMR | decode, encode | none | unsupported |
| WMA | decode, encode | none | unsupported |
| WavPack, Monkey's Audio | decode | none: no candidate qualified on 2026-10-25 ([reasons](../../reference/formats/unsupported-and-beta.md)) | unsupported |
| H.264, HEVC, MPEG-2, MPEG-4 Visual | decode, encode | none | unsupported (packet copy inside a remux only) |
| H.263 | decode, encode | none | unsupported (packet copy inside a remux only) |
| VP8, VP9, AV1 | decode, encode | none: pool claims, no qualifying codec crate | unsupported (packet copy inside a remux only) |
| WMV, ASF | read, write | none | unsupported |
| MKV, WebM | read, write (remux) | in-house EBML reader and muxer | beta until the recheck of 2027-04-25 (IETF IPR search for RFC 9559, not readable at R2) |
| MP4, MOV, 3GP, 3G2, M4V | read, write (remux) | in-house box reader and muxer | beta until the recheck of 2027-04-25 (MPEG-4 Systems pool list with its expiry, not found at R2) |
| AVI | read, write | no qualifying demuxer | unsupported |
| MPEG-TS, M2TS, MPEG-PS | read (remux input) | in-house reader | beta until the recheck of 2027-04-25 (AC-3, E-AC-3 and MP2 expiry from primary records, not found at R2; MPEG-2 Systems recorded 2026-12-24) |
| FLV, OGV | read, write | none: FLV specification license unread, OGV needs Theora | unsupported |

No built-in support is planned for the unsupported rows Vorbis encode, MP3 encode, Opus, AMR, WMA, WavPack and Monkey's Audio, video decoding and encoding, WMV, AVI, FLV and OGV. The [add-on system decision](add-on-system.md#7-first-add-ons-order-and-the-rust-library) covers what add-ons are planned to do.

### Why remux uses in-house readers

Video remux reads MP4, MOV, MKV and WebM with in-house readers, not Symphonia (evidence of 2026-10-27). `symphonia-format-isomp4` 0.6.1 skips `ctts` and `stss`, and the `Packet` type of `symphonia-core` has no keyframe flag, so decode times, B-frame order and sync samples would be lost. No other crate qualifies. No dependency is added, and Symphonia stays approved for the audio routes.

3GP, 3G2 and M4V use the same reader and writer, because they are ISO base media files with other brands. They add brand rules, the rules for which codecs each brand may hold, H.263, AMR-NB and AMR-WB as carried codecs, and 3GPP timed text as a carried subtitle. They add no dependency.

MPEG transport streams (188-byte and BDAV 192-byte packets) and MPEG program streams are read by in-house demuxers. They are input only, and remux into MP4, MOV, MKV, 3GP, 3G2 and M4V where the codecs allow. No crate qualifies as a demuxer and none is needed. AC-3, E-AC-3 and MP2 are carried codecs of MP4 and MKV. The MPEG-2 Systems evidence is primary since R2 (2026-12-24). No primary record of the AC-3, E-AC-3 and MP2 expiry has been read, and one is needed before the tier leaves beta.

An in-house AVI remux is not built. It may return only through a recorded decision that its size and patent status qualify.

### What a remux carries

Remux copies packets and never decodes or encodes them, so it carries the container's claims, not the codec's. Whether that holds for H.264, HEVC and AAC payloads is a legal judgment for the maintainers, which is why MP4 and MOV stay beta. They also wait for the MPEG-4 Systems source in the [codec and container table](#codec-and-container-table).

Video containers also convert to audio: WAV, AIFF, FLAC, M4A, CAF and AU.

## What the build contains

- The decision approves `symphonia` 0.6.1 with the features `flac wav aiff ogg vorbis mkv isomp4 mp3 alac pcm`. The build takes less: `symphonia-core`, `symphonia-bundle-mp3` (only its `mp3` feature) and `symphonia-codec-vorbis`, without the `symphonia` facade. All three are pinned to `=0.6.1` in `core/Cargo.toml`.
- Iqleb's own code reads the containers and the tags, does the MP3 frame sync and gapless trim, and holds the other codecs.
- The third-party notices list the Symphonia MPL-2.0 text with its source link.
- The installer packages no helper, sidecar, codec library or operating-system adapter. The runtime is offline.
- The format registry lists the tier of each route.

## Copy-only routes (2026-11-18)

This decision is about routes, not about the engine options in [Options](#options).

Every copy-only route stays, MPEG-TS and MPEG-PS included. The documentation and the app state that on copy-only routes, Iqleb copies video and audio streams, such as H.264, HEVC, Dolby Vision, AAC, VP9, AV1, Opus and AMR, and MPEG-TS and MPEG-PS streams, into a new container; it never encodes or decodes them.

This is an accepted risk, not a legal clearance. The evidence review for this decision found no license text that covers copying and no claim on primary evidence; the confidence that copying practices no claim is medium. The decision adds no route, removes none, and changes no R1, R2 or R3 row or date.

## What would change the decision

| Trigger | Effect |
|---|---|
| The project accepts patent-pool exposure for AAC or H.264 and per-OS helper packaging, and dependency rule 5 is changed to allow that packaging | reopen option B, as beta |
| Via LA publishes expiry for every AVC, AAC or MPEG-4 Systems patent, or the pool closes | reopen H.264, AAC and MP4 as stable |
| A written Vectis, Dolby, Fraunhofer and NTT statement that software is outside the Opus pool, or a final UPC ruling | reopen Opus |
| Symphonia releases an Opus decoder and the claims resolve | reopen Opus decode |
| A permissive pure-Rust MP3 or Vorbis encoder with a verifiable patent statement | reopen MP3 or Vorbis write |
| A final ruling against Sisvel's VP9 and AV1 claims, or Sisvel withdrawing | reopen VP9 and AV1 |
| The `flacenc` graph passes `cargo xtask deny` | replace the in-house FLAC encoder |
| A recheck finds a primary source that contradicts a statement above | that row becomes unsupported |

## Recheck dates

| Recheck | Scope | Recorded result |
|---|---|---|
| R1, 2026-11-15 | FLAC, Vorbis and ALAC sources | Done; see [the R1 findings](#r1-findings-recorded-2026-11-15). The Fraunhofer MP3 statement, the IETF IPR search for RFC 9559, the MPEG-4 Systems pool list and the MPEG-2 Systems, AC-3, E-AC-3 and MP2 records were not reachable and moved to R2. |
| R2, due 2026-12-15 | The sources R1 could not reach | Done in part on 2026-12-24; see [the R2 findings](#r2-findings-recorded-2026-12-24). The Fraunhofer MP3 statement and the MPEG-2 Systems pool list are recorded. The rest was not readable or not found and moves to 2027-04-25. |
| R3, due 2026-12-15 | The graduation checklist of the FLAC, Ogg, Vorbis and ALAC rows | Checked on 2026-12-24: no row has closed its checklist. R3 has no further date: a row graduates when it meets every item. The [blocker table](#graduation-decision-no-row-graduates) names what was missing. |
| 2027-01-15 | Symphonia Opus release, Sisvel and Access Advance AV1 status, Via LA AAC list | None yet |
| 2027-04-25 | The sources R2 could not read: the IETF IPR search for RFC 9559 (MKV, WebM), what became of the MPEG-4 Systems pool (MP4, MOV, 3GP, 3G2, M4V), the AC-3, E-AC-3 and MP2 records (MPEG-TS, M2TS, MPEG-PS) and the Apple patent search (ALAC encode). Those rows stay beta until then. Also every unsupported row, and the crate table (releases, minimum Rust version, advisories). | None yet |
| 2027-12-01 | The H.264 United States patents. The reported expiry (about 2027-11-29) is not the last one: US 8,374,237 is shown as active until 2031-05-22. | None yet |

## R1 findings (recorded 2026-11-15)

Each page was fetched by URL on 2026-11-15 from `raw.githubusercontent.com` (HTTP 200). Commit hashes could not be read, because `github.com` commit pages were refused with HTTP 403 through the development proxy, so each file is identified by the SHA-256 of the bytes read. These reads changed nothing in the product, which does not use the network.

| Row | Source read | Statement seen | SHA-256 (first 16 hex) |
|---|---|---|---|
| FLAC read and write; Ogg container | [`xiph/flac-website` `license.html`](https://raw.githubusercontent.com/xiph/flac-website/main/license.html) | "Neither the FLAC nor Ogg FLAC formats nor any of the implemented encoding/decoding methods are covered by any known patent." It also says there are "no licensing fees or royalties of any kind" for the formats. The page is a maintainer statement ("any known patent"), not a declaration; RFC 9639 itself was not rechecked and the IETF IPR search stays unread. | `d9558d66132dd441` |
| Vorbis decode | [`xiph/vorbis` `README.md`](https://raw.githubusercontent.com/xiph/vorbis/master/README.md) | The specification "belongs to the public domain" and "any software entity may make full use of the format without license fee, royalty or patent concerns." | `d408e3a8d5eeb70e` |
| ALAC decode and encode | [`macosforge/alac` `LICENSE`](https://raw.githubusercontent.com/macosforge/alac/master/LICENSE) | Apache License 2.0. Section 3: each Contributor grants "a perpetual, worldwide, non-exclusive, no-charge, royalty-free, irrevocable (except as stated in this section) patent license" for claims "necessarily infringed by their Contribution(s)", ending if the licensee sues over the Work. `public/licenses/ALAC-Apache-2.0.txt` is the same text after four added header lines (Apple copyright, source repository and commit `c38887c`). | `a337314dd82d2679` |

The source conditions of the [codec and container table](#codec-and-container-table) stand as follows after R1:

- FLAC, Ogg and Vorbis: the Xiph statement is met. It is the only source that the Ogg row needs; the graduation checklist applies as well.
- ALAC decode: Apple's license file is read, and the decoder's provenance (a port of `c38887c`) is recorded.
- ALAC encode: the condition also asks for the Apple patent search, which was not run. The Apache grant covers Apple's own contributions only, not third-party patents, and no primary patent record was read.

## R2 findings (recorded 2026-12-24)

Each page was fetched by URL on 2026-12-24 and is identified by the SHA-256 of the bytes read. The HTML pages and the USPTO print are generated per request, so their digests identify only the copy read. The three R1 sources were fetched again on the same day and their digests are unchanged (`d9558d66132dd441`, `d408e3a8d5eeb70e`, `a337314dd82d2679`).

These reads changed nothing in the product, which does not use the network. This section records what the pages say and judges no patent or license.

### Sources read

| Row | Source read | Statement seen | SHA-256 (first 16 hex) |
|---|---|---|---|
| MP3 decode | [Fraunhofer Audio Blog, 2017-05-18](https://www.audioblog.iis.fraunhofer.com/mp3-software-patents-licenses) | On April 23, 2017 "the last of the core mp3 patents which were part of the licensing program by Fraunhofer and Technicolor, expired". "However, the end of the mp3 licensing program does not automatically mean that all mp3 technology is available license-free now. Apart from the core mp3 patents included in the licensing program, there might still be some implementation–specific patents (or patents for other functional enhancements) that have not expired. Thus, manufacturers will have to check the situation regarding their intended products first before including mp3." | `0b6b4c22edd870c3` |
| MP3 decode | [Fraunhofer IIS mp3 page](https://www.iis.fraunhofer.de/en/ff/amm/consumer-electronics/mp3.html) | "On April 23, 2017, Technicolor's mp3 licensing program for certain mp3 related patents and software of Technicolor and Fraunhofer IIS has been terminated." | `24cac65d1f06538a` |
| MPEG-TS, M2TS, MPEG-PS (MPEG-2 Systems) | [Via LA MPEG-2 Systems page](https://www.via-la.com/licensing-programs/mpeg-2-systems/) | "Currently, patents are only active in Malaysia." "Please note that the last US patent expired February 13, 2018, and patents are presently active in Malaysia." "The present terms continue through expiration of the last MPEG-2 Systems Patent Portfolio Patent". "no assurance is or can be made that the License includes every essential patent." | `d4f75f1b97df2936` |
| MPEG-TS, M2TS, MPEG-PS (MPEG-2 Systems) | [Via LA Attachment 1, January 1, 2026](https://www.via-la.com/wp-content/uploads/2026/01/Final-January-1-2026-MPEG-2-Systems-Attachment-1.pdf) (PDF) | Before the heading "Expired Patents" it lists only General Video, LLC: "MY 163465-A" and "MY 177139-A", with no expiry date. Under that heading: "US 7,334,248 - Exp. Feb 13, 2018". | `8314787e77b4548d` |
| MP4, MOV, 3GP, 3G2, M4V (MPEG-4 Systems) | [Via LA program list](https://www.via-la.com/licensing-programs/) and [licensing sitemap](https://www.via-la.com/licensing-sitemap.xml) | Neither names an MPEG-4 Systems program. This does not say that the pool ended or that its patents expired. | `e930035dbc629847`, `ba939627de069dd4` |
| MKV, WebM | [RFC 9559 text](https://www.rfc-editor.org/rfc/rfc9559.txt) | The text has no patent or IPR statement. It is not the IPR search. | `f251c1e9b6879bb3` |
| E-AC-3 | [US 7,516,064, USPTO print](https://image-ppubs.uspto.gov/dirsearch-public/print/downloadPdf/7516064) (PDF, first page) | "Filed: Feb. 19, 2004"; "the term of this patent is extended or adjusted under 35 U.S.C. 154(b) by 711 days". The print does not give an expiry date, name E-AC-3 as covered, or say that it is the last such patent. | `7b760a3b1ead6485` |
| AC-3, E-AC-3 | [Dolby virtual patent marking](https://professional.dolby.com/about/virtual-patent-marking/) | Lists US patent numbers, US 7,516,064 among them, by Dolby product name; it maps none to AC-3 or E-AC-3 and gives no expiry date. | `921b54145d2b947a` |
| AC-3, E-AC-3 | [ETSI TS 102 366 V1.4.1](https://www.etsi.org/deliver/etsi_ts/102300_102399/102366/01.04.01_60/ts_102366v010401p.pdf) (PDF) | "no investigation, including IPR searches, has been carried out by ETSI"; it refers to the ETSI IPR database, which was not readable (below). | `0229e151dfd9f8ce` |

### Sources not readable or not found

Each address was tried once on 2026-12-24, the Google Patents host three times; no refusal was worked around.

| Row | Source | Exact answer |
|---|---|---|
| MKV, WebM | IETF IPR search for RFC 9559, `https://datatracker.ietf.org/ipr/search/?submit=rfc&rfc=9559` | HTTP 403, "Enable JavaScript and cookies to continue" (a browser check). The IETF [open records page](https://www.ietf.org/about/open-records/) names only the Datatracker for IPR disclosures and lists no static or rsync copy of them; the [RFC Editor page](https://www.rfc-editor.org/info/rfc9559/) links to the same search. |
| MP4, MOV, 3GP, 3G2, M4V | `https://www.via-la.com/licensing-programs/mpeg-4-systems/` | HTTP 404 |
| MP4, MOV, 3GP, 3G2, M4V | `https://www.mpegla.com/programs/mpeg-4-systems/` | no HTTP answer: "Recv failure: Connection reset by peer" |
| MPEG-TS, M2TS, MPEG-PS | `https://www.via-la.com/wp-content/uploads/m2web.pdf` | HTTP 404; the two Via LA sources in [Sources read](#sources-read) are used instead |
| E-AC-3, MPEG-2 Systems | Google Patents, US 7,516,064 and US 7,334,248 | HTTP 503, "your computer or network may be sending automated queries" |
| E-AC-3 | European Patent Register, `https://register.epo.org/` | HTTP 403, "Enable JavaScript and cookies to continue" |
| AC-3, E-AC-3 | ATSC A/52 page, `https://www.atsc.org/documents/a52-digital-audio-compression-ac-3-e-ac-3-standard/` | HTTP 403, "Access blocked" |
| AC-3, E-AC-3 | ETSI IPR database, `https://ipr.etsi.org/` | HTTP 503 |
| MP2 | ISO patent declarations, `https://www.iso.org/iso-standards-and-patents.html` | HTTP 403, "Enable JavaScript and cookies to continue". No other MP2 source was tried; the two Fraunhofer pages speak of mp3 only. |
| ALAC encode (Apple patent search) | USPTO Patent Public Search, `https://ppubs.uspto.gov/basic/` | HTTP 200, but only the empty form: results need its browser script. The search was not run, so no result is recorded. |

The source conditions stand as follows after R2:

- MP3 decode: the Fraunhofer statement is recorded, so the row waits only for the checklist. The statement's warning about implementation-specific patents stays part of the evidence.
- MPEG-TS and MPEG-PS: the MPEG-2 Systems source is recorded and shows a pool that is still open; the AC-3, E-AC-3 and MP2 parts are not.
- MKV and WebM; MP4, MOV, 3GP, 3G2 and M4V; ALAC encode: the conditions are not met.

Read on 2027-01-01: the IETF Datatracker API lists no IPR disclosure for RFC 9559, RFC 8794 or the drafts of both. The API can return nothing for an RFC whose draft has disclosures, so the drafts were queried too. An absent disclosure does not show that no patent exists. The recheck of 2027-04-25 stays.

Every tier stays as it was.

### Graduation decision: no row graduates

All FLAC, Ogg, Vorbis, MP3 and ALAC rows stay beta. A recorded source is only one input: a row graduates only when the checklist in [Graduating a route to Stable](../../reference/beta-routes.md#graduating-a-route-to-stable) also holds. At the check of 2026-12-24, every row failed at least one item.

Three blockers are common to all of these rows:

| Checklist item | What is missing |
|---|---|
| Fuzz CPU-hours | The 600 s runs (1,800 s for `alac_encode`) in [fuzz-campaigns.md](../../engineering/fuzz-campaigns.md) are clean, but the checklist names no agreed number. [fuzz-runs.md](../../engineering/fuzz-runs.md), where the checklist wants the record, has no audio row; its [release candidate evidence](../../engineering/fuzz-runs/release-candidate-evidence.md) holds only 120 s runs of these targets |
| Three operating systems | No manual record with its date and build exists for Linux, and other systems were not run |
| Fidelity notes | Tags outside the ten mapped fields are dropped without a note (documented as "Not carried" in [audio.md](../../reference/formats/audio.md)) |

Other blockers differ by row:

| Row | What is missing |
|---|---|
| FLAC read and write | No audio file in the conformance corpus |
| Ogg container, Vorbis decode | No pinned public conformance files. Known limits: mono and stereo only, one Vorbis stream per file |
| MP3 decode | No audio file in the conformance corpus |
| ALAC decode | No real iTunes, Music or phone-recorder files run through the reader; no audio file in the conformance corpus |
| ALAC encode | Apple patent search not run (R1 condition); no audio file in the conformance corpus |

The checklist also allows no open bug of priority P0, P1 or P2. Such bugs open and close often, so this record does not list them. Before a row graduates, search the open issues again, including those of the video family for sound inside a video.

Mutation sweeps are not an item of the checklist, and making a finished sweep a graduation condition is a decision for the maintainers. Sweeps are still open for the FLAC, Ogg, Vorbis, MP3 and ALAC files. The verdicts recorded so far are in [audio-hardening.md](../../engineering/audio-hardening.md), and a finished sweep of `alac/encode.rs` is not yet among them.

## Shared engine with the image decision

The [image codec decision](image-codec-backends.md) shares no engine with this one: no audio or video route needs libheif, an AV1 decoder or a JPEG XL library. Both records reach the same verdicts:

- AV1 and HEVC are unsupported because of the AOMedia-licensed but pool-claimed AV1 (Sisvel, Access Advance) and the HEVC Advance pool.
- `rav1e` is not adopted, so AVIF stays unsupported there too.

## Verification limits

The dependency probes ran on Linux only. Their builds on other systems, a compile with Rust 1.90 and a run over real files (phone, screen-recording and web files) were not exercised.

## Implementation

| Part | Location |
|---|---|
| Audio readers, writers and codecs | `core/src/audio/` |
| MP4, MOV, 3GP, 3G2 and M4V | `core/src/video/bmff/` |
| MKV and WebM | `core/src/video/matroska/` |
| MPEG transport and program streams | `core/src/video/mpeg/` |
