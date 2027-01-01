use std::fs::File;
use std::io::{BufReader, ErrorKind, Read, Seek, SeekFrom};

use super::super::alac::{alac_layout, format_of, pack_samples, AlacConfig, AlacFrames};
use super::super::bytes::{damaged, Bytes};
use super::super::error::CodecError;
use super::super::metadata::AudioTags;
use super::super::pcm::{PcmChunk, PcmSpec, CHUNK_SAMPLES};
use super::super::pipeline::PcmDecoder;
use super::super::stream::{CodecInfo, StreamInfo};
use super::read::Data;

const PACKET_SLACK: usize = 1024;
const MAX_CHUNK_BYTES: usize = CHUNK_SAMPLES * 4;
const MAX_VLQ_BYTES: usize = 5;
const MAX_PACKET_BYTES: usize = (1 << 16) * 8 * 4 + PACKET_SLACK;

pub(super) struct Packets {
    pub valid_frames: u64,
    pub priming: u64,
    pub remainder: u64,
    count: u64,
    pub sizes: Vec<u32>,
}

fn signed(value: i64) -> Result<u64, CodecError> {
    u64::try_from(value).map_err(|_| damaged("the packet table holds a negative count"))
}

impl Packets {
    pub fn parse(body: &[u8], variable: bool) -> Result<Self, CodecError> {
        let mut fields = Bytes::new(body);
        let count = signed(fields.u64_be()? as i64)?;
        let valid_frames = signed(fields.u64_be()? as i64)?;
        let priming = signed(i64::from(fields.u32_be()? as i32))?;
        let remainder = signed(i64::from(fields.u32_be()? as i32))?;
        let mut sizes = Vec::new();
        if variable {
            if count > fields.left() as u64 {
                return Err(damaged(
                    "the packet table declares more packets than it holds",
                ));
            }
            for _ in 0..count {
                let mut size = 0_u32;
                for index in 0..MAX_VLQ_BYTES {
                    let [byte] = fields.array()?;
                    size = size << 7 | u32::from(byte & 0x7F);
                    if byte & 0x80 == 0 {
                        break;
                    }
                    if index + 1 == MAX_VLQ_BYTES {
                        return Err(damaged("a packet size in the packet table is too long"));
                    }
                }
                sizes.push(size);
            }
        }
        Ok(Self {
            valid_frames,
            priming,
            remainder,
            count,
            sizes,
        })
    }
}

pub struct CafAlacDecoder {
    info: StreamInfo,
    tags: AudioTags,
    file: BufReader<File>,
    frames: AlacFrames,
    sizes: Vec<u32>,
    next: usize,
    unread: u64,
    max_packet: usize,
    depth: u8,
    taken: usize,
    available: usize,
    skip: u64,
    remaining: u64,
}

impl CafAlacDecoder {
    pub(super) fn new(
        config: AlacConfig,
        rate: u32,
        frames_per_packet: u32,
        tags: AudioTags,
        mut file: BufReader<File>,
        data: Data,
        packets: Packets,
    ) -> Result<Self, CodecError> {
        if packets.sizes.len() as u64 != packets.count {
            return Err(damaged("the packet table does not list every packet"));
        }
        let per_packet = if frames_per_packet == 0 {
            config.frame_length
        } else {
            frames_per_packet
        };
        let coded = packets
            .count
            .saturating_mul(u64::from(per_packet))
            .saturating_sub(packets.remainder);
        let available = coded.saturating_sub(packets.priming);
        let length = match packets.valid_frames {
            0 => available,
            valid => valid.min(available),
        };
        file.seek(SeekFrom::Start(data.start))?;
        let spec = PcmSpec {
            sample_rate: rate,
            layout: alac_layout(config.channels),
            format: format_of(config.bit_depth),
        };
        let info = StreamInfo {
            container: "CAF",
            codec: CodecInfo {
                name: "ALAC",
                lossy: false,
            },
            spec,
            total_frames: Some(length),
            bit_depth: Some(u16::from(config.bit_depth)),
            bitrate_bps: (config.avg_bit_rate > 0).then_some(config.avg_bit_rate),
        };
        Ok(Self {
            info,
            tags,
            file,
            frames: AlacFrames::new(config),
            sizes: packets.sizes,
            next: 0,
            unread: data.bytes,
            max_packet: config.frame_length as usize * usize::from(config.channels) * 4
                + PACKET_SLACK,
            depth: config.bit_depth,
            taken: 0,
            available: 0,
            skip: packets.priming,
            remaining: length,
        })
    }

    fn refill(&mut self) -> Result<(), CodecError> {
        let size = self.sizes[self.next] as usize;
        self.next += 1;
        if size > self.max_packet {
            return Err(damaged(
                "an ALAC packet is larger than its configuration allows",
            ));
        }
        if size as u64 > self.unread {
            return Err(damaged(
                "an ALAC packet lies past the end of the data chunk",
            ));
        }
        self.unread -= size as u64;
        let mut packet = vec![0; size.min(MAX_PACKET_BYTES)];
        self.file.read_exact(&mut packet).map_err(|error| {
            if error.kind() == ErrorKind::UnexpectedEof {
                damaged("an ALAC packet lies past the end of the file")
            } else {
                error.into()
            }
        })?;
        let frames = self.frames.decode(&packet)?;
        let dropped = self.skip.min(frames as u64) as usize;
        self.skip -= dropped as u64;
        self.taken = dropped;
        self.available = frames;
        Ok(())
    }
}

impl PcmDecoder for CafAlacDecoder {
    fn info(&self) -> &StreamInfo {
        &self.info
    }

    fn tags(&self) -> &AudioTags {
        &self.tags
    }

    fn next_chunk(&mut self, max_frames: usize) -> Result<Option<PcmChunk>, CodecError> {
        if self.remaining == 0 {
            return Ok(None);
        }
        while self.taken >= self.available {
            if self.next == self.sizes.len() {
                return Ok(None);
            }
            self.refill()?;
        }
        let spec = self.info.spec;
        let channels = spec.channels();
        let frames = (self.available - self.taken)
            .min(max_frames)
            .min(usize::try_from(self.remaining).unwrap_or(usize::MAX));
        let samples =
            &self.frames.samples()[self.taken * channels..(self.taken + frames) * channels];
        let mut data = Vec::with_capacity((frames * spec.frame_bytes()).min(MAX_CHUNK_BYTES));
        pack_samples(self.depth, samples, &mut data);
        self.taken += frames;
        self.remaining -= frames as u64;
        Ok(PcmChunk::new(spec, data))
    }

    fn working_set_bytes(&self) -> usize {
        self.frames.working_set_bytes() + self.max_packet + self.sizes.len() * 4
    }
}
