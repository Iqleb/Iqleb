pub use crate::common::dirs::names;
use std::fs::File;
use std::io::{BufReader, Read};
use std::path::Path;

use iqleb_core::video::{
    convert_video, AudioParams, Chapter, Codec, CodecError, ColorRange, ContainerInfo, Demuxer,
    DiskSpace, EditSegment, FrameRate, Hdr, MuxSink, Muxer, MuxerCaps, Packet, Rotation,
    StreamConfig, StreamDetail, StreamInfo, StreamKind, StructureGuard, Timebase, UnknownDiskSpace,
    VideoError, VideoLimits, VideoOptions, VideoParams, VideoProgress, VideoReport, VideoRequest,
};
use iqleb_core::{ConversionCancellation, OnExisting};

const MAGIC: &[u8; 4] = b"IQTV";
const TRAILER_ELEMENTS: u16 = 0xFFFF;
const TRAILER_DEPTH: u16 = 0xFFFE;
const UNKNOWN: u64 = u64::MAX;
pub const TEST_CONTAINER: &str = "TESTCONTAINER";

pub const VIDEO_TIMEBASE: Timebase = Timebase {
    num: 1,
    den: 90_000,
};
pub const AUDIO_TIMEBASE: Timebase = Timebase {
    num: 1,
    den: 48_000,
};
pub const FRAME_TICKS: u64 = 3_000;
pub const AUDIO_TICKS: u64 = 1_024;

pub const KNOWN_CODECS: [Codec; 19] = [
    Codec::H264,
    Codec::Hevc,
    Codec::Mpeg2Video,
    Codec::Mpeg4Visual,
    Codec::H263,
    Codec::Vp8,
    Codec::Vp9,
    Codec::Av1,
    Codec::Aac,
    Codec::Mp3,
    Codec::Opus,
    Codec::Vorbis,
    Codec::Flac,
    Codec::Alac,
    Codec::AmrNb,
    Codec::AmrWb,
    Codec::Mp2,
    Codec::Ac3,
    Codec::Eac3,
];

fn put(bytes: &mut Vec<u8>, value: impl AsRef<[u8]>) {
    bytes.extend(value.as_ref());
}

fn put_opt(bytes: &mut Vec<u8>, value: Option<u64>) {
    put(bytes, value.unwrap_or(UNKNOWN).to_le_bytes());
}

fn put_str(bytes: &mut Vec<u8>, text: &str) {
    put(bytes, (text.len() as u16).to_le_bytes());
    put(bytes, text);
}

fn put_codec(bytes: &mut Vec<u8>, codec: &Codec) {
    match KNOWN_CODECS.iter().position(|known| known == codec) {
        Some(index) => bytes.push(index as u8),
        None => {
            bytes.push(255);
            put_str(bytes, codec.name());
        }
    }
}

fn put_stream(bytes: &mut Vec<u8>, stream: &StreamInfo) {
    bytes.push(match stream.kind() {
        StreamKind::Video => 0,
        StreamKind::Audio => 1,
        StreamKind::Subtitle => 2,
        StreamKind::Data => 3,
        StreamKind::Attachment => 4,
    });
    put_codec(bytes, &stream.codec);
    put(bytes, stream.timebase.num.to_le_bytes());
    put(bytes, stream.timebase.den.to_le_bytes());
    put_opt(bytes, stream.bitrate_bps);
    put_opt(bytes, stream.declared_packets);
    put(bytes, (stream.edit_list.len() as u16).to_le_bytes());
    for segment in &stream.edit_list {
        put(bytes, segment.media_time.to_le_bytes());
        put(bytes, segment.duration.to_le_bytes());
        put(bytes, segment.rate_num.to_le_bytes());
        put(bytes, segment.rate_den.to_le_bytes());
    }
    match &stream.detail {
        StreamDetail::Video(video) => {
            put(bytes, video.width.to_le_bytes());
            put(bytes, video.height.to_le_bytes());
            match video.frame_rate {
                FrameRate::Constant { num, den } => {
                    bytes.push(0);
                    put(bytes, num.to_le_bytes());
                    put(bytes, den.to_le_bytes());
                }
                FrameRate::Variable { average } => {
                    bytes.push(1);
                    let (num, den) = average.unwrap_or((0, 0));
                    put(bytes, num.to_le_bytes());
                    put(bytes, den.to_le_bytes());
                }
            }
            bytes.push((video.rotation.degrees() / 90) as u8);
            bytes.push(match video.color_range {
                ColorRange::Unspecified => 0,
                ColorRange::Limited => 1,
                ColorRange::Full => 2,
            });
            put(bytes, [video.primaries, video.transfer, video.matrix]);
            let hdr = video.hdr;
            bytes.push(
                u8::from(hdr.pq)
                    | u8::from(hdr.hlg) << 1
                    | u8::from(hdr.mastering_display) << 2
                    | u8::from(hdr.content_light_level) << 3
                    | u8::from(hdr.dolby_vision) << 4,
            );
        }
        StreamDetail::Audio(audio) => {
            put(bytes, audio.sample_rate.to_le_bytes());
            put(bytes, audio.channels.to_le_bytes());
        }
        _ => {}
    }
}

