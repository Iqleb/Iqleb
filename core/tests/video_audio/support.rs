pub use crate::common::video::fixture;
use std::path::{Path, PathBuf};

use iqleb_core::video::{open_demuxer, Demuxer, Packet, StreamKind, VideoLimits, VideoSelection};
use iqleb_core::{convert, ConvertOptions, ConvertReport, IqlebError, OutputFormat};

pub struct Extracted {
    pub dir: tempfile::TempDir,
    pub output: PathBuf,
    pub result: Result<ConvertReport, IqlebError>,
}

pub fn extract_stream(name: &str, to: OutputFormat, audio_stream: Option<usize>) -> Extracted {
    let dir = tempfile::tempdir().unwrap();
    let output = dir.path().join(format!("out.{}", to.extension()));
    let options = ConvertOptions {
        to,
        video: VideoSelection {
            video_stream: None,
            audio_stream,
        },
        ..Default::default()
    };
    let result = convert(&fixture(name), &output, &options, |_| {});
    Extracted {
        dir,
        output,
        result,
    }
}

pub fn extract(name: &str, to: OutputFormat) -> Extracted {
    extract_stream(name, to, None)
}

pub fn audio_packets(path: &Path, stream: Option<usize>) -> Vec<Packet> {
    let mut demuxer = open_demuxer(path, &VideoLimits::default()).unwrap();
    let index = stream.unwrap_or_else(|| {
        demuxer
            .info()
            .streams
            .iter()
            .position(|s| s.kind() == StreamKind::Audio)
            .unwrap()
    });
    let mut packets = Vec::new();
    while let Some(packet) = demuxer.next_packet().unwrap() {
        if packet.stream == index {
            packets.push(packet);
        }
    }
    packets
}

pub fn audio_streams(name: &str) -> Vec<usize> {
    let demuxer = open_demuxer(&fixture(name), &VideoLimits::default()).unwrap();
    demuxer
        .info()
        .streams
        .iter()
        .enumerate()
        .filter(|(_, s)| s.kind() == StreamKind::Audio)
        .map(|(index, _)| index)
        .collect()
}
