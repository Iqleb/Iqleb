use std::fs::File;
use std::io::{Read, Seek, SeekFrom};

use super::le32;
use super::record::{damaged, long_timestamp, timestamp, SECTOR};
use crate::archive::entry::Timestamp;
use crate::archive::error::ReadError;
use crate::archive::stream_failure;
use crate::document_security::expansion_ceiling;

const MAX_SYSTEM_USE_BYTES: usize = 64 * 1024;
const MAX_AREA_BYTES: u64 = 64 * 1024;
const MAX_CONTINUATIONS: usize = 16;
const MAX_TARGET_BYTES: usize = 4096;

#[derive(Default)]
pub(super) struct RockRidge {
    pub(super) name: Option<Vec<u8>>,
    pub(super) mode: Option<u32>,
    pub(super) uid_gid: Option<(u32, u32)>,
    pub(super) target: Option<Vec<u8>>,
    pub(super) modified: Option<Timestamp>,
    pub(super) child_link: Option<u32>,
    pub(super) relocated: bool,
    pub(super) zisofs: Option<Vec<u8>>,
    pub(super) announced: bool,
}

pub(super) fn has_susp(system_use: &[u8]) -> bool {
    system_use.len() >= 7 && &system_use[..2] == b"SP" && system_use[4..6] == [0xbe, 0xef]
}

pub(super) fn skip_bytes(system_use: &[u8]) -> usize {
    usize::from(system_use.get(6).copied().unwrap_or(0))
}

pub(super) fn parse(
    system_use: &[u8],
    file: &mut File,
    image_len: u64,
    continued: &mut u64,
) -> Result<RockRidge, ReadError> {
    let mut info = RockRidge::default();
    let mut buffer = system_use.to_vec();
    let mut total = buffer.len();
    let mut continuations = 0;
    let mut target = Vec::new();
    let mut separate = false;
    let mut continuing = false;
    let mut name = Vec::new();
    let mut named = false;
    loop {
        let mut next: Option<(u64, usize)> = None;
        let mut at = 0;
        while at + 4 <= buffer.len() {
            let length = usize::from(buffer[at + 2]);
            if length < 4 || at + length > buffer.len() {
                break;
            }
            let entry = &buffer[at..at + length];
            info.announced |= match &entry[..2] {
                b"PX" | b"NM" | b"RR" => true,
                b"ER" => [&b"RRIP"[..], b"IEEE"]
                    .iter()
                    .any(|id| entry.get(8..12) == Some(*id)),
                _ => false,
            };
            match &entry[..2] {
                b"CE" if length >= 28 => {
                    next = Some((
                        u64::from(le32(entry, 4)) * SECTOR + u64::from(le32(entry, 12)),
                        le32(entry, 20) as usize,
                    ));
                }
                b"PX" if length >= 36 => {
                    info.mode = Some(le32(entry, 4));
                    info.uid_gid = Some((le32(entry, 20), le32(entry, 28)));
                }
                b"NM" if length >= 5 => {
                    if entry[4] & 0x06 == 0 {
                        name.extend_from_slice(&entry[5..]);
                        named = true;
                    }
                }
                b"CL" if length >= 12 => info.child_link = Some(le32(entry, 4)),
                b"RE" => info.relocated = true,
                b"ZF" => info.zisofs = Some(entry.to_vec()),
                b"TF" if length >= 5 => {
                    let flags = entry[4];
                    let long = flags & 0x80 != 0;
                    let size = if long { 17 } else { 7 };
                    let mut slot = 5;
                    for bit in 0..7 {
                        if flags & (1 << bit) == 0 {
                            continue;
                        }
                        let Some(stamp) = entry.get(slot..slot + size) else {
                            break;
                        };
                        if bit == 1 {
                            info.modified = if long {
                                long_timestamp(stamp)
                            } else {
                                timestamp(stamp)
                            };
                        }
                        slot += size;
                    }
                }
                b"SL" if length >= 5 => {
                    info.target.get_or_insert_with(Vec::new);
                    let mut part = 5;
                    while part + 2 <= length {
                        let flags = entry[part];
                        let size = usize::from(entry[part + 1]);
                        let Some(content) = entry.get(part + 2..part + 2 + size) else {
                            return Err(damaged("a symbolic link component runs past its entry"));
                        };
                        if separate && !continuing {
                            target.push(b'/');
                        }
                        match flags & 0x0e {
                            0x02 => target.push(b'.'),
                            0x04 => target.extend_from_slice(b".."),
                            0x08 => target.push(b'/'),
                            _ => target.extend_from_slice(content),
                        }
                        separate = flags & 0x08 == 0;
                        continuing = flags & 0x01 != 0;
                        part += 2 + size;
                        if target.len() > MAX_TARGET_BYTES {
                            return Err(damaged(
                                "a symbolic link target is longer than 4,096 bytes",
                            ));
                        }
                    }
                }
                _ => {}
            }
            at += length;
        }
        let Some((position, length)) = next else {
            break;
        };
        continuations += 1;
        total = total.saturating_add(length);
        if continuations > MAX_CONTINUATIONS
            || total > MAX_SYSTEM_USE_BYTES
            || position.saturating_add(length as u64) > image_len
        {
            return Err(damaged("a system use continuation area is out of bounds"));
        }
        *continued = continued.saturating_add(length as u64);
        if *continued > expansion_ceiling(image_len, u64::MAX) {
            return Err(damaged("it asks for far more reading than its size allows"));
        }
        buffer.clear();
        file.seek(SeekFrom::Start(position))?;
        (&mut *file)
            .take(MAX_AREA_BYTES.min(length as u64))
            .read_to_end(&mut buffer)
            .map_err(stream_failure)?;
        if buffer.len() != length {
            return Err(damaged("a system use continuation area is cut short"));
        }
    }
    if named {
        info.name = Some(name);
    }
    if info.target.is_some() {
        info.target = Some(target);
    }
    Ok(info)
}