pub fn encode_header(info: &ContainerInfo) -> Vec<u8> {
    let mut bytes = MAGIC.to_vec();
    put_str(&mut bytes, &info.container);
    put_opt(&mut bytes, info.duration_micros);
    put_opt(&mut bytes, info.declared_packets);
    put_opt(&mut bytes, info.bitrate_bps);
    put(&mut bytes, info.elements.to_le_bytes());
    put(&mut bytes, info.nesting_depth.to_le_bytes());
    put(&mut bytes, (info.streams.len() as u16).to_le_bytes());
    for stream in &info.streams {
        put_stream(&mut bytes, stream);
    }
    put(&mut bytes, (info.chapters.len() as u16).to_le_bytes());
    for chapter in &info.chapters {
        put(&mut bytes, chapter.start_micros.to_le_bytes());
        put(&mut bytes, chapter.end_micros.to_le_bytes());
        put_str(&mut bytes, chapter.title.as_deref().unwrap_or(""));
    }
    put(&mut bytes, (info.metadata.len() as u16).to_le_bytes());
    for (key, value) in &info.metadata {
        put_str(&mut bytes, key);
        put_str(&mut bytes, value);
    }
    bytes
}

pub fn encode_packet(packet: &Packet) -> Vec<u8> {
    let mut bytes = (packet.stream as u16).to_le_bytes().to_vec();
    bytes.push(
        u8::from(packet.keyframe)
            | u8::from(packet.pts.is_some()) << 1
            | u8::from(packet.dts.is_some()) << 2,
    );
    put(&mut bytes, packet.pts.unwrap_or(0).to_le_bytes());
    put(&mut bytes, packet.dts.unwrap_or(0).to_le_bytes());
    put(&mut bytes, packet.duration.to_le_bytes());
    put(&mut bytes, (packet.data.len() as u32).to_le_bytes());
    put(&mut bytes, &packet.data);
    bytes
}

pub fn trailer(marker: u16, count: u32) -> Vec<u8> {
    let mut bytes = marker.to_le_bytes().to_vec();
    put(&mut bytes, count.to_le_bytes());
    bytes
}

pub fn elements_trailer(count: u32) -> Vec<u8> {
    trailer(TRAILER_ELEMENTS, count)
}

pub fn depth_trailer(depth: u32) -> Vec<u8> {
    trailer(TRAILER_DEPTH, depth)
}

pub fn write_file(path: &Path, info: &ContainerInfo, packets: &[Packet], tail: &[u8]) {
    let mut bytes = encode_header(info);
    for packet in packets {
        put(&mut bytes, encode_packet(packet));
    }
    put(&mut bytes, tail);
    std::fs::write(path, bytes).unwrap();
}

struct Reader<R>(R);

impl<R: Read> Reader<R> {
    fn array<const N: usize>(&mut self) -> std::io::Result<[u8; N]> {
        let mut bytes = [0; N];
        self.0.read_exact(&mut bytes)?;
        Ok(bytes)
    }

    fn u8(&mut self) -> std::io::Result<u8> {
        Ok(self.array::<1>()?[0])
    }

