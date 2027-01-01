use std::io::SeekFrom;

use super::super::alac::{
    AlacEncoder, AlacStreamConfig, FRAME_FRAMES, MAX_ALAC_CHANNELS, OUTPUT_ORDER,
};
use super::super::bytes::unsupported;
use super::super::error::CodecError;
use super::super::metadata::{AudioTags, NumberOf, TagContainer};
use super::super::options::{EncoderCaps, Quality, QualitySupport, SampleRates};
use super::super::pcm::{ChannelLayout, PcmChunk, PcmSpec, SampleFormat};
use super::super::pipeline::{OutputSink, PcmEncoder};
use super::super::stream::CodecInfo;

const COPY_BLOCK: usize = 1 << 20;
const MDAT_HEADER: u64 = 16;
const TEXT: u32 = 1;

struct Run {
    alac: AlacEncoder,
    spec: PcmSpec,
    pending: Vec<i32>,
    sizes: Vec<u32>,
    frames: u64,
    mdat_start: u64,
    position: u64,
    tags: AudioTags,
}

pub struct M4aEncoder {
    caps: EncoderCaps,
    run: Option<Run>,
}

impl Default for M4aEncoder {
    fn default() -> Self {
        Self {
            caps: EncoderCaps {
                codec: CodecInfo {
                    name: "ALAC",
                    lossy: false,
                },
                sample_rates: SampleRates::ANY,
                max_channels: MAX_ALAC_CHANNELS,
                formats: &[SampleFormat::S16, SampleFormat::S24, SampleFormat::S32],
                quality: QualitySupport::NONE,
                tags: TagContainer::Mp4Ilst,
            },
            run: None,
        }
    }
}

fn put(out: &mut Vec<u8>, kind: &[u8; 4], body: impl FnOnce(&mut Vec<u8>)) {
    let start = out.len();
    out.extend([0; 4]);
    out.extend(kind);
    body(out);
    let size = (out.len() - start) as u32;
    out[start..start + 4].copy_from_slice(&size.to_be_bytes());
}

fn put_full(out: &mut Vec<u8>, kind: &[u8; 4], flags: u32, body: impl FnOnce(&mut Vec<u8>)) {
    put(out, kind, |out| {
        out.extend(flags.to_be_bytes());
        body(out);
    });
}

fn data_item(out: &mut Vec<u8>, kind: &[u8; 4], class: u32, value: &[u8]) {
    put(out, kind, |out| {
        put_full(out, b"data", class, |out| {
            out.extend([0; 4]);
            out.extend(value);
        });
    });
}

fn ilst(tags: &AudioTags) -> Vec<u8> {
    let mut out = Vec::new();
    let texts: [(&[u8; 4], &Option<String>); 6] = [
        (b"\xA9nam", &tags.title),
        (b"\xA9ART", &tags.artist),
        (b"\xA9alb", &tags.album),
        (b"aART", &tags.album_artist),
        (b"\xA9gen", &tags.genre),
        (b"\xA9cmt", &tags.comment),
    ];
    for (kind, value) in texts {
        if let Some(value) = value {
            data_item(&mut out, kind, TEXT, value.as_bytes());
        }
    }
    if let Some(year) = tags.year {
        data_item(&mut out, b"\xA9day", TEXT, year.to_string().as_bytes());
    }
    for (kind, value) in [(b"trkn", tags.track), (b"disk", tags.disc)] {
        if let Some(NumberOf { number, total }) = value {
            let (number, total) = (
                number.min(0xFFFF) as u16,
                total.unwrap_or(0).min(0xFFFF) as u16,
            );
            let mut value = vec![0, 0];
            value.extend(number.to_be_bytes());
            value.extend(total.to_be_bytes());
            value.extend([0, 0]);
            data_item(&mut out, kind, 0, &value);
        }
    }
    if let Some(cover) = &tags.cover {
        if let Some(class) = cover.mp4_class() {
            data_item(&mut out, b"covr", class, &cover.data);
        }
    }
    out
}

