use crate::common::cut_file::assert_cut_is_seen;
use std::cell::RefCell;
use std::path::{Path, PathBuf};

use iqleb_core::video::{
    muxer_for, open_demuxer, read_failure, CodecError, Container, Demuxer, Packet,
    UnknownDiskSpace, VideoError, VideoLimits, VideoOptions, VideoProgress, VideoReport,
    VideoRequest,
};
use iqleb_core::{ConversionCancellation, OnExisting};

pub const FIXTURES: [&str; 15] = [
    "mp4-h264-aac.mp4",
    "mp4-h264-vfr-screen.mp4",
    "mp4-fragmented.mp4",
    "mp4-h264-flac.mp4",
    "mp4-h264-opus.mp4",
    "mp4-mpeg2-mp3.mp4",
    "mp4-vp9-opus.mp4",
    "mov-hevc-aac-rotated.mov",
    "mov-mpeg4-alac.mov",
    "mkv-h264-flac.mkv",
    "mkv-vp9-opus-chapters.mkv",
    "webm-av1-vorbis-hdr.webm",
    "webm-vp8-vorbis.webm",
    "webm-vp8-vorbis-live.webm",
    "mkv-h264-two-aac-subtitle.mkv",
];

pub const BRAND_FIXTURES: [&str; 6] = [
    "phone-h263-amr.3gp",
    "phone-h263-amr-text.3gp",
    "phone-mpeg4-aac.3g2",
    "itunes-h264-aac.m4v",
    "itunes-h264-fairplay.m4v",
    "mp4-h264-aac-renamed.m4v",
];

pub const MPEG_FIXTURES: [&str; 10] = [
    "ts-h264-aac-adts.ts",
    "ts-h264-aac-latm.ts",
    "ts-h264-eac3.ts",
    "ts-hevc-aac.ts",
    "ts-mpeg2-mp2.ts",
    "ts-pts-rollover.ts",
    "ts-satellite-mpeg2-ac3-mp2.ts",
    "m2ts-avchd-h264-ac3.m2ts",
    "vob-mpeg2-ac3.vob",
    "mpg-mpeg2-mp2.mpg",
];

pub fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/video")
        .join(name)
}

pub fn read_all(
    path: &Path,
    limits: &VideoLimits,
) -> Result<(iqleb_core::video::ContainerInfo, Vec<Packet>), CodecError> {
    let mut demuxer = open_demuxer(path, limits)?;
    let mut packets = Vec::new();
    while let Some(packet) = demuxer.next_packet()? {
        packets.push(packet);
    }
    Ok((demuxer.info().clone(), packets))
}

pub struct Outcome {
    pub dir: tempfile::TempDir,
    pub input: PathBuf,
    pub output: PathBuf,
    pub result: Result<VideoReport, VideoError>,
}

impl Outcome {
    pub fn left(&self) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(self.dir.path())
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }
}

pub fn run_file(
    input: &Path,
    output: &Path,
    target: Container,
    limits: &VideoLimits,
    cancellation: &ConversionCancellation,
    progress: impl FnMut(VideoProgress),
) -> Result<VideoReport, VideoError> {
    let mut demuxer = open_demuxer(input, limits).map_err(|error| read_failure(input, error))?;
    let mut muxer = muxer_for(target).unwrap();
    let request = VideoRequest {
        input,
        output,
        options: &VideoOptions::default(),
        limits,
        on_existing: OnExisting::Replace,
        cancellation,
        disk: &UnknownDiskSpace,
    };
    iqleb_core::video::convert_video(&request, &mut demuxer, &mut muxer, progress)
}

pub fn convert_with(
    bytes: &[u8],
    input_extension: &str,
    target: Container,
    limits: &VideoLimits,
) -> Outcome {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join(format!("in.{input_extension}"));
    std::fs::write(&input, bytes).unwrap();
    let output = dir.path().join(format!("out.{}", target.name()));
    let result = run_file(
        &input,
        &output,
        target,
        limits,
        &ConversionCancellation::new(),
        |_| {},
    );
    Outcome {
        dir,
        input,
        output,
        result,
    }
}

pub fn convert_bytes(bytes: &[u8], input_extension: &str, target: Container) -> Outcome {
    convert_with(bytes, input_extension, target, &VideoLimits::default())
}

pub fn limited(edit: impl FnOnce(&mut VideoLimits)) -> VideoLimits {
    let mut limits = VideoLimits::default();
    edit(&mut limits);
    limits
}

