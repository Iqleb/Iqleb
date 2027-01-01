use std::fs::File;
use std::io::{BufReader, Read, Seek, SeekFrom};
use std::path::Path;

use super::frame::Header;
use super::id3::{syncsafe, ID3V1_BYTES};

pub(crate) fn only_frames_and_tags(path: &Path) -> std::io::Result<bool> {
    let mut file = BufReader::new(File::open(path)?);
    let end = file.get_ref().metadata()?.len();
    let mut start = [0; 10];
    if end < 10 {
        return Ok(false);
    }
    file.read_exact(&mut start)?;
    let mut at = 0;
    if start.starts_with(b"ID3") {
        at = 10 + syncsafe(&start[6..]) + u64::from(start[5] & 0x10 != 0) * 10;
    }
    file.seek(SeekFrom::Start(at))?;
    let mut first: Option<Header> = None;
    while at + 4 <= end {
        let mut word = [0; 4];
        file.read_exact(&mut word)?;
        if word.starts_with(b"TAG") {
            return Ok(first.is_some() && end - at == ID3V1_BYTES);
        }
        let Some(header) = Header::parse(u32::from_be_bytes(word)).filter(Header::decodable) else {
            return Ok(false);
        };
        if !first.get_or_insert(header).matches(&header) {
            return Ok(false);
        }
        at += header.len() as u64;
        file.seek_relative(header.len() as i64 - 4)?;
    }
    Ok(first.is_some() && at == end)
}
