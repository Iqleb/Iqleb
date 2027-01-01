use std::fs::File;
use std::io::{self, BufReader, Read, Seek, SeekFrom};
use std::path::Path;

const SIGNATURE: [u8; 8] = *b"\x89PNG\r\n\x1a\n";
const MAX_CHUNKS: u32 = 4096;
const SRGB_GAMMA: i64 = 45455;
const SRGB_CHROMATICITIES: [i64; 8] = [31270, 32900, 64000, 33000, 30000, 60000, 15000, 6000];
const TOLERANCE: i64 = 1000;

pub fn png_colour_tag_changes_reading(path: &Path) -> bool {
    File::open(path)
        .and_then(|file| scan(&mut BufReader::new(file)))
        .unwrap_or(false)
}

fn scan<R: Read + Seek>(inner: &mut R) -> io::Result<bool> {
    let mut signature = [0u8; 8];
    inner.read_exact(&mut signature)?;
    if signature != SIGNATURE {
        return Ok(false);
    }
    for _ in 0..MAX_CHUNKS {
        let mut head = [0u8; 8];
        inner.read_exact(&mut head)?;
        let length = u32::from_be_bytes([head[0], head[1], head[2], head[3]]);
        let kind = [head[4], head[5], head[6], head[7]];
        match &kind {
            b"IDAT" | b"IEND" => return Ok(false),
            b"cICP" => return Ok(true),
            b"gAMA" | b"cHRM" => {
                let mut data = vec![0u8; length.min(32) as usize];
                inner.read_exact(&mut data)?;
                inner.seek(SeekFrom::Current(i64::from(length) - data.len() as i64 + 4))?;
                if differs(&kind, &data) {
                    return Ok(true);
                }
                continue;
            }
            _ => {}
        }
        inner.seek(SeekFrom::Current(i64::from(length) + 4))?;
    }
    Ok(false)
}

fn differs(kind: &[u8; 4], data: &[u8]) -> bool {
    let values: Vec<i64> = data
        .as_chunks::<4>()
        .0
        .iter()
        .map(|word| i64::from(u32::from_be_bytes([word[0], word[1], word[2], word[3]])))
        .collect();
    let expected: &[i64] = if kind == b"gAMA" {
        &[SRGB_GAMMA]
    } else {
        &SRGB_CHROMATICITIES
    };
    values.len() == expected.len()
        && values
            .iter()
            .zip(expected)
            .any(|(got, want)| (got - want).abs() > TOLERANCE)
}