pub fn extension_of(name: &str) -> &str {
    name.rsplit('.').next().unwrap()
}

const CLEAN_KINDS: [&str; 4] = ["read-failed", "empty-input", "cancelled", "write-failed"];

pub fn is_clean(error: &VideoError) -> bool {
    let kind = error.kind();
    kind.starts_with("video-") || CLEAN_KINDS.contains(&kind)
}

pub fn assert_clean_outcome(outcome: &Outcome, what: &str) {
    match &outcome.result {
        Ok(_) => assert_eq!(outcome.left().len(), 2, "{what}: {:?}", outcome.left()),
        Err(error) => {
            assert!(is_clean(error), "{what}: {} / {error}", error.kind());
            assert_eq!(
                outcome.left(),
                [outcome.input.file_name().unwrap().to_string_lossy()],
                "{what}"
            );
        }
    }
}

pub fn assert_refused_with(outcome: &Outcome, kind: &str, what: &str) {
    let error = outcome
        .result
        .as_ref()
        .expect_err(&format!("{what}: the file converted"));
    assert_eq!(error.kind(), kind, "{what}: {error}");
    assert_eq!(outcome.left().len(), 1, "{what}: {:?}", outcome.left());
}

pub fn bx(kind: &[u8; 4], body: &[u8]) -> Vec<u8> {
    let mut out = ((body.len() + 8) as u32).to_be_bytes().to_vec();
    out.extend(kind);
    out.extend(body);
    out
}

pub fn full(kind: &[u8; 4], version: u8, flags: u32, body: &[u8]) -> Vec<u8> {
    let mut inner = vec![version];
    inner.extend(&flags.to_be_bytes()[1..]);
    inner.extend(body);
    bx(kind, &inner)
}

pub fn be32(values: &[u32]) -> Vec<u8> {
    values.iter().flat_map(|v| v.to_be_bytes()).collect()
}

pub struct Mp4 {
    pub payload: Vec<u8>,
    pub timescale: u32,
    pub stts: Vec<(u32, u32)>,
    pub ctts: Option<Vec<(u32, i32)>>,
    pub sizes: Sizes,
    pub stsc: Vec<(u32, u32, u32)>,
    pub chunks: Option<Vec<u32>>,
    pub extra_moov: Vec<u8>,
    pub extra_top: Vec<u8>,
    pub edit_list: Option<Vec<u8>>,
    pub entry_extra: Vec<u8>,
    pub second_entry_extra: Option<Vec<u8>>,
    pub wide_chunks: Option<Vec<u64>>,
}

pub enum Sizes {
    Table(Vec<u32>),
    Constant { size: u32, count: u32 },
}

impl Mp4 {
    pub fn samples(count: usize, size: usize) -> Self {
        Self {
            payload: (0..count * size).map(|i| (i % 251) as u8).collect(),
            timescale: 1000,
            stts: vec![(count as u32, 40)],
            ctts: None,
            sizes: Sizes::Table(vec![size as u32; count]),
            stsc: vec![(1, 1, 1)],
            chunks: None,
            extra_moov: Vec::new(),
            extra_top: Vec::new(),
            edit_list: None,
            entry_extra: Vec::new(),
            second_entry_extra: None,
            wide_chunks: None,
        }
    }

    fn ftyp() -> Vec<u8> {
        bx(b"ftyp", b"isom\0\0\0\0isomiso2")
    }

    pub fn payload_offset() -> u32 {
        (Self::ftyp().len() + 8) as u32
    }

    fn sample_entry(extra: &[u8]) -> Vec<u8> {
        let mut entry = vec![0; 6];
        entry.extend(1_u16.to_be_bytes());
        entry.extend([0; 16]);
        entry.extend(64_u16.to_be_bytes());
        entry.extend(48_u16.to_be_bytes());
        entry.extend([0; 50]);
        entry.extend(bx(b"vpcC", &[1, 0, 0, 0, 10, 0, 0, 0]));
        entry.extend(extra);
        bx(b"vp09", &entry)
    }

