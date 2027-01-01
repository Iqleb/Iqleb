use std::fs::File;
use std::io::{BufReader, Read};
use std::path::Path;

const HEAD_BYTES: u64 = 4096;
const LONGEST_NAME: usize = 32;

pub(crate) fn is_geojson(path: &Path) -> bool {
    File::open(path).is_ok_and(|file| has_feature_type(file) == Some(true))
}

fn has_feature_type(file: File) -> Option<bool> {
    let mut head = BufReader::new(file).take(HEAD_BYTES);
    let mut next = |unbounded: bool| {
        if unbounded {
            head.set_limit(u64::MAX);
        }
        head.by_ref().bytes().next()?.ok()
    };
    let mut depth = 0_usize;
    let mut text = Vec::new();
    let mut key = Vec::new();
    loop {
        let byte = next(key == b"features")?;
        match byte {
            b'"' => {
                text = string(|| next(false))?;
                if depth == 1 && key == b"type" {
                    return Some(text == b"Feature" || text == b"FeatureCollection");
                }
            }
            b':' if depth == 1 => key = std::mem::take(&mut text),
            b',' if depth == 1 => key.clear(),
            b'{' | b'[' => depth += 1,
            b'}' | b']' => depth = depth.checked_sub(1)?,
            _ => {}
        }
        if depth == 0 && !(byte.is_ascii_whitespace() || b"\xEF\xBB\xBF".contains(&byte)) {
            return None;
        }
    }
}

fn string(mut next: impl FnMut() -> Option<u8>) -> Option<Vec<u8>> {
    let mut text = Vec::new();
    loop {
        let byte = next()?;
        if byte == b'"' {
            return Some(text);
        }
        if byte == b'\\' {
            next()?;
        }
        if text.len() < LONGEST_NAME {
            text.push(byte);
        }
    }
}
