use super::codecs::{chunk_bodies, decompress, varint};
use super::ranges::{push, ValueRange};

const VALUES: &str =
    "stored column cells, null masks, lengths or dictionary text in a stream body with no checksum";
const NAMES: &str = "column name text in the file footer with no checksum";

enum Field<'a> {
    Number(usize),
    Bytes(&'a [u8]),
}

fn fields(message: &[u8]) -> Option<Vec<(usize, Field<'_>)>> {
    let mut found = Vec::new();
    let mut at = 0;
    while at < message.len() {
        let key = varint(message, &mut at)?;
        match key & 7 {
            0 => found.push((key >> 3, Field::Number(varint(message, &mut at)?))),
            1 => at += 8,
            2 => {
                let length = varint(message, &mut at)?;
                found.push((key >> 3, Field::Bytes(message.get(at..at + length)?)));
                at += length;
            }
            5 => at += 4,
            _ => return None,
        }
    }
    Some(found)
}

fn number(message: &[u8], wanted: usize) -> Option<usize> {
    fields(message)?
        .into_iter()
        .find_map(|(id, field)| match field {
            Field::Number(value) if id == wanted => Some(value),
            _ => None,
        })
}

fn messages(message: &[u8], wanted: usize) -> Option<Vec<&[u8]>> {
    Some(
        fields(message)?
            .into_iter()
            .filter_map(|(id, field)| match field {
                Field::Bytes(body) if id == wanted => Some(body),
                _ => None,
            })
            .collect(),
    )
}

pub(super) fn orc(bytes: &[u8], found: &mut Vec<ValueRange>) -> Option<()> {
    let total = bytes.len();
    let postscript_length = usize::from(*bytes.last()?);
    let postscript_start = total.checked_sub(1 + postscript_length)?;
    let postscript = bytes.get(postscript_start..total - 1)?;
    let footer_length = number(postscript, 1)?;
    let compression = number(postscript, 2).unwrap_or(0);
    let footer_start = postscript_start.checked_sub(footer_length)?;
    let decoded = decompress(compression, bytes, footer_start, postscript_start)?;
    let footer = &decoded.bytes[..];
    for field_type in messages(footer, 4)? {
        for name in messages(field_type, 3)? {
            let at = name.as_ptr() as usize - footer.as_ptr() as usize;
            if let Some(file_at) = decoded.file_range(at, name.len()) {
                push(found, file_at, name.len(), total, NAMES);
            }
        }
    }
    for stripe in messages(footer, 3)? {
        let offset = number(stripe, 1).unwrap_or(0);
        let index = number(stripe, 2).unwrap_or(0);
        let data = number(stripe, 3).unwrap_or(0);
        let stripe_footer_length = number(stripe, 4).unwrap_or(0);
        let footer_at = offset + index + data;
        let stripe_footer = &decompress(
            compression,
            bytes,
            footer_at,
            footer_at + stripe_footer_length,
        )?
        .bytes;
        let mut at = offset;
        for stream in messages(stripe_footer, 1)? {
            let length = number(stream, 3).unwrap_or(0);
            if matches!(number(stream, 1).unwrap_or(0), 0..=3 | 5) {
                if compression == 0 {
                    push(found, at, length, total, VALUES);
                } else {
                    for (from, to, _) in chunk_bodies(bytes, at, (at + length).min(total))? {
                        push(found, from, to - from, total, VALUES);
                    }
                }
            }
            at += length;
        }
    }
    Some(())
}
