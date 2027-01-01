use std::io::Cursor;
use std::path::{Path, PathBuf};

use iqleb_core::video::{
    AudioFile, AudioFileMuxer, AudioParams, Codec, CodecError, Container, ContainerInfo, Demuxer,
    MatroskaDemuxer, MatroskaMuxer, Muxer, Packet, StreamConfig, StreamDetail, StreamInfo,
    StreamKind, Timebase, VideoLimits,
};
use iqleb_core::{convert, OutputFormat};

use crate::common::options::options_for;
use crate::common::video::fixture;

const MAX_SEGMENTS: usize = 255;
const LONG_COPIES: usize = 15;

fn vorbis_output() -> ContainerInfo {
    let mut config = vec![2, 30, 5];
    config.extend([1; 30]);
    config.extend([3; 5]);
    config.extend([5; 8]);
    ContainerInfo {
        streams: vec![StreamInfo {
            codec: Codec::Vorbis,
            timebase: Timebase::MICROS,
            bitrate_bps: None,
            declared_packets: None,
            edit_list: Vec::new(),
            detail: StreamDetail::Audio(AudioParams {
                sample_rate: 48_000,
                channels: 2,
            }),
            config: StreamConfig {
                codec_private: config,
                ..Default::default()
            },
        }],
        ..Default::default()
    }
}

fn packet(length: usize) -> Packet {
    Packet {
        stream: 0,
        pts: Some(0),
        dts: Some(0),
        duration: 1000,
        keyframe: true,
        data: vec![0; length],
    }
}

fn started() -> (AudioFileMuxer, Cursor<Vec<u8>>) {
    let mut muxer = AudioFileMuxer::new(AudioFile::OggVorbis);
    let mut sink = Cursor::new(Vec::new());
    muxer.begin(&mut sink, &vorbis_output()).unwrap();
    (muxer, sink)
}

fn pages(bytes: &[u8]) -> usize {
    bytes.windows(4).filter(|window| window == b"OggS").count()
}

#[test]
fn a_packet_that_cannot_fit_one_ogg_page_is_refused() {
    let (mut muxer, mut sink) = started();
    let result = muxer.write_packet(&mut sink, &packet(MAX_SEGMENTS * 255));
    assert!(matches!(result, Err(CodecError::Unsupported(_))));
    assert_eq!(pages(sink.get_ref()), 2);
}

#[test]
fn a_packet_filling_every_segment_of_a_page_is_accepted_alone() {
    let (mut muxer, mut sink) = started();
    muxer
        .write_packet(&mut sink, &packet((MAX_SEGMENTS - 1) * 255))
        .unwrap();
    muxer.finish(&mut sink).unwrap();
    assert_eq!(pages(sink.get_ref()), 3);
}

fn ogg_granules(bytes: &[u8]) -> Vec<(u8, u64)> {
    let mut out = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        assert_eq!(&bytes[at..at + 4], b"OggS");
        let flags = bytes[at + 5];
        let granule = u64::from_le_bytes(bytes[at + 6..at + 14].try_into().unwrap());
        let segments = usize::from(bytes[at + 26]);
        let lacing = &bytes[at + 27..at + 27 + segments];
        let body: usize = lacing.iter().map(|lace| usize::from(*lace)).sum();
        out.push((flags, granule));
        at += 27 + segments + body;
    }
    out
}

fn wav_frames(bytes: &[u8]) -> u64 {
    assert_eq!(&bytes[..4], b"RIFF");
    let mut at = 12;
    let mut block_align = 0_u16;
    loop {
        let len = u32::from_le_bytes(bytes[at + 4..at + 8].try_into().unwrap());
        match &bytes[at..at + 4] {
            b"fmt " => {
                block_align = u16::from_le_bytes(bytes[at + 20..at + 22].try_into().unwrap());
            }
            b"data" => return u64::from(len) / u64::from(block_align),
            _ => {}
        }
        at += 8 + len as usize + len as usize % 2;
    }
}

fn real_vorbis_source() -> (ContainerInfo, usize, Option<Packet>, Vec<Packet>) {
    let mut demuxer =
        MatroskaDemuxer::open(&fixture("webm-vp8-vorbis.webm"), &VideoLimits::default()).unwrap();
    let mut info = demuxer.info().clone();
    info.duration_micros = None;
    let audio_index = info
        .streams
        .iter()
        .position(|stream| stream.codec == Codec::Vorbis)
        .unwrap();
    let video_index = info
        .streams
        .iter()
        .position(|stream| stream.kind() == StreamKind::Video);
    let mut first_video = None;
    let mut audio = Vec::new();
    while let Some(packet) = demuxer.next_packet().unwrap() {
        if packet.stream == audio_index {
            audio.push(packet);
        } else if Some(packet.stream) == video_index && first_video.is_none() {
            first_video = Some(packet);
        }
    }
    (info, audio_index, first_video, audio)
}

fn repeated_vorbis_packets(audio: &[Packet], copies: usize) -> Vec<Packet> {
    let first = audio[0].pts.unwrap_or(0);
    let last = audio.last().unwrap();
    let span = last.pts.unwrap_or(first) - first + i64::try_from(last.duration).unwrap_or(0).max(1);
    let mut out = Vec::with_capacity(audio.len() * copies);
    for copy in 0..copies {
        let shift = span * copy as i64;
        for packet in audio {
            let mut next = packet.clone();
            next.pts = next.pts.map(|pts| pts + shift);
            next.dts = next.dts.map(|dts| dts + shift);
            out.push(next);
        }
    }
    out
}