    fn u16(&mut self) -> std::io::Result<u16> {
        Ok(u16::from_le_bytes(self.array()?))
    }

    fn u32(&mut self) -> std::io::Result<u32> {
        Ok(u32::from_le_bytes(self.array()?))
    }

    fn u64(&mut self) -> std::io::Result<u64> {
        Ok(u64::from_le_bytes(self.array()?))
    }

    fn i64(&mut self) -> std::io::Result<i64> {
        Ok(i64::from_le_bytes(self.array()?))
    }

    fn opt(&mut self) -> std::io::Result<Option<u64>> {
        Ok(Some(self.u64()?).filter(|value| *value != UNKNOWN))
    }

    fn text(&mut self) -> std::io::Result<String> {
        let length = usize::from(self.u16()?);
        let mut bytes = vec![0; length];
        self.0.read_exact(&mut bytes)?;
        Ok(String::from_utf8_lossy(&bytes).into_owned())
    }

    fn codec(&mut self) -> std::io::Result<Codec> {
        Ok(match self.u8()? {
            255 => Codec::Other(self.text()?),
            index => KNOWN_CODECS[usize::from(index)].clone(),
        })
    }

    fn stream(&mut self) -> std::io::Result<StreamInfo> {
        let kind = self.u8()?;
        let codec = self.codec()?;
        let timebase = Timebase {
            num: self.u32()?,
            den: self.u32()?,
        };
        let bitrate_bps = self.opt()?;
        let declared_packets = self.opt()?;
        let mut edit_list = Vec::new();
        for _ in 0..self.u16()? {
            edit_list.push(EditSegment {
                media_time: self.i64()?,
                duration: self.u64()?,
                rate_num: i16::from_le_bytes(self.array()?),
                rate_den: i16::from_le_bytes(self.array()?),
            });
        }
        let detail = match kind {
            0 => {
                let width = self.u32()?;
                let height = self.u32()?;
                let variable = self.u8()? == 1;
                let (num, den) = (self.u32()?, self.u32()?);
                let frame_rate = if variable {
                    FrameRate::Variable {
                        average: (den > 0).then_some((num, den)),
                    }
                } else {
                    FrameRate::Constant { num, den }
                };
                let rotation = match self.u8()? {
                    0 => Rotation::None,
                    1 => Rotation::Quarter,
                    2 => Rotation::Half,
                    _ => Rotation::ThreeQuarters,
                };
                let color_range = match self.u8()? {
                    0 => ColorRange::Unspecified,
                    1 => ColorRange::Limited,
                    _ => ColorRange::Full,
                };
                let [primaries, transfer, matrix] = self.array()?;
                let flags = self.u8()?;
                StreamDetail::Video(VideoParams {
                    width,
                    height,
                    frame_rate,
                    rotation,
                    color_range,
                    primaries,
                    transfer,
                    matrix,
                    hdr: Hdr {
                        pq: flags & 1 != 0,
                        hlg: flags & 2 != 0,
                        mastering_display: flags & 4 != 0,
                        content_light_level: flags & 8 != 0,
                        dolby_vision: flags & 16 != 0,
                    },
                })
            }
            1 => StreamDetail::Audio(AudioParams {
                sample_rate: self.u32()?,
                channels: self.u16()?,
            }),
            2 => StreamDetail::Subtitle,
            3 => StreamDetail::Data,
            _ => StreamDetail::Attachment,
        };
        Ok(StreamInfo {
            codec,
            timebase,
            bitrate_bps,
            declared_packets,
            edit_list,
            detail,
            config: StreamConfig::default(),
        })
    }
}

pub struct TestDemuxer {
    reader: Reader<BufReader<File>>,
    info: ContainerInfo,
    guard: StructureGuard,
    pub reads: u64,
}

impl TestDemuxer {
    pub fn open(path: &Path) -> Self {
        Self::open_with(path, &VideoLimits::default())
    }

