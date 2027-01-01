use std::fs::File;
use std::io::{BufReader, Read, Seek, SeekFrom};
use std::panic::{self, AssertUnwindSafe};
use std::path::Path;

use symphonia_bundle_mp3::MpaDecoder;
use symphonia_core::codecs::audio::well_known::CODEC_ID_MP3;
use symphonia_core::codecs::audio::{AudioCodecParameters, AudioDecoder, AudioDecoderOptions};
use symphonia_core::packet::PacketRef;
use symphonia_core::units::{Duration, Timestamp};

use super::super::bytes::{damaged, unsupported};
use super::super::error::CodecError;
use super::super::metadata::AudioTags;
use super::super::pcm::{ChannelLayout, PcmChunk, PcmSpec, SampleFormat, CHUNK_SAMPLES};
use super::super::pipeline::PcmDecoder;
use super::super::stream::{CodecInfo, StreamInfo};
use super::frame::{self, Header, Info, HEADER_BYTES};
use super::id3::{read_layout, syncsafe, Layout, ID3V1_BYTES};

const SCAN_BLOCK: usize = 64 << 10;
const DECODER_STATE: usize = 64 << 10;
const SHORTEST_FRAME: u64 = 24;
const TAG_HEADER_BYTES: usize = 10;
const MAX_FRAME_BYTES: usize = 1_441;
const MAX_FRAME_SAMPLES: usize = 2 * 1152;

struct Source {
    file: BufReader<File>,
    cursor: u64,
    end: u64,
}

impl Source {
    fn seek_for(&mut self, at: u64, len: usize) -> Result<&mut BufReader<File>, CodecError> {
        if at != self.cursor {
            self.file.seek(SeekFrom::Start(at))?;
        }
        self.cursor = at + len as u64;
        Ok(&mut self.file)
    }

    fn header_at(&mut self, at: u64) -> Result<Option<Header>, CodecError> {
        if at + HEADER_BYTES as u64 > self.end {
            return Ok(None);
        }
        let mut word = [0; HEADER_BYTES];
        self.seek_for(at, HEADER_BYTES)?.read_exact(&mut word)?;
        Ok(Header::parse(u32::from_be_bytes(word)))
    }

    fn fits(&self, at: u64, header: &Header) -> bool {
        header.decodable() && at + header.len() as u64 <= self.end
    }

    fn confirmed(&mut self, at: u64, header: &Header) -> Result<bool, CodecError> {
        let next = at + header.len() as u64;
        if self.end - next < HEADER_BYTES as u64 {
            return Ok(true);
        }
        Ok(self
            .header_at(next)?
            .is_some_and(|following| following.decodable() && following.matches(header)))
    }

    fn scan(
        &mut self,
        from: u64,
        reference: Option<&Header>,
    ) -> Result<Option<(u64, Header)>, CodecError> {
        let mut at = from;
        while at + HEADER_BYTES as u64 <= self.end {
            let count = (self.end - at).min(SCAN_BLOCK as u64) as usize;
            let mut block = vec![0; count.min(SCAN_BLOCK)];
            self.seek_for(at, count)?.read_exact(&mut block)?;
            for offset in 0..=count - HEADER_BYTES {
                if block[offset] != 0xFF {
                    continue;
                }
                let word = u32::from_be_bytes([
                    block[offset],
                    block[offset + 1],
                    block[offset + 2],
                    block[offset + 3],
                ]);
                let Some(header) = Header::parse(word) else {
                    continue;
                };
                let position = at + offset as u64;
                if reference.is_some_and(|held| !held.matches(&header))
                    || !self.fits(position, &header)
                {
                    continue;
                }
                if self.confirmed(position, &header)? {
                    return Ok(Some((position, header)));
                }
            }
            at += (count - HEADER_BYTES + 1) as u64;
        }
        Ok(None)
    }

    fn song(&mut self, start: u64, first: &Header) -> Result<Song, CodecError> {
        let mut frame = vec![0; first.len().min(MAX_FRAME_BYTES)];
        self.seek_for(start, frame.len())?.read_exact(&mut frame)?;
        let found = frame::info(&frame, first);
        let pos = if found.is_some() {
            start + frame.len() as u64
        } else {
            start
        };
        let info = found.unwrap_or_default();
        let counted = info
            .frames
            .map(u64::from)
            .filter(|frames| frames * SHORTEST_FRAME <= self.end - start);
        let total = counted
            .map(|frames| {
                (frames * u64::from(first.samples()))
                    .saturating_sub(u64::from(info.delay + info.padding))
            })
            .filter(|total| *total > 0);
        Ok(Song {
            pos,
            info,
            counted: counted.unwrap_or(0),
            total,
            last: info
                .bytes
                .is_some_and(|bytes| start + u64::from(bytes) >= self.end),
        })
    }

