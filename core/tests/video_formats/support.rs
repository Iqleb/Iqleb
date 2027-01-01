pub use crate::common::video::*;
use std::path::Path;

use iqleb_core::video::{
    open_demuxer, CodecError, Container, ContainerInfo, Demuxer, Packet, VideoLimits,
};

pub const FIXTURES: [&str; 21] = [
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
    "phone-h263-amr.3gp",
    "phone-h263-amr-text.3gp",
    "phone-mpeg4-aac.3g2",
    "itunes-h264-aac.m4v",
    "mp4-h264-aac-renamed.m4v",
    "mp4-h264-aac-timed-text.mp4",
];

pub const TARGETS: [Container; 7] = [
    Container::Mp4,
    Container::Mov,
    Container::Mkv,
    Container::WebM,
    Container::ThreeGp,
    Container::ThreeG2,
    Container::M4v,
];

pub fn remux(input: &Path, target: Container) -> Remuxed {
    open_demuxer(input, &VideoLimits::default()).unwrap();
    crate::common::video::remux(input, target)
}

pub fn packets(bytes: &[u8]) -> Result<usize, String> {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("in.video");
    std::fs::write(&path, bytes).unwrap();
    read_all(&path, &VideoLimits::default())
        .map(|(_, packets)| packets.len())
        .map_err(|error| error.to_string())
}

pub fn read_all(
    path: &Path,
    limits: &VideoLimits,
) -> Result<(ContainerInfo, Vec<Packet>), CodecError> {
    let mut demuxer = open_demuxer(path, limits)?;
    let mut packets = Vec::new();
    while let Some(packet) = demuxer.next_packet()? {
        packets.push(packet);
    }
    Ok((demuxer.info().clone(), packets))
}
