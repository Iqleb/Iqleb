use std::io::Read;
use std::path::Path;

use super::bmff::{BmffDemuxer, BmffMuxer};
use super::container::Container;
use super::error::CodecError;
use super::limits::VideoLimits;
use super::matroska::{MatroskaDemuxer, MatroskaMuxer};
use super::mpeg::{self, PsDemuxer, TsDemuxer};
use super::notes::Damage;
use super::packet::Packet;
use super::pipeline::{Demuxer, MuxSink, Muxer};
use super::plan::MuxerCaps;
use super::stream::ContainerInfo;

const EBML_MAGIC: [u8; 4] = [0x1A, 0x45, 0xDF, 0xA3];

const ASF_HEADER_GUID: [u8; 16] = [
    0x30, 0x26, 0xB2, 0x75, 0x8E, 0x66, 0xCF, 0x11, 0xA6, 0xD9, 0x00, 0xAA, 0x00, 0x62, 0xCE, 0x6C,
];
const THEORA_IDENTIFICATION: &[u8] = b"\x80theora";

fn unsupported_container(head: &[u8]) -> Option<Container> {
    if head.starts_with(b"RIFF") && head.get(8..12) == Some(b"AVI ") {
        Some(Container::Avi)
    } else if head.starts_with(&ASF_HEADER_GUID) {
        Some(Container::Asf)
    } else if head.starts_with(b"FLV\x01") {
        Some(Container::Flv)
    } else if head.starts_with(b"OggS")
        && head
            .windows(THEORA_IDENTIFICATION.len())
            .any(|bytes| bytes == THEORA_IDENTIFICATION)
    {
        Some(Container::Ogv)
    } else {
        None
    }
}

pub enum SourceDemuxer {
    Bmff(BmffDemuxer),
    Matroska(MatroskaDemuxer),
    TransportStream(TsDemuxer),
    ProgramStream(PsDemuxer),
}

const SNIFF_BYTES: usize = 4096;

pub fn open_demuxer(path: &Path, limits: &VideoLimits) -> Result<SourceDemuxer, CodecError> {
    let mut head = Vec::with_capacity(SNIFF_BYTES);
    std::fs::File::open(path)?
        .take(SNIFF_BYTES as u64)
        .read_to_end(&mut head)?;
    if let Some(container) = unsupported_container(&head) {
        return Err(CodecError::Container(container));
    }
    if head.starts_with(&EBML_MAGIC) {
        MatroskaDemuxer::open(path, limits).map(SourceDemuxer::Matroska)
    } else if mpeg::is_program_stream(&head) {
        PsDemuxer::open(path, limits).map(SourceDemuxer::ProgramStream)
    } else if mpeg::is_transport_stream(&head) {
        TsDemuxer::open(path, limits).map(SourceDemuxer::TransportStream)
    } else {
        BmffDemuxer::open(path, limits).map(SourceDemuxer::Bmff)
    }
}

impl Demuxer for SourceDemuxer {
    fn info(&self) -> &ContainerInfo {
        match self {
            Self::Bmff(demuxer) => demuxer.info(),
            Self::Matroska(demuxer) => demuxer.info(),
            Self::TransportStream(demuxer) => demuxer.info(),
            Self::ProgramStream(demuxer) => demuxer.info(),
        }
    }

    fn next_packet(&mut self) -> Result<Option<Packet>, CodecError> {
        match self {
            Self::Bmff(demuxer) => demuxer.next_packet(),
            Self::Matroska(demuxer) => demuxer.next_packet(),
            Self::TransportStream(demuxer) => demuxer.next_packet(),
            Self::ProgramStream(demuxer) => demuxer.next_packet(),
        }
    }

    fn working_set_bytes(&self) -> usize {
        match self {
            Self::Bmff(demuxer) => demuxer.working_set_bytes(),
            Self::Matroska(demuxer) => demuxer.working_set_bytes(),
            Self::TransportStream(demuxer) => demuxer.working_set_bytes(),
            Self::ProgramStream(demuxer) => demuxer.working_set_bytes(),
        }
    }

    fn damage(&self) -> Damage {
        match self {
            Self::TransportStream(demuxer) => demuxer.damage(),
            Self::ProgramStream(demuxer) => demuxer.damage(),
            _ => Damage::default(),
        }
    }
}

pub enum TargetMuxer {
    Bmff(BmffMuxer),
    Matroska(MatroskaMuxer),
}

pub fn muxer_for(container: Container) -> Option<TargetMuxer> {
    match container {
        Container::Mp4
        | Container::Mov
        | Container::ThreeGp
        | Container::ThreeG2
        | Container::M4v => Some(TargetMuxer::Bmff(BmffMuxer::new(container))),
        Container::Mkv | Container::WebM => {
            Some(TargetMuxer::Matroska(MatroskaMuxer::new(container)))
        }
        _ => None,
    }
}

impl Muxer for TargetMuxer {
    fn caps(&self) -> &MuxerCaps {
        match self {
            Self::Bmff(muxer) => muxer.caps(),
            Self::Matroska(muxer) => muxer.caps(),
        }
    }

    fn begin(&mut self, sink: &mut dyn MuxSink, output: &ContainerInfo) -> Result<(), CodecError> {
        match self {
            Self::Bmff(muxer) => muxer.begin(sink, output),
            Self::Matroska(muxer) => muxer.begin(sink, output),
        }
    }

    fn write_packet(&mut self, sink: &mut dyn MuxSink, packet: &Packet) -> Result<(), CodecError> {
        match self {
            Self::Bmff(muxer) => muxer.write_packet(sink, packet),
            Self::Matroska(muxer) => muxer.write_packet(sink, packet),
        }
    }

    fn finish(&mut self, sink: &mut dyn MuxSink) -> Result<(), CodecError> {
        match self {
            Self::Bmff(muxer) => muxer.finish(sink),
            Self::Matroska(muxer) => muxer.finish(sink),
        }
    }

    fn working_set_bytes(&self) -> usize {
        match self {
            Self::Bmff(muxer) => muxer.working_set_bytes(),
            Self::Matroska(muxer) => muxer.working_set_bytes(),
        }
    }
}