fn tag_box(out: &mut Vec<u8>, tags: &AudioTags) {
    let items = ilst(tags);
    if items.is_empty() {
        return;
    }
    put(out, b"udta", |out| {
        put_full(out, b"meta", 0, |out| {
            put_full(out, b"hdlr", 0, |out| {
                out.extend([0; 4]);
                out.extend(b"mdir");
                out.extend(b"appl");
                out.extend([0; 9]);
            });
            put(out, b"ilst", |out| out.extend(&items));
        });
    });
}

fn identity_matrix(out: &mut Vec<u8>) {
    for value in [0x0001_0000_u32, 0, 0, 0, 0x0001_0000, 0, 0, 0, 0x4000_0000] {
        out.extend(value.to_be_bytes());
    }
}

impl Run {
    fn stts(&self) -> Vec<(u32, u32)> {
        let packets = self.sizes.len() as u32;
        let tail = (self.frames - (u64::from(packets.max(1)) - 1) * FRAME_FRAMES as u64) as u32;
        match packets {
            0 => Vec::new(),
            n if tail == FRAME_FRAMES as u32 => vec![(n, FRAME_FRAMES as u32)],
            1 => vec![(1, tail)],
            n => vec![(n - 1, FRAME_FRAMES as u32), (1, tail)],
        }
    }

    fn sample_entry(&self) -> Vec<u8> {
        let cookie = self.alac.cookie();
        let (config, layout) = cookie.split_at(24);
        let mut out = Vec::new();
        put(&mut out, b"alac", |out| {
            out.extend([0; 6]);
            out.extend(1_u16.to_be_bytes());
            out.extend([0; 8]);
            out.extend(self.spec.layout.channels().to_be_bytes());
            out.extend(self.spec.format.bits().to_be_bytes());
            out.extend([0; 4]);
            let rate = self.spec.sample_rate;
            out.extend((if rate <= 0xFFFF { rate << 16 } else { 0 }).to_be_bytes());
            put_full(out, b"alac", 0, |out| out.extend(config));
            out.extend(layout);
        });
        out
    }

    fn stbl(&self, offset: u64, wide: bool) -> Vec<u8> {
        let mut out = Vec::new();
        put(&mut out, b"stbl", |out| {
            put_full(out, b"stsd", 0, |out| {
                out.extend(1_u32.to_be_bytes());
                out.extend(self.sample_entry());
            });
            let stts = self.stts();
            put_full(out, b"stts", 0, |out| {
                out.extend((stts.len() as u32).to_be_bytes());
                for (count, delta) in &stts {
                    out.extend(count.to_be_bytes());
                    out.extend(delta.to_be_bytes());
                }
            });
            put_full(out, b"stsc", 0, |out| {
                let entries = u32::from(!self.sizes.is_empty());
                out.extend(entries.to_be_bytes());
                if entries == 1 {
                    for value in [1, self.sizes.len() as u32, 1] {
                        out.extend(u32::to_be_bytes(value));
                    }
                }
            });
            put_full(out, b"stsz", 0, |out| {
                out.extend(0_u32.to_be_bytes());
                out.extend((self.sizes.len() as u32).to_be_bytes());
                for size in &self.sizes {
                    out.extend(size.to_be_bytes());
                }
            });
            let chunks = u32::from(!self.sizes.is_empty());
            if wide {
                put_full(out, b"co64", 0, |out| {
                    out.extend(chunks.to_be_bytes());
                    if chunks == 1 {
                        out.extend(offset.to_be_bytes());
                    }
                });
            } else {
                put_full(out, b"stco", 0, |out| {
                    out.extend(chunks.to_be_bytes());
                    if chunks == 1 {
                        out.extend((offset as u32).to_be_bytes());
                    }
                });
            }
        });
        out
    }

