use std::fs::File;
use std::io::{self, BufReader, Read, Seek, SeekFrom};
use std::ops::Range;
use std::path::Path;

use super::super::bytes::{damaged, text};
use super::super::error::{CodecError, Refusal};
use super::super::limits::{MAX_ART_BYTES, MAX_TAG_BYTES};
use super::super::metadata::{AudioTags, CoverArt, NumberOf};
use super::super::tag_text::{number_of, year};

const FRONT_COVER: u8 = 3;
pub(super) const ID3V1_BYTES: u64 = 128;
const APE_BYTES: u64 = 32;
const PICTURE_OVERHEAD: usize = 1 << 10;
const MAX_TEXT_FRAME: usize = 2 * MAX_TAG_BYTES + 3;
const MAX_PICTURE_FRAME: usize = MAX_ART_BYTES + PICTURE_OVERHEAD;

const GENRES: [&str; 80] = [
    "Blues",
    "Classic Rock",
    "Country",
    "Dance",
    "Disco",
    "Funk",
    "Grunge",
    "Hip-Hop",
    "Jazz",
    "Metal",
    "New Age",
    "Oldies",
    "Other",
    "Pop",
    "R&B",
    "Rap",
    "Reggae",
    "Rock",
    "Techno",
    "Industrial",
    "Alternative",
    "Ska",
    "Death Metal",
    "Pranks",
    "Soundtrack",
    "Euro-Techno",
    "Ambient",
    "Trip-Hop",
    "Vocal",
    "Jazz+Funk",
    "Fusion",
    "Trance",
    "Classical",
    "Instrumental",
    "Acid",
    "House",
    "Game",
    "Sound Clip",
    "Gospel",
    "Noise",
    "AlternRock",
    "Bass",
    "Soul",
    "Punk",
    "Space",
    "Meditative",
    "Instrumental Pop",
    "Instrumental Rock",
    "Ethnic",
    "Gothic",
    "Darkwave",
    "Techno-Industrial",
    "Electronic",
    "Pop-Folk",
    "Eurodance",
    "Dream",
    "Southern Rock",
    "Comedy",
    "Cult",
    "Gangsta",
    "Top 40",
    "Christian Rap",
    "Pop/Funk",
    "Jungle",
    "Native American",
    "Cabaret",
    "New Wave",
    "Psychedelic",
    "Rave",
    "Showtunes",
    "Trailer",
    "Lo-Fi",
    "Tribal",
    "Acid Punk",
    "Acid Jazz",
    "Polka",
    "Retro",
    "Musical",
    "Rock & Roll",
    "Hard Rock",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Field {
    Title,
    Artist,
    Album,
    AlbumArtist,
    Track,
    Disc,
    Year,
    Genre,
    Comment,
    UserComment,
    Picture,
}

impl Field {
    fn of(id: &[u8]) -> Option<Self> {
        Some(match id {
            b"TIT2" | b"TT2" => Self::Title,
            b"TPE1" | b"TP1" => Self::Artist,
            b"TALB" | b"TAL" => Self::Album,
            b"TPE2" | b"TP2" => Self::AlbumArtist,
            b"TRCK" | b"TRK" => Self::Track,
            b"TPOS" | b"TPA" => Self::Disc,
            b"TDRC" | b"TYER" | b"TYE" => Self::Year,
            b"TCON" | b"TCO" => Self::Genre,
            b"COMM" | b"COM" => Self::Comment,
            b"TXXX" | b"TXX" => Self::UserComment,
            b"APIC" | b"PIC" => Self::Picture,
            _ => return None,
        })
    }

    fn held(self, tags: &AudioTags, selected: &Selection) -> bool {
        match self {
            Self::Title => tags.title.is_some(),
            Self::Artist => tags.artist.is_some(),
            Self::Album => tags.album.is_some(),
            Self::AlbumArtist => tags.album_artist.is_some(),
            Self::Track => tags.track.is_some(),
            Self::Disc => tags.disc.is_some(),
            Self::Year => tags.year.is_some(),
            Self::Genre => tags.genre.is_some(),
            Self::Comment => tags.comment.is_some(),
            Self::UserComment => tags.comment.is_some() || selected.comment.is_some(),
            Self::Picture => selected.front,
        }
    }
}

#[derive(Default)]
struct Selection {
    front: bool,
    comment: Option<String>,
}

struct Unsync<R> {
    inner: R,
    last: u8,
}

impl<R: Read> Read for Unsync<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let mut byte = [0];
        let mut filled = 0;
        while filled < buf.len() && self.inner.read(&mut byte)? == 1 {
            if self.last == 0xFF && byte[0] == 0 {
                self.last = 0;
                continue;
            }
            self.last = byte[0];
            buf[filled] = byte[0];
            filled += 1;
        }
        Ok(filled)
    }
}

