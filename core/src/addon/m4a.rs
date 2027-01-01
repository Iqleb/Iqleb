use std::fs::File;
use std::io::{BufReader, Read, Seek, SeekFrom};
use std::ops::Range;
use std::path::Path;

use super::check::STOPPED;
use crate::convert::resources::memory_share;
use crate::iso_bmff::tables::{chunk_offsets, sample_sizes, sample_to_chunk, TableFault};
use crate::iso_bmff::{Fault, FourCc, Siblings};
use crate::video::{BmffDemuxer, Codec, Demuxer, VideoLimits};

const MAX_MOVIE_HEADER_BYTES: u64 = 64 << 20;
const DEMUXER_BYTES_PER_PACKET: usize = 80;
const IN_THIS_FILE: [u8; 4] = [0, 0, 0, 1];
const SOUND_ENTRY_BYTES: usize = 28;

pub(super) fn check(file: &Path, stop: &dyn Fn() -> bool) -> Result<(), String> {
    one_plain_track(file)?;
    let limits = VideoLimits::default();
    let mut demuxer = BmffDemuxer::open(file, &limits).map_err(|error| error.to_string())?;
    let info = demuxer.info().clone();
    limits
        .check_declared(file, &info)
        .map_err(|refusal| refusal.to_string())?;
    if info.streams.len() != 1 || info.streams[0].codec != Codec::Aac {
        return Err("it does not hold exactly one AAC stream".to_string());
    }
    if info.streams[0].config.codec_private.is_empty() {
        return Err("it does not say how to decode its sound".to_string());
    }
    let mut packets = 0;
    while demuxer
        .next_packet()
        .map_err(|error| error.to_string())?
        .is_some()
    {
        packets += 1;
        if packets > limits.max_packets {
            return Err("it holds too many packets".to_string());
        }
        if stop() {
            return Err(STOPPED.to_string());
        }
    }
    if packets == 0 {
        return Err("it holds no sound".to_string());
    }
    Ok(())
}

fn broken(_: Fault) -> String {
    "a box is damaged".to_string()
}

fn wrong(_: TableFault) -> String {
    "a table is damaged".to_string()
}

struct Boxes<'a>(Vec<(FourCc, &'a [u8])>);

impl<'a> Boxes<'a> {
    fn read(data: &'a [u8], known: &[&FourCc]) -> Result<Self, String> {
        let mut found: Vec<(FourCc, &[u8])> = Vec::new();
        let mut siblings = Siblings::new(data);
        while siblings.remaining() > 0 {
            let (kind, body) = siblings.next_box().map_err(broken)?;
            if !known.contains(&&kind) || found.iter().any(|(earlier, _)| *earlier == kind) {
                return Err(unexpected(kind));
            }
            found.push((kind, body));
        }
        Ok(Self(found))
    }

    fn find(&self, kind: &FourCc) -> Option<&'a [u8]> {
        self.0
            .iter()
            .find(|(name, _)| name == kind)
            .map(|(_, body)| *body)
    }

    fn get(&self, kind: &FourCc) -> Result<&'a [u8], String> {
        self.find(kind)
            .ok_or_else(|| format!("it has no '{}' box", kind.escape_ascii()))
    }
}

fn unexpected(kind: FourCc) -> String {
    format!("it holds an unexpected '{}' box", kind.escape_ascii())
}

struct Outline {
    movie: Vec<u8>,
    sound: Range<u64>,
}

fn outline(file: &Path) -> Result<Outline, String> {
    let told = |error: std::io::Error| error.to_string();
    let mut file = BufReader::new(File::open(file).map_err(told)?);
    let end = file.get_ref().metadata().map_err(told)?.len();
    let (mut movie, mut sound) = (None, None);
    let mut at = 0;
    while at < end {
        let mut start = Vec::with_capacity(16);
        file.seek(SeekFrom::Start(at)).map_err(told)?;
        file.by_ref()
            .take(16)
            .read_to_end(&mut start)
            .map_err(told)?;
        let [a, b, c, d, w, x, y, z, long @ ..] = &start[..] else {
            return Err("it ends inside a box header".to_string());
        };
        let kind = [*w, *x, *y, *z];
        let (header, size) = match (u32::from_be_bytes([*a, *b, *c, *d]), long.try_into()) {
            (0, _) => (8, end - at),
            (1, Ok(long)) => (16, u64::from_be_bytes(long)),
            (size, _) => (8, u64::from(size)),
        };
        if size < header || size > end - at {
            return Err("a box runs past the end of the file".to_string());
        }
        let body = at + header..at + size;
        file.seek(SeekFrom::Start(body.start)).map_err(told)?;
        let mut inside = file.by_ref().take(size - header);
        match &kind {
            b"ftyp" if at == 0 => {}
            _ if at == 0 => return Err(unexpected(kind)),
            b"moov" if movie.is_none() && size <= MAX_MOVIE_HEADER_BYTES => {
                let mut bytes = Vec::new();
                inside
                    .take(MAX_MOVIE_HEADER_BYTES)
                    .read_to_end(&mut bytes)
                    .map_err(told)?;
                movie = Some(bytes);
            }
            b"mdat" if sound.is_none() => sound = Some(body),
            b"free" | b"skip" => {
                let mut block = Vec::new();
                while inside
                    .by_ref()
                    .take(1 << 16)
                    .read_to_end(&mut block)
                    .map_err(told)?
                    > 0
                {
                    if block.iter().any(|byte| *byte != 0) {
                        return Err("it holds data in its free space".to_string());
                    }
                    block.clear();
                }
            }
            _ => return Err(unexpected(kind)),
        }
        at += size;
    }
    Ok(Outline {
        movie: movie.ok_or("it has no 'moov' box")?,
        sound: sound.ok_or("it has no 'mdat' box")?,
    })
}