    pub fn stbl(&self) -> Vec<u8> {
        let count = 1 + u32::from(self.second_entry_extra.is_some());
        let mut stsd = count.to_be_bytes().to_vec();
        stsd.extend(Self::sample_entry(&self.entry_extra));
        if let Some(extra) = &self.second_entry_extra {
            stsd.extend(Self::sample_entry(extra));
        }
        let mut stbl = full(b"stsd", 0, 0, &stsd);
        let runs: Vec<u32> = self.stts.iter().flat_map(|(n, d)| [*n, *d]).collect();
        let mut stts = (self.stts.len() as u32).to_be_bytes().to_vec();
        stts.extend(be32(&runs));
        stbl.extend(full(b"stts", 0, 0, &stts));
        if let Some(ctts) = &self.ctts {
            let mut body = (ctts.len() as u32).to_be_bytes().to_vec();
            for (n, offset) in ctts {
                body.extend(n.to_be_bytes());
                body.extend(offset.to_be_bytes());
            }
            stbl.extend(full(b"ctts", 0, 0, &body));
        }
        let mut stsc = (self.stsc.len() as u32).to_be_bytes().to_vec();
        for (first, per, index) in &self.stsc {
            stsc.extend(be32(&[*first, *per, *index]));
        }
        stbl.extend(full(b"stsc", 0, 0, &stsc));
        match &self.sizes {
            Sizes::Table(sizes) => {
                let mut body = be32(&[0, sizes.len() as u32]);
                body.extend(be32(sizes));
                stbl.extend(full(b"stsz", 0, 0, &body));
            }
            Sizes::Constant { size, count } => {
                stbl.extend(full(b"stsz", 0, 0, &be32(&[*size, *count])));
            }
        }
        let chunks = self.chunks.clone().unwrap_or_else(|| self.default_chunks());
        let mut stco = (chunks.len() as u32).to_be_bytes().to_vec();
        stco.extend(be32(&chunks));
        stbl.extend(full(b"stco", 0, 0, &stco));
        bx(b"stbl", &stbl)
    }

    fn default_chunks(&self) -> Vec<u32> {
        match &self.sizes {
            Sizes::Table(sizes) => {
                let mut at = Self::payload_offset();
                sizes
                    .iter()
                    .map(|size| {
                        let here = at;
                        at = at.wrapping_add(*size);
                        here
                    })
                    .collect()
            }
            Sizes::Constant { .. } => vec![Self::payload_offset()],
        }
    }

    pub fn moov(&self) -> Vec<u8> {
        let mut mvhd = vec![0; 8];
        mvhd.extend(self.timescale.to_be_bytes());
        mvhd.extend(0_u32.to_be_bytes());
        mvhd.extend([0; 80]);
        let mut tkhd = vec![0; 8];
        tkhd.extend(1_u32.to_be_bytes());
        tkhd.extend([0; 4]);
        tkhd.extend(0_u32.to_be_bytes());
        tkhd.extend([0; 16]);
        for value in [0x1_0000_u32, 0, 0, 0, 0x1_0000, 0, 0, 0, 0x4000_0000] {
            tkhd.extend(value.to_be_bytes());
        }
        tkhd.extend([0; 8]);
        let mut mdhd = vec![0; 8];
        mdhd.extend(self.timescale.to_be_bytes());
        mdhd.extend(0_u32.to_be_bytes());
        mdhd.extend(0x55C4_u16.to_be_bytes());
        mdhd.extend([0; 2]);
        let mut hdlr = vec![0; 4];
        hdlr.extend(b"vide");
        hdlr.extend([0; 12]);
        hdlr.push(0);
        let mut mdia = full(b"mdhd", 0, 0, &mdhd);
        mdia.extend(full(b"hdlr", 0, 0, &hdlr));
        mdia.extend(bx(b"minf", &self.stbl()));
        let mut trak = full(b"tkhd", 0, 3, &tkhd);
        if let Some(edts) = &self.edit_list {
            trak.extend(bx(b"edts", edts));
        }
        trak.extend(bx(b"mdia", &mdia));
        let mut moov = full(b"mvhd", 0, 0, &mvhd);
        moov.extend(bx(b"trak", &trak));
        moov.extend(&self.extra_moov);
        bx(b"moov", &moov)
    }

    pub fn build(&self) -> Vec<u8> {
        let mut file = Self::ftyp();
        file.extend(bx(b"mdat", &self.payload));
        file.extend(self.moov());
        file.extend(&self.extra_top);
        file
    }
}

pub fn ebml_id(id: u32) -> Vec<u8> {
    let bytes = id.to_be_bytes();
    let skip = bytes.iter().position(|b| *b != 0).unwrap_or(3);
    bytes[skip..].to_vec()
}

pub fn ebml_size(size: u64) -> Vec<u8> {
    let len = (1..=8)
        .find(|len| size < (1_u64 << (7 * len)) - 1)
        .unwrap_or(8);
    let marked = size | (1_u64 << (7 * len));
    marked.to_be_bytes()[8 - len..].to_vec()
}