    pub fn open_with(path: &Path, limits: &VideoLimits) -> Self {
        let mut reader = Reader(BufReader::new(File::open(path).unwrap()));
        assert_eq!(&reader.array::<4>().unwrap(), MAGIC);
        let container = reader.text().unwrap();
        let duration_micros = reader.opt().unwrap();
        let declared_packets = reader.opt().unwrap();
        let bitrate_bps = reader.opt().unwrap();
        let elements = reader.u64().unwrap();
        let nesting_depth = reader.u32().unwrap();
        let streams = (0..reader.u16().unwrap())
            .map(|_| reader.stream().unwrap())
            .collect();
        let chapters = (0..reader.u16().unwrap())
            .map(|_| Chapter {
                start_micros: reader.u64().unwrap(),
                end_micros: reader.u64().unwrap(),
                title: Some(reader.text().unwrap()).filter(|title| !title.is_empty()),
            })
            .collect();
        let metadata = (0..reader.u16().unwrap())
            .map(|_| (reader.text().unwrap(), reader.text().unwrap()))
            .collect();
        Self {
            reader,
            info: ContainerInfo {
                container,
                streams,
                chapters,
                metadata,
                duration_micros,
                bitrate_bps,
                declared_packets,
                elements,
                nesting_depth,
                brand: None,
            },
            guard: StructureGuard::new(limits),
            reads: 0,
        }
    }
}

impl Demuxer for TestDemuxer {
    fn info(&self) -> &ContainerInfo {
        &self.info
    }

    fn next_packet(&mut self) -> Result<Option<Packet>, CodecError> {
        let reader = &mut self.reader;
        let stream = match reader.u16() {
            Ok(stream) => stream,
            Err(error) if error.kind() == std::io::ErrorKind::UnexpectedEof => return Ok(None),
            Err(error) => return Err(error.into()),
        };
        if stream == TRAILER_ELEMENTS || stream == TRAILER_DEPTH {
            let count = reader.u32()?;
            for _ in 0..count {
                if stream == TRAILER_ELEMENTS {
                    self.guard.element()?;
                } else {
                    self.guard.enter()?;
                }
            }
            return Ok(None);
        }
        self.reads += 1;
        let flags = reader.u8()?;
        let pts = reader.i64()?;
        let dts = reader.i64()?;
        let duration = reader.u64()?;
        let length = reader.u32()? as usize;
        let mut data = vec![0; length];
        reader.0.read_exact(&mut data)?;
        Ok(Some(Packet {
            stream: usize::from(stream),
            pts: (flags & 2 != 0).then_some(pts),
            dts: (flags & 4 != 0).then_some(dts),
            duration,
            keyframe: flags & 1 != 0,
            data,
        }))
    }

    fn working_set_bytes(&self) -> usize {
        0
    }
}

pub fn full_caps(container: &'static str) -> MuxerCaps {
    MuxerCaps {
        container,
        codecs: KNOWN_CODECS.to_vec(),
        chapters: true,
        metadata: true,
        timed_text: false,
        audio_only: false,
    }
}

pub struct TestMuxer {
    caps: MuxerCaps,
    pub begun: Option<ContainerInfo>,
    pub written: Vec<Packet>,
    pub fail_after: Option<usize>,
    pub working_set: usize,
    pub cancel_in_finish: Option<ConversionCancellation>,
}

impl TestMuxer {
    pub fn new() -> Self {
        Self::with_caps(full_caps(TEST_CONTAINER))
    }

    pub fn with_caps(caps: MuxerCaps) -> Self {
        Self {
            caps,
            begun: None,
            written: Vec::new(),
            fail_after: None,
            working_set: 0,
            cancel_in_finish: None,
        }
    }
}

impl Muxer for TestMuxer {
    fn caps(&self) -> &MuxerCaps {
        &self.caps
    }

    fn begin(&mut self, sink: &mut dyn MuxSink, output: &ContainerInfo) -> Result<(), CodecError> {
        sink.write_all(&encode_header(output))?;
        self.begun = Some(output.clone());
        Ok(())
    }

    fn write_packet(&mut self, sink: &mut dyn MuxSink, packet: &Packet) -> Result<(), CodecError> {
        if self.fail_after == Some(self.written.len()) {
            return Err(CodecError::Damaged(
                "the test muxer was told to fail".into(),
            ));
        }
        sink.write_all(&encode_packet(packet))?;
        self.written.push(packet.clone());
        Ok(())
    }