fn mux_long_vorbis(
    dir: &Path,
    container: Container,
    info: &ContainerInfo,
    first_video: Option<&Packet>,
    audio: &[Packet],
) -> PathBuf {
    let mut muxer = MatroskaMuxer::new(container);
    let mut sink = Cursor::new(Vec::new());
    muxer.begin(&mut sink, info).unwrap();
    if let Some(video) = first_video {
        muxer.write_packet(&mut sink, video).unwrap();
    }
    for packet in audio {
        muxer.write_packet(&mut sink, packet).unwrap();
    }
    muxer.finish(&mut sink).unwrap();
    let name = if container == Container::Mkv {
        "long.mkv"
    } else {
        "long.webm"
    };
    let path = dir.join(name);
    std::fs::write(&path, sink.into_inner()).unwrap();
    path
}

fn mux_ogg(stream: StreamInfo, packets: &[Packet]) -> Vec<u8> {
    let info = ContainerInfo {
        streams: vec![stream],
        ..Default::default()
    };
    let mut muxer = AudioFileMuxer::new(AudioFile::OggVorbis);
    let mut sink = Cursor::new(Vec::new());
    muxer.begin(&mut sink, &info).unwrap();
    for packet in packets {
        let mut routed = packet.clone();
        routed.stream = 0;
        muxer.write_packet(&mut sink, &routed).unwrap();
    }
    muxer.finish(&mut sink).unwrap();
    sink.into_inner()
}

#[test]
fn packets_overflowing_the_segment_table_start_a_new_page() {
    let (mut muxer, mut sink) = started();
    muxer
        .write_packet(&mut sink, &packet((MAX_SEGMENTS - 1) * 255))
        .unwrap();
    assert_eq!(pages(sink.get_ref()), 2);
    muxer.write_packet(&mut sink, &packet(10)).unwrap();
    assert_eq!(pages(sink.get_ref()), 3);
    muxer.finish(&mut sink).unwrap();
    assert_eq!(pages(sink.get_ref()), 4);
    let granules = ogg_granules(sink.get_ref());
    assert!(granules.iter().all(|(_, granule)| *granule != u64::MAX));
}

#[test]
fn a_long_vorbis_track_in_webm_and_mkv_converts_to_every_audio_target() {
    let (info, audio_index, first_video, audio) = real_vorbis_source();
    let repeated = repeated_vorbis_packets(&audio, LONG_COPIES);
    let ogg = mux_ogg(info.streams[audio_index].clone(), &repeated);
    let granules = ogg_granules(&ogg);
    assert!(granules.len() >= 5, "{}", granules.len());
    assert!(granules.iter().all(|(_, granule)| *granule != u64::MAX));
    assert!(granules.windows(2).all(|pair| pair[0].1 <= pair[1].1));
    let last_granule = granules.last().unwrap().1;
    assert!(last_granule > 0);

    let dir = tempfile::tempdir().unwrap();
    let single_wav = dir.path().join("single.wav");
    convert(
        &fixture("webm-vp8-vorbis.webm"),
        &single_wav,
        &options_for(OutputFormat::Wav),
        |_| {},
    )
    .unwrap();
    let single_frames = wav_frames(&std::fs::read(&single_wav).unwrap());
    assert!(last_granule > single_frames * (LONG_COPIES as u64 - 1));

    let webm = mux_long_vorbis(
        dir.path(),
        Container::WebM,
        &info,
        first_video.as_ref(),
        &repeated,
    );
    let mkv = mux_long_vorbis(
        dir.path(),
        Container::Mkv,
        &info,
        first_video.as_ref(),
        &repeated,
    );
    for target in [
        OutputFormat::Wav,
        OutputFormat::Aiff,
        OutputFormat::Flac,
        OutputFormat::M4a,
        OutputFormat::Caf,
        OutputFormat::Au,
    ] {
        let out = dir.path().join(format!("webm.{}", target.extension()));
        convert(&webm, &out, &options_for(target), |_| {}).unwrap();
        let bytes = std::fs::read(&out).unwrap();
        assert!(!bytes.is_empty());
        if target == OutputFormat::Wav {
            assert_eq!(wav_frames(&bytes), last_granule);
        }
    }
    for target in [OutputFormat::Wav, OutputFormat::Flac] {
        let out = dir.path().join(format!("mkv.{}", target.extension()));
        convert(&mkv, &out, &options_for(target), |_| {}).unwrap();
        let bytes = std::fs::read(&out).unwrap();
        assert!(!bytes.is_empty());
        if target == OutputFormat::Wav {
            assert_eq!(wav_frames(&bytes), last_granule);
        }
    }
}

#[test]
fn multi_page_real_vorbis_granules_count_decoded_samples_without_timestamps() {
    let (info, audio_index, _, audio) = real_vorbis_source();
    let repeated: Vec<Packet> = repeated_vorbis_packets(&audio, LONG_COPIES)
        .into_iter()
        .map(|mut packet| {
            packet.pts = Some(10_000_000);
            packet.dts = None;
            packet.duration = 0;
            packet
        })
        .collect();
    let ogg = mux_ogg(info.streams[audio_index].clone(), &repeated);
    let granules = ogg_granules(&ogg);
    assert!(granules.len() >= 5, "{}", granules.len());
    assert!(granules.iter().all(|(_, granule)| *granule != u64::MAX));
    let audio_granules = &granules[2..];
    assert!(audio_granules.windows(2).all(|pair| pair[0].1 < pair[1].1));
    let last_granule = granules.last().unwrap().1;

    let dir = tempfile::tempdir().unwrap();
    let ogg_path = dir.path().join("staged.ogg");
    let wav_path = dir.path().join("decoded.wav");
    std::fs::write(&ogg_path, &ogg).unwrap();
    convert(
        &ogg_path,
        &wav_path,
        &options_for(OutputFormat::Wav),
        |_| {},
    )
    .unwrap();
    assert_eq!(wav_frames(&std::fs::read(&wav_path).unwrap()), last_granule);
}