pub fn el(id: u32, body: &[u8]) -> Vec<u8> {
    let mut out = ebml_id(id);
    out.extend(ebml_size(body.len() as u64));
    out.extend(body);
    out
}

pub fn el_uint(id: u32, value: u64) -> Vec<u8> {
    let bytes = value.to_be_bytes();
    let skip = bytes.iter().position(|b| *b != 0).unwrap_or(7);
    el(id, &bytes[skip..])
}

pub fn deep_elements(depth: usize) -> Vec<u8> {
    let mut inner = Vec::new();
    for _ in 0..depth {
        inner = el(0xEC, &inner);
    }
    inner
}

pub struct Mkv {
    pub track_extra: Vec<u8>,
    pub header_extra: Vec<u8>,
    pub clusters: Vec<Vec<u8>>,
    pub segment_size: Option<u64>,
    pub tracks: u64,
    pub empty_tracks: u64,
    pub audio_channels: Option<u64>,
}

impl Mkv {
    pub fn new() -> Self {
        Self {
            track_extra: Vec::new(),
            header_extra: Vec::new(),
            clusters: Vec::new(),
            segment_size: None,
            tracks: 1,
            empty_tracks: 0,
            audio_channels: None,
        }
    }

    pub fn with_blocks(blocks: &[Vec<u8>]) -> Self {
        let mut mkv = Self::new();
        mkv.clusters.push(cluster(0, blocks));
        mkv
    }

    pub fn track_entry(&self, number: u64) -> Vec<u8> {
        let mut entry = el_uint(0xD7, number);
        entry.extend(el_uint(0x73C5, number));
        entry.extend(el_uint(0x83, 1));
        entry.extend(el(0x86, b"V_MPEG4/ISO/AVC"));
        entry.extend(el(
            0x63A2,
            &[
                1, 66, 0, 30, 0xFF, 0xE1, 0, 4, 0x67, 0x42, 0, 0x1E, 1, 0, 2, 0x68, 0xCE,
            ],
        ));
        let mut video = el_uint(0xB0, 64);
        video.extend(el_uint(0xBA, 48));
        entry.extend(el(0xE0, &video));
        entry.extend(&self.track_extra);
        el(0xAE, &entry)
    }

    pub fn audio_entry(&self, channels: u64) -> Vec<u8> {
        let number = self.tracks + 1;
        let mut entry = el_uint(0xD7, number);
        entry.extend(el_uint(0x73C5, number));
        entry.extend(el_uint(0x83, 2));
        entry.extend(el(0x86, b"A_AC3"));
        let mut audio = el(0xB5, &48_000_f64.to_be_bytes());
        audio.extend(el_uint(0x9F, channels));
        entry.extend(el(0xE1, &audio));
        el(0xAE, &entry)
    }

    pub fn build(&self) -> Vec<u8> {
        let mut header = el(0x4282, b"matroska");
        header.extend(el_uint(0x4287, 4));
        let mut file = el(0x1A45_DFA3, &header);
        let mut body = el(0x1549_A966, &el_uint(0x2A_D7B1, 1_000_000));
        let mut entries: Vec<u8> = (1..=self.tracks)
            .flat_map(|n| self.track_entry(n))
            .collect();
        if let Some(channels) = self.audio_channels {
            entries.extend(self.audio_entry(channels));
        }
        entries.extend((0..self.empty_tracks).flat_map(|_| [0xAE, 0x80]));
        body.extend(el(0x1654_AE6B, &entries));
        body.extend(&self.header_extra);
        for cluster in &self.clusters {
            body.extend(cluster);
        }
        file.extend(ebml_id(0x1853_8067));
        match self.segment_size {
            Some(size) => file.extend(ebml_size(size)),
            None => file.extend([0x01, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF]),
        }
        file.extend(body);
        file
    }
}

pub fn simple_block(track: u64, relative: i16, flags: u8, payload: &[u8]) -> Vec<u8> {
    let mut body = ebml_size(track);
    body.extend(relative.to_be_bytes());
    body.push(flags);
    body.extend(payload);
    el(0xA3, &body)
}

pub fn cluster(time: u64, blocks: &[Vec<u8>]) -> Vec<u8> {
    let mut body = el_uint(0xE7, time);
    for block in blocks {
        body.extend(block);
    }
    el(0x1F43_B675, &body)
}

