use std::fs::File;
use std::io::{BufReader, Read, Seek, SeekFrom};
use std::path::Path;

use super::super::alac::AlacConfig;
use super::super::bytes::{
    channel_bitmap, damaged, text, unsupported, Bytes, MAX_CHUNKS, MAX_TEXT_CHUNK,
};
use super::super::error::CodecError;
use super::super::flac::flac_decoder;
use super::super::formats::AnyDecoder;
use super::super::metadata::AudioTags;
use super::super::mp3::{open_mp3_packets, PacketTable};
use super::super::pcm::{ChannelLayout, PcmSpec, SampleFormat};
use super::super::pipeline::PcmDecoder;
use super::super::raw::{Conversion, RawDecoder};
use super::super::stream::{CodecInfo, StreamInfo};
use super::super::tag_text::{number_of, year};
use super::super::wav::pcm_bitrate;
use super::alac::{CafAlacDecoder, Packets};

const CHUNK_HEADER: u64 = 12;
const DESC_BYTES: u64 = 32;
const FLOAT: u32 = 1;
const LITTLE_ENDIAN: u32 = 2;
const STREAMINFO_BYTES: usize = 34;

struct Desc {
    rate: u32,
    kind: [u8; 4],
    flags: u32,
    bytes_per_packet: u32,
    frames_per_packet: u32,
    channels: u32,
    bits: u32,
}

pub(super) struct Data {
    pub start: u64,
    pub bytes: u64,
}

fn parse_desc(body: &[u8]) -> Result<Desc, CodecError> {
    let mut fields = Bytes::new(body);
    let rate = f64::from_be_bytes(fields.array()?);
    if !rate.is_finite() || rate < 0.0 || rate.fract() != 0.0 || rate > f64::from(u32::MAX) {
        return Err(damaged("the sample rate is not a whole number of hertz"));
    }
    Ok(Desc {
        rate: rate as u32,
        kind: fields.array()?,
        flags: fields.u32_be()?,
        bytes_per_packet: fields.u32_be()?,
        frames_per_packet: fields.u32_be()?,
        channels: fields.u32_be()?,
        bits: fields.u32_be()?,
    })
}

fn info_tags(body: &[u8]) -> AudioTags {
    let mut tags = AudioTags::default();
    let mut aliases = AudioTags::default();
    let mut fields = Bytes::new(body);
    let Ok(count) = fields.u32_be() else {
        return tags;
    };
    let rest = fields.take(fields.left()).unwrap_or_default();
    let mut strings = rest.split(|byte| *byte == 0);
    for _ in 0..count {
        let (Some(key), Some(value)) = (strings.next(), strings.next()) else {
            break;
        };
        let (Some(key), Some(value)) = (text(key), text(value)) else {
            continue;
        };
        match key.to_ascii_lowercase().as_str() {
            "title" => tags.title = tags.title.take().or(Some(value)),
            "artist" => tags.artist = tags.artist.take().or(Some(value)),
            "album" => tags.album = tags.album.take().or(Some(value)),
            "genre" => tags.genre = tags.genre.take().or(Some(value)),
            "comments" | "comment" => tags.comment = tags.comment.take().or(Some(value)),
            "year" | "recorded date" => tags.year = tags.year.or_else(|| year(&value)),
            "track number" => tags.track = tags.track.or_else(|| number_of(&value)),
            "track" => aliases.track = aliases.track.or_else(|| number_of(&value)),
            "date" => aliases.year = aliases.year.or_else(|| year(&value)),
            "album_artist" => tags.album_artist = tags.album_artist.take().or(Some(value)),
            "disc" => tags.disc = tags.disc.or_else(|| number_of(&value)),
            _ => {}
        }
    }
    tags.fill_from(aliases);
    tags
}

fn streaminfo(cookie: &[u8]) -> Result<&[u8], CodecError> {
    if cookie.len() == STREAMINFO_BYTES {
        return Ok(cookie);
    }
    let mut fields = Bytes::new(cookie);
    if fields.array::<4>()? != *b"fLaC" {
        return Err(damaged("the FLAC magic cookie does not start with fLaC"));
    }
    loop {
        let [header, a, b, c] = fields.array()?;
        let size = usize::from(a) << 16 | usize::from(b) << 8 | usize::from(c);
        let body = fields.take(size)?;
        if header & 0x7F == 0 {
            return Ok(body);
        }
        if header & 0x80 != 0 {
            return Err(damaged("the FLAC magic cookie has no STREAMINFO block"));
        }
    }
}

