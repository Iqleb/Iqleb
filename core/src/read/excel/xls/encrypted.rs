use super::{
    directory_entries, named_entry, open_compound, split_entries, u16_at, workbook_chain,
    BufReader, Path, Source, Stream, BOF, WORKBOOK_NAMES,
};
use crate::IqlebError;

const FILEPASS: u16 = 0x002F;
const WRITE_PROTECT: u16 = 0x0086;
const ENCRYPTED_PACKAGE: [&str; 1] = ["EncryptedPackage"];

pub(in super::super) fn is_encrypted(path: &Path) -> Result<bool, IqlebError> {
    Source::scan(path, locked)
}

fn locked(file: &Source, length: u64) -> bool {
    let Some((compound, header)) = open_compound(file, length) else {
        return false;
    };
    let Some(directory) = directory_entries(&compound, &header) else {
        return false;
    };
    let entries = split_entries(&directory);
    if named_entry(&entries, &WORKBOOK_NAMES).is_none() {
        return named_entry(&entries, &ENCRYPTED_PACKAGE).is_some();
    }
    let Some((chain, shift, size)) = workbook_chain(&compound, &header, length) else {
        return false;
    };
    let mut stream = Stream {
        reader: BufReader::with_capacity(1 << 12, file),
        chain: &chain,
        shift,
        size,
        position: 0,
        at: None,
    };
    let mut head = [0u8; 4];
    let mut after_bof = false;
    for _ in 0..3 {
        if stream.read(&mut head).is_none() {
            return false;
        }
        let kind = u16::from_le_bytes([head[0], head[1]]);
        let body = u64::from(u16_at(&head, 2).unwrap_or(0));
        match (after_bof, kind) {
            (true, FILEPASS) => return true,
            (false, kind) if kind & 0xFF == BOF => after_bof = true,
            (true, WRITE_PROTECT) => {}
            _ => return false,
        }
        stream.position += body;
    }
    false
}
