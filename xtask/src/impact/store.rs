use std::io::{Read, Write};
use std::path::Path;

use super::map::TestMap;

const FILE: &str = "xtask/test-map.zst";
const LEVEL: i32 = 19;
const WINDOW_LOG: u32 = 27;
const MAX_BYTES: usize = if cfg!(test) { 1 << 16 } else { 8 << 20 };

pub(crate) fn save(root: &Path, map: &TestMap) -> Result<(), String> {
    let mut packed = std::fs::read(root.join(FILE)).unwrap_or_default();
    let earlier = unpack(&packed).unwrap_or_default();
    if earlier.is_empty() || packed.len() > MAX_BYTES {
        packed.clear();
    }
    let prefix: &[u8] = if packed.is_empty() { &[] } else { &earlier };
    append(&mut packed, map.encode().as_bytes(), prefix)
        .map_err(|error| format!("could not pack the test map: {error}"))?;
    std::fs::write(root.join(FILE), packed)
        .map_err(|error| format!("could not write {FILE}: {error}"))
}

fn append(packed: &mut Vec<u8>, text: &[u8], prefix: &[u8]) -> std::io::Result<()> {
    let mut encoder = zstd::Encoder::with_ref_prefix(packed, LEVEL, prefix)?;
    encoder.window_log(WINDOW_LOG)?;
    encoder.long_distance_matching(true)?;
    encoder.include_checksum(true)?;
    encoder.write_all(text)?;
    encoder.finish().map(drop)
}

fn unpack(mut packed: &[u8]) -> std::io::Result<Vec<u8>> {
    let mut text = Vec::new();
    while !packed.is_empty() {
        let mut next = Vec::new();
        let mut decoder = zstd::Decoder::with_ref_prefix(packed, &text)?.single_frame();
        decoder.read_to_end(&mut next)?;
        packed = decoder.finish();
        text = next;
    }
    Ok(text)
}

pub(crate) fn load(root: &Path) -> Result<TestMap, String> {
    let packed = std::fs::read(root.join(FILE))
        .map_err(|error| format!("could not read {FILE}: {error}"))?;
    let text = unpack(&packed).map_err(|error| format!("could not unpack {FILE}: {error}"))?;
    TestMap::decode(&String::from_utf8_lossy(&text))
}
