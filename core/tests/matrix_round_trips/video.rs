use super::mpeg_sources::{h264_aac_program_stream, mp3_program_stream, mp3_transport_stream};
use super::support::{converted, fixture, to, write};
use iqleb_core::video::{open_demuxer, Demuxer, StreamInfo, StreamKind, VideoLimits};
use iqleb_core::{allowed_outputs, convert, Family, InputFormat, OutputFormat};
use std::path::Path;

use OutputFormat::{Aiff, Au, Caf, Flac, M4a, M4v, Mkv, Mov, Mp4, ThreeG2, ThreeGp, Wav, Webm};

const ALAC: &str = "mov-mpeg4-alac.mov";
const VP9_OPUS: &str = "mp4-vp9-opus.mp4";

fn video_fixture(name: &str) -> Vec<u8> {
    std::fs::read(fixture(&format!("video/{name}"))).unwrap()
}

fn av_streams(path: &Path) -> Vec<(StreamInfo, usize)> {
    let mut demuxer = open_demuxer(path, &VideoLimits::default()).unwrap();
    let streams = demuxer.info().streams.clone();
    let mut packets = vec![0; streams.len()];
    while let Some(packet) = demuxer.next_packet().unwrap() {
        packets[packet.stream] += 1;
    }
    streams
        .into_iter()
        .zip(packets)
        .filter(|(stream, _)| matches!(stream.kind(), StreamKind::Video | StreamKind::Audio))
        .collect()
}

fn check(source: &Path, output: OutputFormat) {
    let made = converted(source, &to(output), "made");
    let magic: Option<(usize, &[u8])> = match output {
        Wav => Some((0, b"RIFF")),
        Aiff => Some((0, b"FORM")),
        Flac => Some((0, b"fLaC")),
        Caf => Some((0, b"caff")),
        Au => Some((0, b".snd")),
        M4a => Some((4, b"ftyp")),
        _ => None,
    };
    if let Some((at, magic)) = magic {
        let bytes = std::fs::read(&made).unwrap();
        assert!(bytes.len() > 100, "{output}: {} bytes", bytes.len());
        assert_eq!(&bytes[at..at + magic.len()], magic, "{output}");
        return;
    }
    let before = av_streams(source);
    let after = av_streams(&made);
    assert!(!after.is_empty(), "{}: nothing carried", made.display());
    for (stream, packets) in after {
        let (_, original) = before
            .iter()
            .find(|(candidate, _)| candidate.codec == stream.codec)
            .unwrap_or_else(|| panic!("{output}: {:?} is not in the source", stream.codec));
        assert_eq!(packets, *original, "{output}: {:?}", stream.codec);
    }
}

fn every_output(input: InputFormat, source: impl Fn(OutputFormat) -> (&'static str, Vec<u8>)) {
    assert_eq!(input.family(), Family::Video);
    for &output in allowed_outputs(input) {
        let (name, bytes) = source(output);
        let dir = tempfile::tempdir().unwrap();
        check(&write(dir.path(), name, &bytes), output);
    }
}

#[test]
fn every_mp4_route_converts() {
    every_output(InputFormat::Mp4, |output| {
        let from = match output {
            Wav | Aiff | Flac | Caf | Au => "mp4-h264-flac.mp4",
            Webm => VP9_OPUS,
            _ => "mp4-h264-aac.mp4",
        };
        ("source.mp4", video_fixture(from))
    });
}

#[test]
fn every_mov_route_converts() {
    every_output(InputFormat::Mov, |output| {
        let from = match output {
            Webm => VP9_OPUS,
            ThreeGp | ThreeG2 => "mp4-h264-aac.mp4",
            _ => ALAC,
        };
        ("source.mov", video_fixture(from))
    });
}

#[test]
fn every_m4v_route_converts() {
    every_output(InputFormat::M4v, |output| {
        let from = match output {
            Wav | Aiff | Flac | Caf | Au => ALAC,
            Webm => VP9_OPUS,
            _ => "itunes-h264-aac.m4v",
        };
        ("source.m4v", video_fixture(from))
    });
}

#[test]
fn every_mkv_route_converts() {
    every_output(InputFormat::Mkv, |output| {
        let from = match output {
            Wav | Aiff | Flac | Caf | Au => "mkv-h264-flac.mkv",
            Webm => "mkv-vp9-opus-chapters.mkv",
            _ => "mkv-h264-two-aac-subtitle.mkv",
        };
        ("source.mkv", video_fixture(from))
    });
}

#[test]
fn every_webm_route_converts() {
    every_output(InputFormat::Webm, |output| {
        let from = match output {
            Mov | ThreeGp | ThreeG2 => "mkv-h264-two-aac-subtitle.mkv",
            Mp4 | M4v => "mkv-vp9-opus-chapters.mkv",
            _ => "webm-vp8-vorbis.webm",
        };
        ("source.webm", video_fixture(from))
    });
}

#[test]
fn every_3gp_route_converts() {
    every_output(InputFormat::ThreeGp, |output| {
        let from = match output {
            Wav | Aiff | Flac | Caf | Au => ALAC,
            Webm => VP9_OPUS,
            M4a | Mkv => "mp4-h264-aac.mp4",
            _ => "phone-h263-amr.3gp",
        };
        ("source.3gp", video_fixture(from))
    });
}

#[test]
fn every_3g2_route_converts() {
    every_output(InputFormat::ThreeG2, |output| {
        let from = match output {
            Wav | Aiff | Flac | Caf | Au => ALAC,
            Webm => VP9_OPUS,
            _ => "phone-mpeg4-aac.3g2",
        };
        ("source.3g2", video_fixture(from))
    });
}

#[test]
fn every_transport_stream_route_its_codecs_allow_converts() {
    for &output in allowed_outputs(InputFormat::Mpegts) {
        let bytes = match output {
            Wav | Aiff | Flac | Caf | Au => mp3_transport_stream(),
            _ => video_fixture("ts-h264-aac-adts.ts"),
        };
        let dir = tempfile::tempdir().unwrap();
        check(&write(dir.path(), "source.ts", &bytes), output);
    }
}

#[test]
fn every_program_stream_route_its_codecs_allow_converts() {
    for &output in allowed_outputs(InputFormat::Mpegps) {
        let bytes = match output {
            Wav | Aiff | Flac | Caf | Au => mp3_program_stream(),
            _ => h264_aac_program_stream(),
        };
        let dir = tempfile::tempdir().unwrap();
        check(&write(dir.path(), "source.mpg", &bytes), output);
    }
}

#[test]
fn webm_is_not_offered_for_mpeg_streams_which_hold_nothing_it_can_carry() {
    for (format, name, bytes) in [
        (
            InputFormat::Mpegts,
            "source.ts",
            video_fixture("ts-h264-aac-adts.ts"),
        ),
        (
            InputFormat::Mpegps,
            "source.mpg",
            video_fixture("mpg-mpeg2-mp2.mpg"),
        ),
    ] {
        assert!(!allowed_outputs(format).contains(&Webm), "{name}");
        let dir = tempfile::tempdir().unwrap();
        let source = write(dir.path(), name, &bytes);
        let output = dir.path().join("made.webm");
        let error = convert(&source, &output, &to(Webm), |_| {}).unwrap_err();
        assert_eq!(error.kind(), "unsupported-conversion", "{name}: {error}");
        assert!(!output.exists());
    }
}
