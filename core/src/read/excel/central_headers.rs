use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

use crate::shared_archive::SharedFile;

const CENTRAL_SIGNATURE: &[u8] = b"PK\x01\x02";
const LOCAL_SIGNATURE: &[u8] = b"PK\x03\x04";
const ENCRYPTED: u16 = 1;

fn flags_and_method(
    file: &mut SharedFile,
    at: u64,
    signature: &[u8],
    flags: usize,
) -> Option<(u16, u16)> {
    let mut bytes = [0u8; 12];
    file.seek(SeekFrom::Start(at)).ok()?;
    file.read_exact(&mut bytes).ok()?;
    let field = |at: usize| u16::from_le_bytes([bytes[at], bytes[at + 1]]);
    bytes
        .starts_with(signature)
        .then(|| (field(flags) & ENCRYPTED, field(flags + 2)))
}

pub(super) fn disagree_with_local_headers(path: &Path) -> bool {
    let Ok(archive) = crate::shared_archive::open(path) else {
        return false;
    };
    let mut file = archive.clone().into_inner();
    (0..archive.len()).any(|index| {
        archive.by_index_data(index).is_ok_and(|entry| {
            let central = flags_and_method(
                &mut file,
                entry.central_header_start(),
                CENTRAL_SIGNATURE,
                8,
            );
            let local = flags_and_method(&mut file, entry.header_start(), LOCAL_SIGNATURE, 6);
            matches!((central, local), (Some(central), Some(local)) if central != local)
        })
    })
}