fn streaminfo_from_first_frame(
    file: &mut BufReader<File>,
    data: &Data,
    desc: &Desc,
) -> Result<Vec<u8>, CodecError> {
    file.seek(SeekFrom::Start(data.start))?;
    let mut head = [0; 4];
    file.take(data.bytes)
        .read_exact(&mut head)
        .map_err(|_| damaged("the FLAC audio ends in its first frame"))?;
    let bits = [0, 8, 12, 0, 16, 20, 24, 32][usize::from(head[3] >> 1 & 7)];
    if bits == 0 {
        return Err(damaged(
            "the FLAC audio has no magic cookie and the first frame does not state its sample size",
        ));
    }
    if desc.rate >= 1 << 20 || !(1..=8).contains(&desc.channels) {
        return Err(damaged(
            "the desc chunk states a rate or channel count that FLAC cannot hold",
        ));
    }
    let packed = u64::from(desc.rate) << 44 | u64::from(desc.channels - 1) << 41 | (bits - 1) << 36;
    Ok([
        &[0, 0, 0xFF, 0xFF][..],
        &[0; 6],
        &packed.to_be_bytes(),
        &[0; 16],
    ]
    .concat())
}

fn read_body(
    file: &mut BufReader<File>,
    start: u64,
    size: u64,
    what: &str,
) -> Result<Vec<u8>, CodecError> {
    if size > MAX_TEXT_CHUNK {
        return Err(unsupported(format!(
            "a {what} chunk of {size} bytes; Iqleb reads up to {MAX_TEXT_CHUNK}"
        )));
    }
    file.seek(SeekFrom::Start(start))?;
    let mut body = vec![0; size.min(MAX_TEXT_CHUNK) as usize];
    file.read_exact(&mut body)
        .map_err(|_| damaged(format!("the {what} chunk is cut short")))?;
    Ok(body)
}

fn lpcm(desc: &Desc) -> Result<(SampleFormat, Conversion), CodecError> {
    let float = desc.flags & FLOAT != 0;
    let little = desc.flags & LITTLE_ENDIAN != 0;
    let order = if little {
        Conversion::Native
    } else {
        Conversion::SwapBytes
    };
    let (format, conversion) = match (float, desc.bits) {
        (false, 8) => (SampleFormat::U8, Conversion::FlipSign),
        (false, 16) => (SampleFormat::S16, order),
        (false, 24) => (SampleFormat::S24, order),
        (false, 32) => (SampleFormat::S32, order),
        (true, 32) => (SampleFormat::F32, order),
        (true, 64) => (SampleFormat::F64, order),
        (_, bits) => return Err(unsupported(format!("{bits}-bit samples"))),
    };
    if desc.frames_per_packet != 1
        || u64::from(desc.bytes_per_packet) != u64::from(desc.channels) * u64::from(desc.bits / 8)
    {
        return Err(unsupported(
            "linear PCM that is not packed one frame per packet",
        ));
    }
    Ok((format, conversion))
}

fn refusal(kind: &[u8; 4]) -> CodecError {
    match kind {
        b"aac " | b"aach" | b"aacp" => unsupported(
            "AAC audio in a CAF file; AAC is under an active patent pool, so Iqleb has no AAC decoder and only linear PCM, FLAC, ALAC and MP3 CAF files convert",
        ),
        other => unsupported(format!(
            "'{}' audio in a CAF file; only linear PCM, FLAC, ALAC and MP3 CAF files convert",
            String::from_utf8_lossy(other)
        )),
    }
}

