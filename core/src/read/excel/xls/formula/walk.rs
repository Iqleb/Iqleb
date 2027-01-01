use super::super::{is_early, u16_at, Stream, BIFF5, BIFF8};

pub(super) const SKIPPED: u16 = 0xFFFF;

pub(super) struct Header {
    pub start: u64,
    pub kind: u16,
    pub length: usize,
    pub data: u64,
}

impl Header {
    pub fn end(&self) -> u64 {
        self.data + self.length as u64
    }
}

pub(super) fn header(stream: &mut Stream<'_>) -> Option<Header> {
    let start = stream.position;
    let mut bytes = [0; 4];
    stream.read(&mut bytes)?;
    Some(Header {
        start,
        kind: u16_at(&bytes, 0)?,
        length: usize::from(u16_at(&bytes, 2)?),
        data: stream.position,
    })
}

pub(super) fn body(stream: &mut Stream<'_>, record: &Header) -> Option<Vec<u8>> {
    stream.position = record.data;
    let mut body = Vec::new();
    let mut chunk = [0; 64];
    let mut left = record.length;
    while left > 0 {
        let take = left.min(chunk.len());
        stream.read(&mut chunk[..take])?;
        body.extend_from_slice(&chunk[..take]);
        left -= take;
    }
    Some(body)
}

pub(super) fn put(
    stream: &Stream<'_>,
    edits: &mut Vec<(u64, u8)>,
    at: u64,
    bytes: &[u8],
) -> Option<()> {
    for (index, byte) in bytes.iter().enumerate() {
        edits.push((stream.file_offset(at + index as u64)?, *byte));
    }
    Some(())
}

pub(super) const SUBSTREAM_BOF: u16 = 0x0809;

pub(super) fn biff8_after(version: u16, body: &[u8]) -> bool {
    match version {
        0x0200 | 0x0002 | 0x0007 | 0x0300 | 0x0400 | BIFF5 => false,
        0 => u16_at(body, 2) != Some(0x1000),
        _ => true,
    }
}

pub(super) struct Opening {
    pub biff8: bool,
    pub alternate_ids: bool,
    pub names_read: bool,
}

pub(super) fn opening(stream: &mut Stream<'_>, record: &Header) -> Option<Opening> {
    let mut head = [0u8; 4];
    let take = record.length.min(head.len());
    stream.position = record.data;
    stream.read(&mut head[..take])?;
    let version = u16_at(&head, 0)?;
    Some(Opening {
        biff8: record.kind != SUBSTREAM_BOF || biff8_after(version, &head[..take]),
        alternate_ids: matches!(version, BIFF5 | BIFF8) || is_early(record.kind, version),
        names_read: record.kind == SUBSTREAM_BOF && matches!(version, BIFF5 | BIFF8),
    })
}