    fn finish(&mut self, _sink: &mut dyn MuxSink) -> Result<(), CodecError> {
        if let Some(cancellation) = &self.cancel_in_finish {
            cancellation.cancel();
        }
        Ok(())
    }

    fn working_set_bytes(&self) -> usize {
        self.working_set
    }
}

pub struct FakeDisk(pub Option<u64>);

impl DiskSpace for FakeDisk {
    fn available(&self, _directory: &Path) -> Option<u64> {
        self.0
    }
}

pub fn video_stream(codec: Codec) -> StreamInfo {
    StreamInfo {
        codec,
        timebase: VIDEO_TIMEBASE,
        bitrate_bps: Some(4_000_000),
        declared_packets: None,
        edit_list: Vec::new(),
        detail: StreamDetail::Video(VideoParams {
            width: 1920,
            height: 1080,
            frame_rate: FrameRate::Constant { num: 30, den: 1 },
            rotation: Rotation::None,
            color_range: ColorRange::Limited,
            primaries: 1,
            transfer: 1,
            matrix: 1,
            hdr: Hdr::default(),
        }),
        config: StreamConfig::default(),
    }
}

pub fn audio_stream(codec: Codec) -> StreamInfo {
    StreamInfo {
        codec,
        timebase: AUDIO_TIMEBASE,
        bitrate_bps: Some(128_000),
        declared_packets: None,
        edit_list: Vec::new(),
        detail: StreamDetail::Audio(AudioParams {
            sample_rate: 48_000,
            channels: 2,
        }),
        config: StreamConfig::default(),
    }
}

pub fn other_stream(detail: StreamDetail) -> StreamInfo {
    StreamInfo {
        codec: Codec::Other("other".to_string()),
        timebase: Timebase { num: 1, den: 1_000 },
        bitrate_bps: None,
        declared_packets: None,
        edit_list: Vec::new(),
        detail,
        config: StreamConfig::default(),
    }
}

pub fn info(container: &str, streams: Vec<StreamInfo>) -> ContainerInfo {
    ContainerInfo {
        container: container.to_string(),
        streams,
        ..ContainerInfo::default()
    }
}

pub fn standard_info() -> ContainerInfo {
    info(
        TEST_CONTAINER,
        vec![video_stream(Codec::H264), audio_stream(Codec::Aac)],
    )
}

fn payload(stream: usize, index: u64) -> Vec<u8> {
    (0..16 + (index % 7) * 5)
        .map(|byte| (byte * 31 + stream as u64 * 17 + index * 13) as u8)
        .collect()
}

pub fn video_packets(stream: usize, frames: u64, reordered: bool) -> Vec<Packet> {
    let coded: Vec<u64> = if reordered {
        let mut order = Vec::new();
        let mut base = 0;
        while base < frames {
            let group = [0, 3, 1, 2];
            order.extend(
                group
                    .iter()
                    .map(|offset| base + offset)
                    .filter(|n| *n < frames),
            );
            base += 4;
        }
        order
    } else {
        (0..frames).collect()
    };
    let lead = if reordered { 2 * FRAME_TICKS as i64 } else { 0 };
    coded
        .into_iter()
        .enumerate()
        .map(|(decode_index, display)| Packet {
            stream,
            pts: Some(display as i64 * FRAME_TICKS as i64 + lead),
            dts: Some(decode_index as i64 * FRAME_TICKS as i64),
            duration: FRAME_TICKS,
            keyframe: display % 12 == 0,
            data: payload(stream, display),
        })
        .collect()
}

pub fn audio_packets(stream: usize, seconds_of_frames: u64) -> Vec<Packet> {
    let total_ticks = seconds_of_frames * FRAME_TICKS * 48_000 / 90_000;
    (0..total_ticks.div_ceil(AUDIO_TICKS))
        .map(|index| Packet {
            stream,
            pts: Some((index * AUDIO_TICKS) as i64),
            dts: Some((index * AUDIO_TICKS) as i64),
            duration: AUDIO_TICKS,
            keyframe: true,
            data: payload(stream, index),
        })
        .collect()
}