pub fn open_caf(path: &Path) -> Result<AnyDecoder, CodecError> {
    let file = File::open(path)?;
    let len = file.metadata()?.len();
    let mut file = BufReader::new(file);
    let mut head = [0; 8];
    file.read_exact(&mut head)
        .map_err(|_| damaged("the file is too short to be a CAF file"))?;
    if &head[..4] != b"caff" {
        return Err(damaged("the file does not start with the caff marker"));
    }
    let version = u16::from_be_bytes([head[4], head[5]]);
    if version != 1 {
        return Err(unsupported(format!("CAF version {version}")));
    }

    let mut desc = None;
    let mut cookie = None;
    let mut packets = None;
    let mut data = None;
    let mut mask = None;
    let mut tags = AudioTags::default();
    let mut at = head.len() as u64;
    for _ in 0..MAX_CHUNKS {
        if at.saturating_add(CHUNK_HEADER) > len {
            break;
        }
        file.seek(SeekFrom::Start(at))?;
        let mut header = [0; CHUNK_HEADER as usize];
        file.read_exact(&mut header)?;
        let kind: [u8; 4] = header[..4].try_into().expect("four bytes");
        let size = i64::from_be_bytes(header[4..].try_into().expect("eight bytes"));
        let start = at + CHUNK_HEADER;
        let available = len - start;
        let unknown = size == -1 && &kind == b"data";
        if size < 0 && !unknown {
            return Err(damaged("a chunk declares a negative size"));
        }
        let size = if unknown { available } else { size as u64 };
        if size > available {
            return Err(damaged(format!(
                "the '{}' chunk declares {size} bytes but the file ends after {available}",
                String::from_utf8_lossy(&kind)
            )));
        }
        if desc.is_none() && &kind != b"desc" {
            return Err(damaged("the first chunk is not the audio description"));
        }
        match &kind {
            b"desc" if desc.is_none() => {
                if size < DESC_BYTES {
                    return Err(damaged("the desc chunk is shorter than its fields"));
                }
                desc = Some(parse_desc(&read_body(
                    &mut file, start, DESC_BYTES, "desc",
                )?)?);
            }
            b"kuki" => cookie = Some(read_body(&mut file, start, size, "kuki")?),
            b"pakt" => packets = Some(read_body(&mut file, start, size, "pakt")?),
            b"chan" => {
                mask = channel_bitmap(&read_body(&mut file, start, size.min(8), "chan")?);
            }
            b"info" => tags = info_tags(&read_body(&mut file, start, size, "info")?),
            b"data" if data.is_none() => {
                if size < 4 {
                    return Err(damaged("the data chunk is shorter than its header"));
                }
                data = Some(Data {
                    start: start + 4,
                    bytes: size - 4,
                });
            }
            _ => {}
        }
        if unknown {
            break;
        }
        at = start + size;
    }
    let desc = desc.ok_or_else(|| damaged("the file has no desc chunk"))?;
    let data = data.ok_or_else(|| damaged("the file has no data chunk"))?;
    let layout = u16::try_from(desc.channels)
        .ok()
        .and_then(|channels| ChannelLayout::with_mask(channels, mask.unwrap_or(0)))
        .ok_or_else(|| damaged(format!("the file declares {} channels", desc.channels)))?;
    let spec = |format| PcmSpec {
        sample_rate: desc.rate,
        layout,
        format,
    };
    let packets = |variable| {
        packets
            .as_deref()
            .map(|body| Packets::parse(body, variable))
            .transpose()
    };

    match &desc.kind {
        b"lpcm" => {
            let (format, conversion) = lpcm(&desc)?;
            let spec = spec(format);
            let frames = data.bytes / u64::from(desc.bytes_per_packet);
            let info = StreamInfo {
                container: "CAF",
                codec: CodecInfo {
                    name: "PCM",
                    lossy: false,
                },
                spec,
                total_frames: Some(frames),
                bit_depth: Some(desc.bits as u16),
                bitrate_bps: pcm_bitrate(&spec),
            };
            RawDecoder::new(info, tags, file, data.start, conversion)
                .map(|decoder| AnyDecoder::Raw(Box::new(decoder)))
        }
        b"flac" => {
            let (properties, valid) = match &cookie {
                Some(cookie) => (
                    streaminfo(cookie)?.to_vec(),
                    packets(false)?.map(|packets| packets.valid_frames),
                ),
                None => (streaminfo_from_first_frame(&mut file, &data, &desc)?, None),
            };
            file.seek(SeekFrom::Start(data.start))?;
            flac_decoder(
                file,
                &properties,
                tags,
                len,
                "CAF",
                valid.filter(|v| *v > 0),
                mask,
            )
            .map(|decoder| AnyDecoder::Flac(Box::new(decoder.ending_at(data.start + data.bytes))))
        }
        b"alac" => {
            let cookie = cookie.ok_or_else(|| damaged("the ALAC audio has no magic cookie"))?;
            let config = AlacConfig::parse(&cookie)?;
            if u32::from(config.channels) != desc.channels {
                return Err(damaged(
                    "the ALAC configuration and the desc chunk disagree on channels",
                ));
            }
            let packets = packets(desc.bytes_per_packet == 0)?
                .ok_or_else(|| damaged("the ALAC audio has no packet table"))?;
            CafAlacDecoder::new(
                config,
                desc.rate,
                desc.frames_per_packet,
                tags,
                file,
                data,
                packets,
            )
            .map(|decoder| AnyDecoder::CafAlac(Box::new(decoder)))
        }
        b".mp3" => {
            if desc.bytes_per_packet != 0 {
                return Err(unsupported("MP3 audio in fixed-size packets"));
            }
            let packets =
                packets(true)?.ok_or_else(|| damaged("the MP3 audio has no packet table"))?;
            let table = PacketTable {
                sizes: packets.sizes,
                valid_frames: packets.valid_frames,
                priming: packets.priming,
                remainder: packets.remainder,
            };
            let decoder = open_mp3_packets(file, tags, data.start, data.bytes, table)?;
            let found = decoder.info().spec;
            if found.sample_rate != desc.rate || found.channels() != desc.channels as usize {
                return Err(damaged(
                    "the MP3 frames and the desc chunk disagree on rate or channels",
                ));
            }
            Ok(AnyDecoder::Mp3(Box::new(decoder)))
        }
        other => Err(refusal(other)),
    }
}
