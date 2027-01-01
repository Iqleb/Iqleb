use std::io::{self, BufReader, Read, Seek, SeekFrom};

use image::ImageFormat;

const PNG_SIGNATURE: [u8; 8] = *b"\x89PNG\r\n\x1a\n";
const IEND: [u8; 12] = [0, 0, 0, 0, b'I', b'E', b'N', b'D', 0xae, 0x42, 0x60, 0x82];
const MAX_ROW_PADDING: u64 = 3;

pub(crate) fn missing_end(
    reader: &mut (impl Read + Seek),
    format: ImageFormat,
) -> io::Result<Vec<u8>> {
    let length = reader.seek(SeekFrom::End(0))?;
    match format {
        ImageFormat::Png => png_end(reader, length),
        ImageFormat::Bmp => bmp_end(reader, length),
        _ => Ok(Vec::new()),
    }
}

pub(crate) fn completed(bytes: &[u8], format: ImageFormat) -> Option<Vec<u8>> {
    let end = missing_end(&mut io::Cursor::new(bytes), format).ok()?;
    (!end.is_empty()).then(|| [bytes, &end].concat())
}

pub(crate) fn cut_short(path: &str, format: ImageFormat) -> bool {
    std::fs::File::open(path)
        .and_then(|mut file| missing_end(&mut file, format))
        .is_ok_and(|end| !end.is_empty())
}

fn png_end(reader: &mut (impl Read + Seek), length: u64) -> io::Result<Vec<u8>> {
    let mut reader = BufReader::new(reader);
    let mut signature = [0; 8];
    reader.rewind()?;
    if reader.read_exact(&mut signature).is_err() || signature != PNG_SIGNATURE {
        return Ok(Vec::new());
    }
    let (mut at, mut last) = (8, [0; 4]);
    while at + 12 <= length {
        let mut head = [0; 8];
        reader.read_exact(&mut head)?;
        let size = u32::from_be_bytes([head[0], head[1], head[2], head[3]]);
        let next = at + 12 + u64::from(size);
        if next > length {
            break;
        }
        reader.seek_relative(i64::from(size) + 4)?;
        (at, last) = (next, [head[4], head[5], head[6], head[7]]);
    }
    let tail = (length - at) as usize;
    if !matches!(&last, b"IDAT" | b"fdAT") || tail >= IEND.len() {
        return Ok(Vec::new());
    }
    let mut rest = vec![0; tail.min(IEND.len())];
    reader.seek(SeekFrom::Start(at))?;
    reader.read_exact(&mut rest)?;
    Ok(if rest == IEND[..tail] {
        IEND[tail..].to_vec()
    } else {
        Vec::new()
    })
}

fn bmp_end(reader: &mut (impl Read + Seek), length: u64) -> io::Result<Vec<u8>> {
    let mut head = [0; 34];
    reader.rewind()?;
    if reader.read_exact(&mut head).is_err() || head[..2] != *b"BM" {
        return Ok(Vec::new());
    }
    let word = |at: usize| u32::from_le_bytes([head[at], head[at + 1], head[at + 2], head[at + 3]]);
    let (size, compression) = (word(14), word(30));
    if size < 40 || !matches!(compression, 0 | 3) {
        return Ok(Vec::new());
    }
    let width = u64::from(word(18).cast_signed().unsigned_abs());
    let rows = u64::from(word(22).cast_signed().unsigned_abs());
    let bits = u64::from(u16::from_le_bytes([head[28], head[29]]));
    let row = (width * bits).div_ceil(32) * 4;
    let padding = row - (width * bits).div_ceil(8);
    let missing = u64::from(word(10))
        .saturating_add(row.saturating_mul(rows))
        .saturating_sub(length);
    let supplied = if missing <= padding { missing } else { 0 };
    Ok(vec![0; supplied.min(MAX_ROW_PADDING) as usize])
}

#[cfg(test)]
mod tests;