pub fn micros(packet: &Packet, timebase: Timebase) -> i64 {
    timebase.to_micros(packet.decode_time().unwrap())
}

pub fn interleave(mut video: Vec<Packet>, mut audio: Vec<Packet>) -> Vec<Packet> {
    video.append(&mut audio);
    video.sort_by_key(|packet| {
        let timebase = if packet.stream == 0 {
            VIDEO_TIMEBASE
        } else {
            AUDIO_TIMEBASE
        };
        (micros(packet, timebase), packet.stream)
    });
    video
}

pub fn standard_packets(frames: u64, reordered: bool) -> Vec<Packet> {
    interleave(
        video_packets(0, frames, reordered),
        audio_packets(1, frames),
    )
}

pub fn read_back(path: &Path) -> (ContainerInfo, Vec<Packet>) {
    let mut demuxer = TestDemuxer::open(path);
    let mut packets = Vec::new();
    while let Some(packet) = demuxer.next_packet().unwrap() {
        packets.push(packet);
    }
    (demuxer.info().clone(), packets)
}

pub struct Run<'a> {
    pub options: VideoOptions,
    pub limits: VideoLimits,
    pub on_existing: OnExisting,
    pub cancellation: ConversionCancellation,
    pub disk: &'a dyn DiskSpace,
}

pub static UNKNOWN_DISK: UnknownDiskSpace = UnknownDiskSpace;

impl Default for Run<'static> {
    fn default() -> Self {
        Self {
            options: VideoOptions::default(),
            limits: VideoLimits::default(),
            on_existing: OnExisting::Replace,
            cancellation: ConversionCancellation::new(),
            disk: &UNKNOWN_DISK,
        }
    }
}

impl Run<'_> {
    pub fn execute(
        &self,
        input: &Path,
        output: &Path,
        demuxer: &mut TestDemuxer,
        muxer: &mut TestMuxer,
        progress: impl FnMut(VideoProgress),
    ) -> Result<VideoReport, VideoError> {
        convert_video(
            &VideoRequest {
                input,
                output,
                options: &self.options,
                limits: &self.limits,
                on_existing: self.on_existing,
                cancellation: &self.cancellation,
                disk: self.disk,
            },
            demuxer,
            muxer,
            progress,
        )
    }

    pub fn execute_file(
        &self,
        input: &Path,
        output: &Path,
        muxer: &mut TestMuxer,
        progress: impl FnMut(VideoProgress),
    ) -> Result<VideoReport, VideoError> {
        self.execute(
            input,
            output,
            &mut TestDemuxer::open(input),
            muxer,
            progress,
        )
    }
}

pub struct Converted {
    pub result: Result<VideoReport, VideoError>,
    pub muxer: TestMuxer,
    pub output: std::path::PathBuf,
    pub dir: tempfile::TempDir,
}

pub fn convert(info: &ContainerInfo, packets: &[Packet], run: &Run<'_>) -> Converted {
    convert_with(info, packets, &[], run, TestMuxer::new())
}

pub fn prepare(
    info: &ContainerInfo,
    packets: &[Packet],
    tail: &[u8],
) -> (tempfile::TempDir, std::path::PathBuf, std::path::PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("in.tv");
    let output = dir.path().join("out.tv");
    write_file(&input, info, packets, tail);
    (dir, input, output)
}

pub fn convert_with(
    info: &ContainerInfo,
    packets: &[Packet],
    tail: &[u8],
    run: &Run<'_>,
    mut muxer: TestMuxer,
) -> Converted {
    let (dir, input, output) = prepare(info, packets, tail);
    let mut demuxer = TestDemuxer::open_with(&input, &run.limits);
    let result = run.execute(&input, &output, &mut demuxer, &mut muxer, |_| {});
    Converted {
        result,
        muxer,
        output,
        dir,
    }
}

pub fn refusal_kind(result: &Result<VideoReport, VideoError>) -> &'static str {
    result.as_ref().unwrap_err().kind()
}

pub fn refusal_text(result: &Result<VideoReport, VideoError>) -> String {
    result.as_ref().unwrap_err().to_string()
}