    fn past_tags(&mut self, from: u64) -> Result<u64, CodecError> {
        let mut at = from;
        while at + TAG_HEADER_BYTES as u64 <= self.end {
            let mut head = [0; TAG_HEADER_BYTES];
            self.seek_for(at, head.len())?.read_exact(&mut head)?;
            let len = match &head[..3] {
                b"ID3" => {
                    let size = syncsafe(&head[6..]);
                    let footer = head[5] >> 4 & 1;
                    size + (1 + u64::from(footer)) * TAG_HEADER_BYTES as u64
                }
                b"TAG" => ID3V1_BYTES,
                _ => break,
            };
            if at + len > self.end {
                break;
            }
            at += len;
        }
        Ok(at)
    }

    fn after_song(
        &mut self,
        from: u64,
        counted: u64,
        first: &Header,
    ) -> Result<Option<(u64, Header)>, CodecError> {
        let mut at = from;
        for _ in 0..counted {
            match self.header_at(at)? {
                Some(header) if header.matches(first) && self.fits(at, &header) => {
                    at += header.len() as u64;
                }
                _ => match self.scan(at + 1, Some(first))? {
                    Some((found, header)) => at = found + header.len() as u64,
                    None => return Ok(None),
                },
            }
        }
        let at = self.past_tags(at)?;
        let next = match self.header_at(at)? {
            Some(header) if !header.decodable() => return Ok(Some((at, header))),
            Some(header) if self.fits(at, &header) && self.confirmed(at, &header)? => {
                Some((at, header))
            }
            _ => self.scan(at, None)?,
        };
        let Some((at, header)) = next else {
            return Ok(None);
        };
        let another = self.header_at(at + header.len() as u64)?;
        Ok(another.map(|_| (at, header)))
    }
}

struct Song {
    pos: u64,
    info: Info,
    counted: u64,
    total: Option<u64>,
    last: bool,
}

struct Packets {
    sizes: Vec<u32>,
    next: usize,
}

pub(in crate::audio) struct PacketTable {
    pub sizes: Vec<u32>,
    pub valid_frames: u64,
    pub priming: u64,
    pub remainder: u64,
}

pub struct Mp3Decoder {
    info: StreamInfo,
    tags: AudioTags,
    source: Source,
    first: Header,
    pos: u64,
    decoder: MpaDecoder,
    decoded: Vec<f32>,
    pending: Vec<f32>,
    taken: usize,
    skip: u64,
    remaining: Option<u64>,
    counted: u64,
    last_song: bool,
    packets: Option<Packets>,
    damaged: u64,
    finished: bool,
}

fn no_frames(source: &mut Source, start: u64) -> CodecError {
    match source.header_at(start) {
        Ok(Some(header)) if header.layer != 3 => unsupported(format!(
            "the file holds MPEG Layer {} audio; Iqleb reads Layer III (MP3) only",
            header.layer
        )),
        Ok(Some(header)) if header.kbps == 0 => {
            unsupported("the file is a free-format MP3, which Iqleb does not read")
        }
        Ok(_) => damaged("the file holds no MPEG audio frames"),
        Err(error) => error,
    }
}

pub fn open_mp3(path: &Path) -> Result<Mp3Decoder, CodecError> {
    let file = File::open(path)?;
    let len = file.metadata()?.len();
    let mut file = BufReader::new(file);
    let Layout { tags, audio } = read_layout(&mut file, len, path)?;
    let mut source = Source {
        file,
        cursor: u64::MAX,
        end: audio.end,
    };
    let Some((start, first)) = source.scan(audio.start, None)? else {
        return Err(no_frames(&mut source, audio.start));
    };
    let Song {
        pos,
        info,
        counted,
        total,
        last,
    } = source.song(start, &first)?;
    let joined = total.is_some() && !last && source.after_song(pos, counted, &first)?.is_some();
    let bitrate_bps = match (info.bytes, info.frames) {
        (Some(bytes), Some(frames)) if frames > 0 => {
            average_bitrate(u64::from(bytes), u64::from(frames), &first)
        }
        _ => Some(first.kbps * 1000),
    };
    assemble(Assembly {
        container: "MP3",
        tags,
        source,
        first,
        pos,
        total,
        declared: total.filter(|_| !joined),
        counted,
        last_song: !joined,
        bitrate_bps,
        skip: u64::from(info.delay),
        packets: None,
    })
}