    fn moov(&self, offset: u64, wide: bool) -> Vec<u8> {
        let rate = self.spec.sample_rate;
        let mut out = Vec::new();
        put(&mut out, b"moov", |out| {
            put_full(out, b"mvhd", 0x0100_0000, |out| {
                out.extend([0; 16]);
                out.extend(rate.to_be_bytes());
                out.extend(self.frames.to_be_bytes());
                out.extend(0x0001_0000_u32.to_be_bytes());
                out.extend(0x0100_u16.to_be_bytes());
                out.extend([0; 10]);
                identity_matrix(out);
                out.extend([0; 24]);
                out.extend(2_u32.to_be_bytes());
            });
            put(out, b"trak", |out| {
                put_full(out, b"tkhd", 0x0100_0003, |out| {
                    out.extend([0; 16]);
                    out.extend(1_u32.to_be_bytes());
                    out.extend([0; 4]);
                    out.extend(self.frames.to_be_bytes());
                    out.extend([0; 8]);
                    out.extend([0; 4]);
                    out.extend(0x0100_u16.to_be_bytes());
                    out.extend([0; 2]);
                    identity_matrix(out);
                    out.extend([0; 8]);
                });
                put(out, b"mdia", |out| {
                    put_full(out, b"mdhd", 0x0100_0000, |out| {
                        out.extend([0; 16]);
                        out.extend(rate.to_be_bytes());
                        out.extend(self.frames.to_be_bytes());
                        out.extend(0x55C4_u16.to_be_bytes());
                        out.extend([0; 2]);
                    });
                    put_full(out, b"hdlr", 0, |out| {
                        out.extend([0; 4]);
                        out.extend(b"soun");
                        out.extend([0; 12]);
                        out.extend(b"SoundHandler\0");
                    });
                    put(out, b"minf", |out| {
                        put_full(out, b"smhd", 0, |out| out.extend([0; 4]));
                        put(out, b"dinf", |out| {
                            put_full(out, b"dref", 0, |out| {
                                out.extend(1_u32.to_be_bytes());
                                put_full(out, b"url ", 1, |_| {});
                            });
                        });
                        out.extend(self.stbl(offset, wide));
                    });
                });
            });
            tag_box(out, &self.tags);
        });
        out
    }
}

fn ftyp() -> Vec<u8> {
    let mut out = Vec::new();
    put(&mut out, b"ftyp", |out| {
        out.extend(b"M4A \0\0\0\0M4A mp42isom\0\0\0\0");
    });
    out
}

fn shift_forward(sink: &mut dyn OutputSink, start: u64, end: u64, by: u64) -> std::io::Result<()> {
    let mut cursor = end;
    let mut block = vec![0; COPY_BLOCK];
    while cursor > start {
        let from = cursor.saturating_sub(COPY_BLOCK as u64).max(start);
        let want = (cursor - from) as usize;
        sink.seek(SeekFrom::Start(from))?;
        let mut got = 0;
        while got < want {
            match sink.read(&mut block[got..want])? {
                0 => return Err(std::io::ErrorKind::UnexpectedEof.into()),
                read => got += read,
            }
        }
        sink.seek(SeekFrom::Start(from + by))?;
        sink.write_all(&block[..want])?;
        cursor = from;
    }
    Ok(())
}

fn samples_of(chunk: &PcmChunk, out: &mut Vec<i32>) {
    let width = chunk.spec().format.bytes();
    let channels = chunk.spec().channels();
    let order = OUTPUT_ORDER[channels - 1];
    let start = out.len();
    out.extend(chunk.bytes().chunks_exact(width).map(|bytes| match width {
        2 => i32::from(i16::from_le_bytes([bytes[0], bytes[1]])),
        3 => i32::from_le_bytes([0, bytes[0], bytes[1], bytes[2]]) >> 8,
        _ => i32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]),
    }));
    let source: Vec<i32> = out[start..].to_vec();
    for (frame, target) in source
        .chunks_exact(channels)
        .zip(out[start..].chunks_exact_mut(channels))
    {
        for (stream, value) in target.iter_mut().enumerate() {
            *value = frame[order[stream]];
        }
    }
}

impl Run {
    fn drain(&mut self, sink: &mut dyn OutputSink, all: bool) -> Result<(), CodecError> {
        let packet = FRAME_FRAMES * usize::from(self.spec.layout.channels());
        let mut taken = 0;
        while self.pending.len() - taken >= packet || (all && taken < self.pending.len()) {
            let end = (taken + packet).min(self.pending.len());
            let bytes = self.alac.encode_packet(&self.pending[taken..end])?;
            sink.write_all(&bytes)?;
            self.sizes.push(bytes.len() as u32);
            self.frames += ((end - taken) / usize::from(self.spec.layout.channels())) as u64;
            self.position += bytes.len() as u64;
            taken = end;
        }
        self.pending.drain(..taken);
        Ok(())
    }
}