pub(in crate::audio) fn chunk_tags(
    file: &mut BufReader<File>,
    start: u64,
    end: u64,
    path: &Path,
) -> Result<AudioTags, CodecError> {
    let mut tags = AudioTags::default();
    let mut selected = Selection::default();
    match id3v2(file, start, end, path, &mut tags, &mut selected) {
        Err(CodecError::Damaged(_)) => Ok(AudioTags::default()),
        read => read.map(|_| {
            tags.comment = tags.comment.or(selected.comment);
            tags
        }),
    }
}

pub(super) struct Layout {
    pub tags: AudioTags,
    pub audio: Range<u64>,
}

pub(super) fn read_layout(
    file: &mut BufReader<File>,
    len: u64,
    path: &Path,
) -> Result<Layout, CodecError> {
    let mut tags = AudioTags::default();
    let mut selected = Selection::default();
    let mut start = 0;
    while let Some(end) = id3v2(file, start, len, path, &mut tags, &mut selected)? {
        start = end;
    }
    tags.comment = tags.comment.or(selected.comment);
    let mut end = len;
    if let Some(v1) = id3v1(file, start, end)? {
        fill_from_v1(&mut tags, &v1);
        end -= ID3V1_BYTES;
    }
    end = ape_start(file, start, end)?;
    Ok(Layout {
        tags,
        audio: start..end,
    })
}

pub(super) fn syncsafe(bytes: &[u8]) -> u64 {
    bytes
        .iter()
        .fold(0, |size, byte| (size << 7) | u64::from(byte & 0x7F))
}

fn big_endian(bytes: &[u8]) -> u64 {
    bytes
        .iter()
        .fold(0, |size, byte| (size << 8) | u64::from(*byte))
}

fn skip(body: &mut dyn Read, count: u64) -> Result<bool, CodecError> {
    Ok(io::copy(&mut body.take(count), &mut io::sink())? == count)
}

fn id3v2(
    file: &mut BufReader<File>,
    at: u64,
    len: u64,
    path: &Path,
    tags: &mut AudioTags,
    selected: &mut Selection,
) -> Result<Option<u64>, CodecError> {
    if at + 10 > len {
        return Ok(None);
    }
    file.seek(SeekFrom::Start(at))?;
    let mut header = [0; 10];
    file.read_exact(&mut header)?;
    if &header[..3] != b"ID3" {
        return Ok(None);
    }
    let major = header[3];
    let flags = header[5];
    let size = syncsafe(&header[6..]);
    let footer = if major == 4 && flags & 0x10 != 0 {
        10
    } else {
        0
    };
    let end = at + 10 + size + footer;
    if end > len {
        return Err(damaged(format!(
            "the ID3v2 tag declares {size} bytes, more than the file holds"
        )));
    }
    if (2..=4).contains(&major) {
        let mut body: Box<dyn Read + '_> = if major < 4 && flags & 0x80 != 0 {
            Box::new(Unsync {
                inner: file.take(size),
                last: 0,
            })
        } else {
            Box::new(file.take(size))
        };
        frames(
            &mut body,
            major,
            flags & 0x80 != 0,
            size,
            path,
            tags,
            selected,
        )?;
    }
    Ok(Some(end))
}