pub(in crate::audio) fn open_mp3_packets(
    file: BufReader<File>,
    tags: AudioTags,
    start: u64,
    bytes: u64,
    table: PacketTable,
) -> Result<Mp3Decoder, CodecError> {
    let mut source = Source {
        file,
        cursor: u64::MAX,
        end: start + bytes,
    };
    let first = match source.header_at(start)? {
        Some(header) if header.decodable() => header,
        _ => return Err(no_frames(&mut source, start)),
    };
    let count = table.sizes.len() as u64;
    let coded = (count * u64::from(first.samples())).saturating_sub(table.remainder);
    let available = coded.saturating_sub(table.priming);
    let total = match table.valid_frames {
        0 => available,
        valid => valid.min(available),
    };
    let bitrate_bps = average_bitrate(bytes, count, &first);
    assemble(Assembly {
        container: "CAF",
        tags,
        source,
        first,
        pos: start,
        total: Some(total),
        declared: Some(total),
        counted: 0,
        last_song: true,
        bitrate_bps,
        skip: table.priming,
        packets: Some(Packets {
            sizes: table.sizes,
            next: 0,
        }),
    })
}

fn average_bitrate(bytes: u64, frames: u64, first: &Header) -> Option<u32> {
    let samples = frames.checked_mul(u64::from(first.samples()))?;
    u32::try_from(
        bytes
            .saturating_mul(8 * u64::from(first.rate))
            .checked_div(samples)?,
    )
    .ok()
}

struct Assembly {
    container: &'static str,
    tags: AudioTags,
    source: Source,
    first: Header,
    pos: u64,
    total: Option<u64>,
    declared: Option<u64>,
    counted: u64,
    last_song: bool,
    bitrate_bps: Option<u32>,
    skip: u64,
    packets: Option<Packets>,
}

fn assemble(parts: Assembly) -> Result<Mp3Decoder, CodecError> {
    let first = parts.first;
    let layout = if first.mono {
        ChannelLayout::MONO
    } else {
        ChannelLayout::STEREO
    };
    let mut params = AudioCodecParameters::new();
    params.for_codec(CODEC_ID_MP3);
    let decoder = MpaDecoder::try_new(&params, &AudioDecoderOptions::default().gapless(false))
        .map_err(|error| unsupported(error.to_string()))?;
    Ok(Mp3Decoder {
        info: StreamInfo {
            container: parts.container,
            codec: CodecInfo {
                name: "MP3",
                lossy: true,
            },
            spec: PcmSpec {
                sample_rate: first.rate,
                layout,
                format: SampleFormat::F32,
            },
            total_frames: parts.declared,
            bit_depth: None,
            bitrate_bps: parts.bitrate_bps,
        },
        tags: parts.tags,
        source: parts.source,
        first,
        pos: parts.pos,
        decoder,
        decoded: Vec::new(),
        pending: Vec::new(),
        taken: 0,
        skip: parts.skip,
        remaining: parts.total,
        counted: parts.counted,
        last_song: parts.last_song,
        packets: parts.packets,
        damaged: 0,
        finished: false,
    })
}

impl Mp3Decoder {
    fn next_packet_header(&mut self) -> Result<Option<Header>, CodecError> {
        let Some(packets) = self.packets.as_mut() else {
            return Ok(None);
        };
        let Some(&size) = packets.sizes.get(packets.next) else {
            return Ok(None);
        };
        packets.next += 1;
        if u64::from(size) > self.source.end - self.pos {
            return Err(damaged("an MP3 packet lies past the end of the data chunk"));
        }
        self.source
            .header_at(self.pos)?
            .filter(|header| {
                header.matches(&self.first) && header.decodable() && header.len() == size as usize
            })
            .map(Some)
            .ok_or_else(|| damaged("an MP3 packet is not one whole frame of the stream"))
    }

    fn next_header(&mut self) -> Result<Option<Header>, CodecError> {
        if self.packets.is_some() {
            return self.next_packet_header();
        }
        if let Some(header) = self.source.header_at(self.pos)? {
            if header.matches(&self.first) && self.source.fits(self.pos, &header) {
                return Ok(Some(header));
            }
        }
        let left = self.source.end - self.pos;
        if left < HEADER_BYTES as u64 {
            let mut last = [0; HEADER_BYTES];
            self.source
                .seek_for(self.source.end - HEADER_BYTES as u64, HEADER_BYTES)?
                .read_exact(&mut last)?;
            let tail = &last[HEADER_BYTES - left as usize..];
            let cut_header =
                tail.first() == Some(&0xFF) && tail.get(1).is_none_or(|byte| byte & 0xE0 == 0xE0);
            self.damaged += u64::from(cut_header);
            return Ok(None);
        }
        self.damaged += 1;
        let first = self.first;
        Ok(self
            .source
            .scan(self.pos + 1, Some(&first))?
            .map(|(at, header)| {
                self.pos = at;
                header
            }))
    }