impl PcmEncoder for M4aEncoder {
    fn caps(&self) -> &EncoderCaps {
        &self.caps
    }

    fn holds_speakers(&self, layout: ChannelLayout) -> bool {
        matches!(layout.channels(), 4 | 7 | 8) || layout.named_mask().is_none()
    }

    fn begin(
        &mut self,
        sink: &mut dyn OutputSink,
        spec: &PcmSpec,
        _quality: Option<Quality>,
        tags: &AudioTags,
    ) -> Result<(), CodecError> {
        let bit_depth = match spec.format {
            SampleFormat::S16 => 16,
            SampleFormat::S24 => 24,
            SampleFormat::S32 => 32,
            other => return Err(unsupported(format!("ALAC cannot carry {other} samples"))),
        };
        if spec.layout.channels() == 4 && !spec.layout.is_centre_four() {
            return Err(unsupported(
                "ALAC has no quad layout: its only four-channel layout is front left, front right, centre, back centre, so a quad source (front left, front right, back left, back right) is refused",
            ));
        }
        if spec.layout.channels() == 8 && !spec.layout.is_seven_one_front() {
            return Err(unsupported(
                "ALAC has no 7.1 layout with side speakers: its only eight-channel layout puts them in front, left and right of centre, so a 7.1 source with side speakers, or with no speaker names, is refused",
            ));
        }
        if spec.layout.other_seven_mask().is_some() {
            return Err(unsupported(
                "the only seven-channel layout of ALAC is 6.1 with back speakers, so a source that names seven other speakers, such as 7.0, is refused",
            ));
        }
        let alac = AlacEncoder::new(AlacStreamConfig {
            sample_rate: spec.sample_rate,
            channels: spec.layout.channels(),
            bit_depth,
        })?;
        let head = ftyp();
        let start = sink.stream_position()?;
        sink.write_all(&head)?;
        sink.write_all(&1_u32.to_be_bytes())?;
        sink.write_all(b"mdat")?;
        sink.write_all(&[0; 8])?;
        self.run = Some(Run {
            alac,
            spec: *spec,
            pending: Vec::new(),
            sizes: Vec::new(),
            frames: 0,
            mdat_start: start + head.len() as u64,
            position: start + head.len() as u64 + MDAT_HEADER,
            tags: tags.clone(),
        });
        Ok(())
    }

    fn write(&mut self, sink: &mut dyn OutputSink, chunk: &PcmChunk) -> Result<(), CodecError> {
        let run = self.run.as_mut().expect("begin runs before write");
        samples_of(chunk, &mut run.pending);
        run.drain(sink, false)
    }

    fn finish(&mut self, sink: &mut dyn OutputSink) -> Result<(), CodecError> {
        let mut run = self.run.take().expect("begin runs before finish");
        run.drain(sink, true)?;
        let data = run.position - run.mdat_start - MDAT_HEADER;
        let mut wide = false;
        let mut size = run.moov(0, wide).len() as u64;
        if run.mdat_start + size + MDAT_HEADER + data > u64::from(u32::MAX) {
            wide = true;
            size = run.moov(0, wide).len() as u64;
        }
        let moov = run.moov(run.mdat_start + size + MDAT_HEADER, wide);
        sink.flush()?;
        shift_forward(sink, run.mdat_start, run.position, size)?;
        sink.seek(SeekFrom::Start(run.mdat_start))?;
        sink.write_all(&moov)?;
        sink.write_all(&1_u32.to_be_bytes())?;
        sink.write_all(b"mdat")?;
        sink.write_all(&(MDAT_HEADER + data).to_be_bytes())?;
        sink.seek(SeekFrom::End(0))?;
        Ok(())
    }

    fn working_set_bytes(&self) -> usize {
        COPY_BLOCK
            + self.run.as_ref().map_or(0, |run| {
                run.pending.capacity() * 4 + run.sizes.capacity() * 4 + (FRAME_FRAMES << 5)
            })
    }
}
