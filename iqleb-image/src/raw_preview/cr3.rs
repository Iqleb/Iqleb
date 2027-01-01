use std::io::{Read, Seek};

use super::found::{self, Candidate, Found, Located, Span};
use super::refusal::{damaged, Refusal};
use super::source::Source;
use super::tiff::Reader;

const CANON_UUID: [u8; 16] = [
    0x85, 0xc0, 0xb6, 0x87, 0x82, 0x0f, 0x11, 0xe0, 0x81, 0x11, 0xf4, 0xce, 0x46, 0x2b, 0x6a, 0x48,
];
const MAX_BOXES: usize = 256;
const MAX_DEPTH: u8 = 6;
const SAMPLE_ENTRY_WIDTH: u64 = 40;

struct Boxes {
    seen: usize,
}

struct Child {
    kind: [u8; 4],
    start: u64,
    end: u64,
}

impl Boxes {
    fn children<R: Read + Seek>(
        &mut self,
        source: &mut Source<R>,
        start: u64,
        end: u64,
    ) -> Result<Vec<Child>, Refusal> {
        let mut children = Vec::new();
        let mut at = start;
        while at + 8 <= end {
            self.seen += 1;
            if self.seen > MAX_BOXES {
                return Err(damaged(format!("it has more than {MAX_BOXES} boxes")));
            }
            let head = source
                .read(at, 16.min(end - at))
                .ok_or_else(|| damaged("a box header runs past the end of the file"))?;
            let size = u32::from_be_bytes([head[0], head[1], head[2], head[3]]);
            let (length, header) = match size {
                0 => (end - at, 8),
                1 => {
                    let wide: [u8; 8] = head
                        .get(8..16)
                        .and_then(|bytes| bytes.try_into().ok())
                        .ok_or_else(|| damaged("a box header runs past the end of the file"))?;
                    (u64::from_be_bytes(wide), 16)
                }
                _ => (u64::from(size), 8),
            };
            if length < header || length > end - at {
                return Err(damaged("a box runs past the end of what holds it"));
            }
            children.push(Child {
                kind: [head[4], head[5], head[6], head[7]],
                start: at + header,
                end: at + length,
            });
            at += length;
        }
        Ok(children)
    }
}

#[derive(Default)]
struct Track {
    size: Option<(u32, u32)>,
    length: Option<u64>,
    offset: Option<u64>,
}

fn track<R: Read + Seek>(
    boxes: &mut Boxes,
    source: &mut Source<R>,
    start: u64,
    end: u64,
    depth: u8,
    out: &mut Track,
) -> Result<(), Refusal> {
    if depth > MAX_DEPTH {
        return Err(damaged("its boxes nest too deeply"));
    }
    for child in boxes.children(source, start, end)? {
        let payload = child.end - child.start;
        match &child.kind {
            b"mdia" | b"minf" | b"stbl" => {
                track(boxes, source, child.start, child.end, depth + 1, out)?
            }
            b"stsd" if payload >= SAMPLE_ENTRY_WIDTH + 4 => {
                if let Some(dims) = source.read(child.start + SAMPLE_ENTRY_WIDTH, 4) {
                    out.size = Some((
                        u32::from(u16::from_be_bytes([dims[0], dims[1]])),
                        u32::from(u16::from_be_bytes([dims[2], dims[3]])),
                    ));
                }
            }
            b"stsz" if payload >= 12 => {
                if let Some(head) = source.read(child.start + 4, (payload - 4).min(12)) {
                    let word = |at: usize| {
                        head.get(at..at + 4).map(|bytes| {
                            u64::from(u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
                        })
                    };
                    if word(4) == Some(1) {
                        out.length = word(0).filter(|size| *size != 0).or(word(8));
                    }
                }
            }
            b"co64" | b"stco" if payload >= 12 => {
                let wide = &child.kind == b"co64";
                let needed = if wide { 12 } else { 8 };
                if let Some(head) = source
                    .read(child.start + 4, needed)
                    .filter(|_| payload >= needed + 4)
                {
                    let count = u32::from_be_bytes([head[0], head[1], head[2], head[3]]);
                    let mut offset = [0u8; 8];
                    let field = &head[4..];
                    offset[8 - field.len()..].copy_from_slice(field);
                    if count == 1 {
                        out.offset = Some(u64::from_be_bytes(offset));
                    }
                }
            }
            _ => {}
        }
    }
    Ok(())
}

pub(super) fn locate<R: Read + Seek>(
    source: &mut Source<R>,
    fallback: &str,
) -> Result<Located, Refusal> {
    let length = source.length();
    let mut boxes = Boxes { seen: 0 };
    let top = boxes.children(source, 0, length)?;
    let brand = top
        .iter()
        .find(|child| &child.kind == b"ftyp")
        .and_then(|child| source.read(child.start, 4));
    if brand.as_deref() != Some(b"crx ") {
        return Err(damaged("it isn't a Canon CR3 file"));
    }
    let moov = top
        .iter()
        .find(|child| &child.kind == b"moov")
        .ok_or_else(|| damaged("it has no movie box"))?;
    let mut found = Found::default();
    let mut sizes = Vec::new();
    for child in boxes.children(source, moov.start, moov.end)? {
        match &child.kind {
            b"uuid" => {
                if source.read(child.start, 16).as_deref() != Some(&CANON_UUID[..]) {
                    continue;
                }
                for meta in boxes.children(source, child.start + 16, child.end)? {
                    match &meta.kind {
                        b"CMT1" => {
                            let (mut reader, first) = Reader::open(source, meta.start, meta.end)?;
                            reader.identity(first, &mut found)?;
                        }
                        b"CMT2" => {
                            let (mut reader, first) = Reader::open(source, meta.start, meta.end)?;
                            found.recorded = reader.recorded_size(first)?;
                        }
                        _ => {}
                    }
                }
            }
            b"trak" => {
                let mut out = Track::default();
                track(&mut boxes, source, child.start, child.end, 0, &mut out)?;
                sizes.extend(out.size.filter(|(width, height)| *width > 0 && *height > 0));
                if let Some((offset, length)) = out.offset.zip(out.length).filter(|s| s.1 > 0) {
                    let span = Span { offset, length };
                    if offset.saturating_add(length) > source.length() {
                        return Err(damaged("a preview runs past the end of the file"));
                    }
                    if let Some((size, components)) = found::jpeg_frame(source, span) {
                        found.candidates.push(Candidate {
                            span,
                            size,
                            components,
                        });
                    }
                }
            }
            _ => {}
        }
    }
    found.sensors = sizes;
    let model = found.name(fallback);
    found::finish(found, model)
}
