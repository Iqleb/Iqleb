use super::ts_edit::Ts;
pub use crate::common::video::*;
use std::path::Path;

use iqleb_core::video::{
    open_demuxer, CodecError, ContainerInfo, Damage, Demuxer, Packet, VideoError, VideoLimits,
    VideoReport,
};

pub const TRANSPORT_FIXTURES: [&str; 8] = [
    "ts-h264-aac-adts.ts",
    "ts-h264-aac-latm.ts",
    "m2ts-avchd-h264-ac3.m2ts",
    "ts-hevc-aac.ts",
    "ts-h264-eac3.ts",
    "ts-mpeg2-mp2.ts",
    "ts-satellite-mpeg2-ac3-mp2.ts",
    "ts-pts-rollover.ts",
];

pub const PROGRAM_FIXTURES: [&str; 2] = ["vob-mpeg2-ac3.vob", "mpg-mpeg2-mp2.mpg"];

pub fn all_fixtures() -> Vec<&'static str> {
    TRANSPORT_FIXTURES
        .iter()
        .chain(PROGRAM_FIXTURES.iter())
        .copied()
        .collect()
}

pub fn fixture_ts(name: &str) -> Ts {
    Ts::parse(&std::fs::read(fixture(name)).unwrap())
}

pub struct Read {
    pub info: ContainerInfo,
    pub packets: Vec<Packet>,
    pub damage: Damage,
}

pub fn read_all(path: &Path, limits: &VideoLimits) -> Result<Read, CodecError> {
    let mut demuxer = open_demuxer(path, limits)?;
    let mut packets = Vec::new();
    while let Some(packet) = demuxer.next_packet()? {
        packets.push(packet);
    }
    Ok(Read {
        info: demuxer.info().clone(),
        packets,
        damage: demuxer.damage(),
    })
}

pub fn read_bytes(bytes: &[u8], name: &str) -> Result<Read, CodecError> {
    read_bytes_with(bytes, name, &VideoLimits::default())
}

pub fn read_bytes_with(bytes: &[u8], name: &str, limits: &VideoLimits) -> Result<Read, CodecError> {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(name);
    std::fs::write(&path, bytes).unwrap();
    read_all(&path, limits)
}

pub fn stream_packets(packets: &[Packet], stream: usize) -> Vec<&Packet> {
    packets.iter().filter(|p| p.stream == stream).collect()
}

pub fn refusal_kind(result: &Result<VideoReport, VideoError>) -> &'static str {
    result.as_ref().unwrap_err().kind()
}
