use std::io::{self, Read, Seek, SeekFrom};

use crate::png_exif::crc32;

const SIGNATURE: &[u8; 8] = b"\x89PNG\r\n\x1a\n";
const MAX_CHUNKS: u32 = 1_000_000;

pub(crate) fn is_damaged<R: Read + Seek>(reader: &mut R) -> io::Result<bool> {
    let mut signature = [0u8; 8];
    if reader.read_exact(&mut signature).is_err() || signature != *SIGNATURE {
        return Ok(false);
    }
    let mut declared = None;
    let mut controls = 0u64;
    for _ in 0..MAX_CHUNKS {
        let mut head = [0u8; 8];
        if reader.read_exact(&mut head).is_err() {
            return Ok(false);
        }
        let length = u32::from_be_bytes([head[0], head[1], head[2], head[3]]);
        match &head[4..] {
            b"acTL" => {
                let mut body = [0u8; 12];
                if length != 8 || reader.read_exact(&mut body).is_err() {
                    return Ok(length != 8);
                }
                let checksum = crc32(&[b"acTL".as_slice(), &body[..8]].concat());
                if body[8..] != checksum.to_be_bytes() {
                    return Ok(true);
                }
                declared = Some(u32::from_be_bytes([body[0], body[1], body[2], body[3]]));
                continue;
            }
            b"fcTL" | b"fdAT" if declared.is_none() => return Ok(true),
            b"fcTL" => controls += 1,
            b"IEND" => return Ok(declared.is_some_and(|frames| u64::from(frames) != controls)),
            _ => {}
        }
        reader.seek(SeekFrom::Current(i64::from(length) + 4))?;
    }
    Ok(false)
}