fn one_plain_track(file: &Path) -> Result<(), String> {
    let Outline { movie, sound } = outline(file)?;
    let movie = Boxes::read(&movie, &[b"mvhd", b"trak", b"iods", b"udta"])?;
    let track = Boxes::read(movie.get(b"trak")?, &[b"tkhd", b"edts", b"mdia", b"udta"])?;
    let media = Boxes::read(track.get(b"mdia")?, &[b"mdhd", b"hdlr", b"minf"])?;
    let info = Boxes::read(media.get(b"minf")?, &[b"smhd", b"dinf", b"stbl"])?;
    let place = Boxes::read(info.get(b"dinf")?, &[b"dref"])?.get(b"dref")?;
    let place = place.get(8..).ok_or("a box is damaged")?;
    if Boxes::read(place, &[b"url "])?.get(b"url ")? != IN_THIS_FILE {
        return Err("it points to data in another file".to_string());
    }
    let tables = Boxes::read(
        info.get(b"stbl")?,
        &[
            b"stsd", b"stts", b"stsc", b"stsz", b"stco", b"co64", b"sgpd", b"sbgp",
        ],
    )?;
    let entries = tables.get(b"stsd")?.get(8..).ok_or("a box is damaged")?;
    let entry = Boxes::read(entries, &[b"mp4a"])?.get(b"mp4a")?;
    let details = entry.get(SOUND_ENTRY_BYTES..).ok_or("a box is damaged")?;
    Boxes::read(details, &[b"esds", b"btrt"])?.get(b"esds")?;
    packets_fill(&tables, sound)
}

fn packets_fill(tables: &Boxes, sound: Range<u64>) -> Result<(), String> {
    let sizes = sample_sizes(tables.get(b"stsz")?).map_err(wrong)?;
    if sizes.fixed == 0 && !sizes.fits() {
        return Err("a table is damaged".to_string());
    }
    if (sizes.count as usize).saturating_mul(DEMUXER_BYTES_PER_PACKET) > memory_share() {
        return Err("checking it needs more memory than there is".to_string());
    }
    let (listed, same) = match sizes.fixed {
        0 => (usize::MAX, 0),
        _ => (0, sizes.count as usize),
    };
    let mut packets = sizes
        .sizes()
        .take(listed)
        .chain((0..same).map(|_| sizes.fixed))
        .map(u64::from);
    let (_, runs) = sample_to_chunk(tables.get(b"stsc")?).map_err(wrong)?;
    let mut runs = runs.peekable();
    let mut in_chunk = 0;
    let mut at = sound.start;
    let mut follow = |chunks: &mut dyn Iterator<Item = u64>| {
        for (number, start) in (1u32..).zip(chunks) {
            while let Some((_, packets, description)) = runs.next_if(|run| run.0 <= number) {
                in_chunk = packets;
                if description != 1 {
                    return Err("a table is damaged".to_string());
                }
            }
            if start != at || in_chunk == 0 {
                return Err("its packets do not follow each other".to_string());
            }
            for _ in 0..in_chunk {
                match packets.next() {
                    Some(size) if size > 0 && size <= sound.end - at => at += size,
                    _ => return Err("a packet is empty, missing or outside the file".to_string()),
                }
            }
        }
        if at != sound.end || packets.next().is_some() {
            return Err("it holds data that belongs to no packet".to_string());
        }
        Ok(())
    };
    match (tables.find(b"stco"), tables.find(b"co64")) {
        (Some(table), None) => follow(&mut chunk_offsets(table, false).map_err(wrong)?.1),
        (None, Some(table)) => follow(&mut chunk_offsets(table, true).map_err(wrong)?.1),
        _ => Err("it does not hold exactly one table of chunks".to_string()),
    }
}