fn frames(
    body: &mut dyn Read,
    major: u8,
    unsync_all: bool,
    mut left: u64,
    path: &Path,
    tags: &mut AudioTags,
    selected: &mut Selection,
) -> Result<(), CodecError> {
    let id_len = if major == 2 { 3 } else { 4 };
    let header_len = if major == 2 { 6 } else { 10 };
    loop {
        left = left.saturating_sub(header_len as u64);
        let mut header = [0; 10];
        let mut short = [0; 6];
        let read = if major == 2 {
            body.read_exact(&mut short)
                .map(|()| header[..6].copy_from_slice(&short))
        } else {
            body.read_exact(&mut header)
        };
        if read.is_err() || header[0] == 0 {
            return Ok(());
        }
        let id = &header[..id_len];
        let size = match major {
            2 => big_endian(&header[3..6]),
            3 => big_endian(&header[4..8]),
            _ => syncsafe(&header[4..8]),
        };
        let flags = if major == 2 {
            0
        } else {
            u16::from_be_bytes([header[8], header[9]])
        };
        let readable = match major {
            3 => flags & 0x00C0 == 0,
            4 => flags & 0x000C == 0,
            _ => true,
        };
        if size > left {
            return Ok(());
        }
        left -= size;
        let field = Field::of(id).filter(|field| {
            readable
                && !field.held(tags, selected)
                && (*field != Field::UserComment || size <= MAX_TEXT_FRAME as u64)
        });
        let Some(field) = field else {
            if !skip(body, size)? {
                return Ok(());
            }
            continue;
        };
        let cap = if field == Field::Picture {
            MAX_PICTURE_FRAME
        } else {
            MAX_TEXT_FRAME
        };
        if size > cap as u64 {
            let path = path.display().to_string();
            let bytes = usize::try_from(size).unwrap_or(usize::MAX);
            return Err(CodecError::Refused(if field == Field::Picture {
                Refusal::ArtBytes {
                    path,
                    bytes,
                    limit: MAX_ART_BYTES,
                }
            } else {
                Refusal::TagBytes {
                    path,
                    bytes,
                    limit: MAX_TAG_BYTES,
                }
            }));
        }
        let mut data = vec![0; (size as usize).min(MAX_PICTURE_FRAME)];
        if body.read_exact(&mut data).is_err() {
            return Ok(());
        }
        if major == 4 {
            data = v24_body(data, flags, unsync_all);
        } else if major == 3 && flags & 0x0020 != 0 && !data.is_empty() {
            data.remove(0);
        }
        apply(field, major, &data, tags, selected);
    }
}

fn v24_body(mut data: Vec<u8>, flags: u16, unsync_all: bool) -> Vec<u8> {
    if flags & 0x0002 != 0 || unsync_all {
        let reader = Unsync {
            inner: data.as_slice(),
            last: 0,
        };
        let mut plain = Vec::with_capacity(data.len().min(MAX_PICTURE_FRAME));
        let _ = reader
            .take(MAX_PICTURE_FRAME as u64)
            .read_to_end(&mut plain);
        data = plain;
    }
    let extra = usize::from(flags & 0x0040 != 0) + if flags & 0x0001 != 0 { 4 } else { 0 };
    data.drain(..extra.min(data.len()));
    data
}

fn split(encoding: u8, bytes: &[u8]) -> (String, &[u8]) {
    let wide = matches!(encoding, 1 | 2);
    let unit = if wide { 2 } else { 1 };
    let end = bytes
        .chunks(unit)
        .position(|chunk| chunk.iter().all(|byte| *byte == 0) && chunk.len() == unit)
        .map_or(bytes.len(), |index| index * unit);
    let rest = &bytes[(end + unit).min(bytes.len())..];
    let raw = &bytes[..end];
    let decoded = match encoding {
        0 => raw.iter().map(|byte| char::from(*byte)).collect(),
        1 | 2 => {
            let (little, raw) = match raw {
                [0xFF, 0xFE, rest @ ..] => (true, rest),
                [0xFE, 0xFF, rest @ ..] => (false, rest),
                _ => (encoding == 1, raw),
            };
            let units = raw.as_chunks::<2>().0.iter().map(|pair| {
                if little {
                    u16::from_le_bytes([pair[0], pair[1]])
                } else {
                    u16::from_be_bytes([pair[0], pair[1]])
                }
            });
            char::decode_utf16(units)
                .map(|unit| unit.unwrap_or(char::REPLACEMENT_CHARACTER))
                .collect()
        }
        _ => String::from_utf8_lossy(raw).into_owned(),
    };
    (decoded, rest)
}

fn value(data: &[u8]) -> Option<String> {
    let (&encoding, rest) = data.split_first()?;
    let (text, _) = split(encoding, rest);
    let trimmed = text.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_string())
}

pub(in crate::audio) fn numbered_genre(index: usize) -> Option<&'static str> {
    GENRES.get(index).copied()
}

fn genre(text: &str) -> Option<String> {
    let named = |number: &str| {
        number
            .parse::<usize>()
            .ok()
            .and_then(|index| GENRES.get(index))
            .map(|name| (*name).to_string())
    };
    if let Some(rest) = text.strip_prefix('(') {
        if let Some((number, after)) = rest.split_once(')') {
            let after = after.trim();
            if !after.is_empty() {
                return Some(after.to_string());
            }
            return named(number).or_else(|| Some(text.to_string()));
        }
    }
    if text.bytes().all(|byte| byte.is_ascii_digit()) {
        return named(text).or_else(|| Some(text.to_string()));
    }
    Some(text.to_string())
}

