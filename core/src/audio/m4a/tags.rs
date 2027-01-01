use super::super::bytes::Bytes;
use super::super::error::CodecError;
use super::super::metadata::{AudioTags, CoverArt, NumberOf};
use super::super::mp3::numbered_genre;
use super::super::tag_text::year;
use super::boxes::{child, children, full_box, path};

const JPEG: u32 = 13;
const PNG: u32 = 14;
const BMP: u32 = 27;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Gapless {
    pub priming: u64,
    pub length: u64,
}

fn values(item: &[u8]) -> Result<Vec<(u32, &[u8])>, CodecError> {
    let mut found = Vec::new();
    for (kind, body) in children(item)? {
        if &kind == b"data" {
            let mut fields = Bytes::new(body);
            let class = fields.u32_be()? & 0x00FF_FFFF;
            fields.u32_be()?;
            found.push((class, fields.take(fields.left())?));
        }
    }
    Ok(found)
}

fn text(item: &[u8]) -> Result<Option<String>, CodecError> {
    Ok(values(item)?.into_iter().find_map(|(_, value)| {
        let text = String::from_utf8_lossy(value).trim().to_string();
        (!text.is_empty()).then_some(text)
    }))
}

fn number_of(item: &[u8]) -> Result<Option<NumberOf>, CodecError> {
    Ok(values(item)?.into_iter().find_map(|(_, value)| {
        let mut fields = Bytes::new(value);
        fields.u16_be().ok()?;
        let number = u32::from(fields.u16_be().ok()?);
        let total = fields
            .u16_be()
            .ok()
            .map(u32::from)
            .filter(|total| *total > 0);
        (number > 0).then_some(NumberOf { number, total })
    }))
}

fn numbered(item: &[u8]) -> Result<Option<String>, CodecError> {
    Ok(values(item)?.into_iter().find_map(|(_, value)| {
        let number = usize::from(Bytes::new(value).u16_be().ok()?);
        numbered_genre(number.checked_sub(1)?).map(str::to_owned)
    }))
}

fn cover(item: &[u8]) -> Result<Option<CoverArt>, CodecError> {
    Ok(values(item)?.into_iter().find_map(|(class, data)| {
        let mime = match class {
            JPEG => "image/jpeg",
            PNG => "image/png",
            BMP => "image/bmp",
            _ => return None,
        };
        Some(CoverArt {
            mime: mime.to_string(),
            data: data.to_vec(),
        })
    }))
}

fn gapless(item: &[u8]) -> Result<Option<Gapless>, CodecError> {
    let name = child(item, b"name")?.and_then(|body| body.get(4..));
    if name != Some(b"iTunSMPB".as_slice()) {
        return Ok(None);
    }
    let Some(text) = text(item)? else {
        return Ok(None);
    };
    let fields: Vec<_> = text
        .split_ascii_whitespace()
        .map(|field| u64::from_str_radix(field, 16).ok())
        .collect();
    Ok(match fields.as_slice() {
        [_, Some(priming), _, Some(length), ..] if *length > 0 => Some(Gapless {
            priming: *priming,
            length: *length,
        }),
        _ => None,
    })
}

fn item_list(moov: &[u8]) -> Result<Option<&[u8]>, CodecError> {
    let Some(meta) = path(moov, &[b"udta", b"meta"])? else {
        return Ok(None);
    };
    let meta = if meta.get(4..8) == Some(b"hdlr".as_slice()) {
        meta
    } else {
        full_box(meta)?.1
    };
    child(meta, b"ilst")
}

fn apply(
    tags: &mut AudioTags,
    smpb: &mut Option<Gapless>,
    number: &mut Option<String>,
    kind: &[u8; 4],
    item: &[u8],
) -> Result<(), CodecError> {
    match kind {
        b"\xA9nam" => tags.title = tags.title.take().or(text(item)?),
        b"\xA9ART" => tags.artist = tags.artist.take().or(text(item)?),
        b"\xA9alb" => tags.album = tags.album.take().or(text(item)?),
        b"aART" => tags.album_artist = tags.album_artist.take().or(text(item)?),
        b"\xA9gen" => tags.genre = tags.genre.take().or(text(item)?),
        b"gnre" => *number = number.take().or(numbered(item)?),
        b"\xA9cmt" => tags.comment = tags.comment.take().or(text(item)?),
        b"\xA9day" => tags.year = tags.year.or(text(item)?.as_deref().and_then(year)),
        b"trkn" => tags.track = tags.track.or(number_of(item)?),
        b"disk" => tags.disc = tags.disc.or(number_of(item)?),
        b"covr" => tags.cover = tags.cover.take().or(cover(item)?),
        b"----" => *smpb = smpb.or(gapless(item)?),
        _ => {}
    }
    Ok(())
}

pub(super) fn read_tags(moov: &[u8]) -> Result<(AudioTags, Option<Gapless>), CodecError> {
    let mut tags = AudioTags::default();
    let mut smpb = None;
    let Some(list) = item_list(moov)? else {
        return Ok((tags, smpb));
    };
    let mut number = None;
    for (kind, item) in children(list)? {
        let _ = apply(&mut tags, &mut smpb, &mut number, &kind, item);
    }
    tags.genre = tags.genre.or(number);
    Ok((tags, smpb))
}