pub fn frames(count: usize, size: usize) -> Vec<Vec<u8>> {
    (0..count)
        .map(|i| simple_block(1, (i * 40) as i16, 0x80, &vec![(i % 251) as u8; size]))
        .collect()
}

pub fn count_packets(path: &Path) -> Result<(usize, u64), CodecError> {
    let mut demuxer = open_demuxer(path, &VideoLimits::default())?;
    let mut count = 0;
    while demuxer.next_packet()?.is_some() {
        count += 1;
    }
    Ok((count, demuxer.damage().total()))
}

pub fn fragment(track: u32, time: u64, durations_and_sizes: &[(u32, u32)], tfdt: bool) -> Vec<u8> {
    fragment_with_description(track, time, durations_and_sizes, tfdt, None)
}

pub fn fragment_with_description(
    track: u32,
    time: u64,
    durations_and_sizes: &[(u32, u32)],
    tfdt: bool,
    description: Option<u32>,
) -> Vec<u8> {
    let payload: usize = durations_and_sizes
        .iter()
        .map(|(_, size)| *size as usize)
        .sum();
    let build = |offset: u32| {
        let mut tfhd = track.to_be_bytes().to_vec();
        tfhd.extend(description.iter().flat_map(|index| index.to_be_bytes()));
        let flags = 0x2_0000 | if description.is_some() { 0x2 } else { 0 };
        let mut traf = full(b"tfhd", 0, flags, &tfhd);
        if tfdt {
            traf.extend(full(b"tfdt", 1, 0, &time.to_be_bytes()));
        }
        let mut run = (durations_and_sizes.len() as u32).to_be_bytes().to_vec();
        run.extend(offset.to_be_bytes());
        for (duration, size) in durations_and_sizes {
            run.extend(duration.to_be_bytes());
            run.extend(size.to_be_bytes());
        }
        traf.extend(full(b"trun", 0, 0x301, &run));
        let mut moof = full(b"mfhd", 0, 0, &1_u32.to_be_bytes());
        moof.extend(bx(b"traf", &traf));
        bx(b"moof", &moof)
    };
    let moof_len = build(0).len();
    let mut out = build(moof_len as u32 + 8);
    out.extend(bx(b"mdat", &vec![0xA5; payload]));
    out
}

pub fn strip_encoding(settings: &[u8]) -> Vec<u8> {
    let mut compression = el_uint(0x4254, 3);
    compression.extend(el(0x4255, settings));
    let mut encoding = el_uint(0x5031, 0);
    encoding.extend(el_uint(0x5033, 0));
    encoding.extend(el(0x5034, &compression));
    el(0x6D80, &el(0x6240, &encoding))
}

pub fn nesting_depth(bytes: &[u8], input_extension: &str) -> u32 {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(format!("in.{input_extension}"));
    std::fs::write(&path, bytes).unwrap();
    let demuxer = open_demuxer(&path, &VideoLimits::default()).unwrap();
    demuxer.info().nesting_depth
}

pub fn long_mkv(count: usize) -> Mkv {
    let mut mkv = Mkv::new();
    for (index, chunk) in (0..count).collect::<Vec<_>>().chunks(100).enumerate() {
        let blocks: Vec<Vec<u8>> = chunk
            .iter()
            .enumerate()
            .map(|(i, n)| simple_block(1, (i * 40) as i16, 0x80, &[(*n % 251) as u8; 40]))
            .collect();
        mkv.clusters.push(cluster(index as u64 * 4000, &blocks));
    }
    mkv
}

thread_local! {
    static QUIET_WHOLE: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
}

fn says_damaged(report: &VideoReport) -> bool {
    report
        .notes
        .iter()
        .any(|note| note.code() == "video-stream-damage")
}

fn assert_whole_is_quiet(name: &str, whole: &[u8]) {
    if QUIET_WHOLE.with_borrow(|quiet| quiet == whole) {
        return;
    }
    let complete = convert_bytes(whole, extension_of(name), Container::Mkv).result;
    assert!(
        !complete.is_ok_and(|report| says_damaged(&report)),
        "{name}"
    );
    QUIET_WHOLE.set(whole.to_vec());
}

pub fn assert_cut_outcome(outcome: &Outcome, name: &str, whole: &[u8], cut: usize) {
    assert_clean_outcome(outcome, &format!("{name} cut at {cut}"));
    assert_whole_is_quiet(name, whole);
    let seen = outcome.result.as_ref().map_or(true, says_damaged);
    assert_cut_is_seen(extension_of(name), whole, cut, seen);
}
