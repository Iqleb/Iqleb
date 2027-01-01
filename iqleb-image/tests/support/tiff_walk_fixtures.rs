#[derive(Clone, Copy)]
pub(crate) struct Entry {
    tag: u16,
    kind: u16,
    count: u32,
    value: u32,
}

pub(crate) fn entry(tag: u16, kind: u16, count: u32, value: u32) -> Entry {
    Entry {
        tag,
        kind,
        count,
        value,
    }
}

pub(crate) fn long(tag: u16, value: u32) -> Entry {
    entry(tag, 4, 1, value)
}

pub(crate) fn pages(count: usize, blob: &[u8], extra: impl Fn(u32) -> Vec<Entry>) -> Vec<u8> {
    let blob_at = 8u32;
    let mut bytes = b"II*\0\0\0\0\0".to_vec();
    bytes.extend(blob);
    bytes.resize(bytes.len().next_multiple_of(2), 0);
    let first = bytes.len() as u32;
    bytes[4..8].copy_from_slice(&first.to_le_bytes());
    for page in 0..count {
        let mut entries = extra(blob_at);
        for default in [long(258, 8), long(262, 1)] {
            if entries.iter().all(|entry| entry.tag != default.tag) {
                entries.push(default);
            }
        }
        entries.sort_by_key(|entry| entry.tag);
        let next = bytes.len() + 2 + 12 * entries.len() + 4;
        bytes.extend((entries.len() as u16).to_le_bytes());
        for entry in &entries {
            bytes.extend(entry.tag.to_le_bytes());
            bytes.extend(entry.kind.to_le_bytes());
            bytes.extend(entry.count.to_le_bytes());
            bytes.extend(entry.value.to_le_bytes());
        }
        let next = if page + 1 == count { 0 } else { next as u32 };
        bytes.extend(next.to_le_bytes());
    }
    bytes
}

pub(crate) fn strip(side: u32, at: u32, length: usize, compression: u32, kind: u16) -> Vec<Entry> {
    vec![
        long(256, side),
        long(257, side),
        long(259, compression),
        entry(273, kind, 1, at),
        long(278, side),
        entry(279, kind, 1, length as u32),
    ]
}

pub(crate) const HEAVY_PAGES: usize = 16;

pub(crate) fn heavy_tiff() -> Vec<u8> {
    let length = 1u32 << 20;
    pages(HEAVY_PAGES, &vec![7; length as usize], |at| {
        let mut entries = strip(1, at, 1, 1, 4);
        entries.push(entry(34675, 7, length, at));
        entries
    })
}