fn apply(field: Field, major: u8, data: &[u8], tags: &mut AudioTags, selected: &mut Selection) {
    match field {
        Field::Title => tags.title = value(data),
        Field::Artist => tags.artist = value(data),
        Field::Album => tags.album = value(data),
        Field::AlbumArtist => tags.album_artist = value(data),
        Field::Track => tags.track = value(data).and_then(|text| number_of(&text)),
        Field::Disc => tags.disc = value(data).and_then(|text| number_of(&text)),
        Field::Year => tags.year = value(data).and_then(|text| year(&text)),
        Field::Genre => tags.genre = value(data).and_then(|text| genre(&text)),
        Field::Comment => tags.comment = comment(data, 3, ""),
        Field::UserComment => selected.comment = comment(data, 0, "comment"),
        Field::Picture => {
            if let Some((kind, art)) = picture(major, data) {
                if tags.cover.is_none() || kind == FRONT_COVER {
                    selected.front = kind == FRONT_COVER;
                    tags.cover = Some(art);
                }
            }
        }
    }
}

fn comment(data: &[u8], skip: usize, expected: &str) -> Option<String> {
    let (&encoding, rest) = data.split_first()?;
    let (description, text) = split(encoding, rest.get(skip..)?);
    if !description.trim().eq_ignore_ascii_case(expected) {
        return None;
    }
    let (text, _) = split(encoding, text);
    let trimmed = text.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_string())
}

fn picture(major: u8, data: &[u8]) -> Option<(u8, CoverArt)> {
    let (&encoding, rest) = data.split_first()?;
    let (mime, rest) = if major == 2 {
        let format = rest.get(..3)?;
        let mime = match format {
            b"JPG" => "image/jpeg".to_string(),
            b"PNG" => "image/png".to_string(),
            other => format!("image/{}", String::from_utf8_lossy(other).to_lowercase()),
        };
        (mime, &rest[3..])
    } else {
        split(0, rest)
    };
    let (&kind, rest) = rest.split_first()?;
    let (_, image) = split(encoding, rest);
    (!image.is_empty()).then(|| {
        (
            kind,
            CoverArt {
                mime,
                data: image.to_vec(),
            },
        )
    })
}

fn id3v1(file: &mut BufReader<File>, start: u64, end: u64) -> Result<Option<Vec<u8>>, CodecError> {
    if end < start + ID3V1_BYTES {
        return Ok(None);
    }
    file.seek(SeekFrom::Start(end - ID3V1_BYTES))?;
    let mut block = vec![0; ID3V1_BYTES as usize];
    file.read_exact(&mut block)?;
    Ok((&block[..3] == b"TAG").then_some(block))
}

fn fill_from_v1(tags: &mut AudioTags, block: &[u8]) {
    tags.title = tags.title.take().or_else(|| text(&block[3..33]));
    tags.artist = tags.artist.take().or_else(|| text(&block[33..63]));
    tags.album = tags.album.take().or_else(|| text(&block[63..93]));
    tags.year = tags
        .year
        .or_else(|| text(&block[93..97]).and_then(|text| year(&text)));
    let comment = &block[97..127];
    let (comment, track) = if comment[28] == 0 && comment[29] != 0 {
        (&comment[..28], Some(u32::from(comment[29])))
    } else {
        (comment, None)
    };
    tags.comment = tags.comment.take().or_else(|| text(comment));
    tags.track = tags.track.or_else(|| {
        track.map(|number| NumberOf {
            number,
            total: None,
        })
    });
    tags.genre = tags.genre.take().or_else(|| {
        GENRES
            .get(usize::from(block[127]))
            .map(|name| (*name).to_string())
    });
}

fn ape_start(file: &mut BufReader<File>, start: u64, end: u64) -> Result<u64, CodecError> {
    if end < start + APE_BYTES {
        return Ok(end);
    }
    file.seek(SeekFrom::Start(end - APE_BYTES))?;
    let mut footer = [0; APE_BYTES as usize];
    file.read_exact(&mut footer)?;
    if &footer[..8] != b"APETAGEX" {
        return Ok(end);
    }
    let size = u64::from(u32::from_le_bytes([
        footer[12], footer[13], footer[14], footer[15],
    ]));
    let flags = u32::from_le_bytes([footer[20], footer[21], footer[22], footer[23]]);
    let header = if flags & 0x8000_0000 != 0 {
        APE_BYTES
    } else {
        0
    };
    Ok(end
        .checked_sub(size + header)
        .filter(|tag_start| *tag_start >= start)
        .unwrap_or(end - APE_BYTES))
}