    fn next_song(&mut self) -> Result<bool, CodecError> {
        if self.last_song {
            return Ok(false);
        }
        let first = self.first;
        let mut found = self.source.after_song(self.pos, self.counted, &first)?;
        let playable = |header: &Header| header.decodable() && header.matches(&first);
        if let Some((mut at, mut header)) = found.filter(|(_, header)| !playable(header)) {
            loop {
                self.damaged += 1;
                at = self.source.past_tags(at + header.len() as u64)?;
                match self.source.header_at(at)? {
                    Some(next) if !next.matches(&first) && self.source.fits(at, &next) => {
                        header = next;
                    }
                    _ => break,
                }
            }
            found = self.source.scan(at, Some(&first))?;
        }
        let Some((start, header)) = found else {
            return Ok(false);
        };
        let song = self.source.song(start, &header)?;
        self.decoder.reset();
        self.pos = song.pos;
        self.skip = u64::from(song.info.delay);
        self.remaining = song.total;
        self.counted = song.counted;
        self.last_song = song.last;
        Ok(true)
    }

    fn advance(&mut self) -> Result<bool, CodecError> {
        if self.remaining == Some(0) && !self.next_song()? {
            return Ok(false);
        }
        let Some(header) = self.next_header()? else {
            return Ok(false);
        };
        let mut frame = vec![0; header.len().min(MAX_FRAME_BYTES)];
        self.source
            .seek_for(self.pos, frame.len())?
            .read_exact(&mut frame)?;
        self.pos += header.len() as u64;
        self.counted = self.counted.saturating_sub(1);
        let channels = header.channels();
        let frames = header.samples() as usize;
        let packet = PacketRef::new(
            0,
            Timestamp::ZERO,
            Duration::from(u64::from(header.samples())),
            &frame,
        );
        let decoder = &mut self.decoder;
        let decoded = &mut self.decoded;
        let outcome = panic::catch_unwind(AssertUnwindSafe(|| {
            let _recovered = crate::panic_scope::enter();
            decoder
                .decode_ref(&packet)
                .map(|buffer| buffer.copy_to_vec_interleaved(decoded))
                .is_ok()
        }))
        .map_err(|_| damaged("the MP3 decoder stopped on a damaged frame"))?;
        if !outcome || self.decoded.len() != frames * channels {
            self.damaged += u64::from(!outcome);
            self.decoded.clear();
            self.decoded
                .resize((frames * channels).min(MAX_FRAME_SAMPLES), 0.0);
        }
        let dropped = (frames as u64).min(self.skip) as usize;
        self.skip -= dropped as u64;
        let mut kept = frames - dropped;
        if let Some(remaining) = self.remaining.as_mut() {
            kept = kept.min(*remaining as usize);
            *remaining -= kept as u64;
        }
        let start = dropped * channels;
        self.pending
            .extend_from_slice(&self.decoded[start..start + kept * channels]);
        Ok(true)
    }
}

impl PcmDecoder for Mp3Decoder {
    fn info(&self) -> &StreamInfo {
        &self.info
    }

    fn tags(&self) -> &AudioTags {
        &self.tags
    }

    fn next_chunk(&mut self, max_frames: usize) -> Result<Option<PcmChunk>, CodecError> {
        let channels = self.info.spec.channels();
        let wanted = max_frames.min(CHUNK_SAMPLES / channels).max(1);
        while (self.pending.len() - self.taken) / channels < wanted && !self.finished {
            self.finished = !self.advance()?;
        }
        let frames = ((self.pending.len() - self.taken) / channels).min(wanted);
        if frames == 0 {
            return Ok(None);
        }
        let end = self.taken + frames * channels;
        let data = self.pending[self.taken..end]
            .iter()
            .flat_map(|sample| sample.to_le_bytes())
            .collect();
        self.taken = end;
        if self.taken * 2 >= self.pending.len() {
            self.pending.drain(..self.taken);
            self.taken = 0;
        }
        Ok(PcmChunk::new(self.info.spec, data))
    }

    fn damaged_frames(&self) -> u64 {
        self.damaged
    }

    fn working_set_bytes(&self) -> usize {
        (self.pending.capacity() + self.decoded.capacity()) * size_of::<f32>()
            + self
                .packets
                .as_ref()
                .map_or(0, |packets| packets.sizes.len() * 4)
            + MAX_FRAME_BYTES
            + SCAN_BLOCK
            + DECODER_STATE
    }
}
