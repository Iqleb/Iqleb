use std::collections::HashSet;

pub(super) fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFF_u32;
    for &byte in data {
        crc ^= u32::from(byte) << 24;
        for _ in 0..8 {
            crc = if crc & 0x8000_0000 != 0 {
                (crc << 1) ^ 0x04C1_1DB7
            } else {
                crc << 1
            };
        }
    }
    crc
}

#[derive(Default)]
pub(super) struct Sections {
    buffer: Vec<u8>,
    active: bool,
}

pub(super) enum Section {
    Complete(Vec<u8>),
    Damaged,
}

impl Sections {
    #[cfg(test)]
    pub(super) fn buffered(&self) -> usize {
        self.buffer.len()
    }

    pub(super) fn push(&mut self, unit_start: bool, payload: &[u8]) -> Vec<Section> {
        let mut found = Vec::new();
        let mut data = payload;
        if unit_start {
            let Some((&pointer, rest)) = data.split_first() else {
                return found;
            };
            let pointer = usize::from(pointer);
            if self.active && pointer <= rest.len() {
                self.buffer.extend_from_slice(&rest[..pointer]);
                self.finish(&mut found);
            }
            self.buffer.clear();
            self.active = true;
            data = rest.get(pointer..).unwrap_or(&[]);
        } else if !self.active {
            return found;
        }
        self.buffer.extend_from_slice(data);
        self.finish(&mut found);
        found
    }

    fn finish(&mut self, found: &mut Vec<Section>) {
        loop {
            if self.buffer.first() == Some(&0xFF) {
                self.buffer.clear();
                self.active = false;
                return;
            }
            if self.buffer.len() < 3 {
                return;
            }
            let length = (usize::from(self.buffer[1] & 0x0F) << 8) | usize::from(self.buffer[2]);
            let total = 3 + length;
            if self.buffer.len() < total {
                return;
            }
            let section: Vec<u8> = self.buffer.drain(..total).collect();
            if section.len() >= 4 && crc32(&section) == 0 {
                found.push(Section::Complete(section));
            } else {
                found.push(Section::Damaged);
            }
        }
    }
}

pub(super) fn parse_pat(section: &[u8]) -> Vec<(u16, u16)> {
    if section.first() != Some(&0) || section.len() < 12 {
        return Vec::new();
    }
    section[8..section.len() - 4]
        .as_chunks::<4>()
        .0
        .iter()
        .map(|entry| {
            (
                u16::from_be_bytes([entry[0], entry[1]]),
                u16::from_be_bytes([entry[2], entry[3]]) & 0x1FFF,
            )
        })
        .collect()
}

pub(super) struct PmtStream {
    pub stream_type: u8,
    pub pid: u16,
    pub descriptors: Vec<(u8, Vec<u8>)>,
}

pub(super) struct Pmt {
    pub program: u16,
    pub streams: Vec<PmtStream>,
}

#[derive(Default)]
pub(super) struct HeldMaps {
    programs: HashSet<u16>,
    pub maps: Vec<Pmt>,
    streams: usize,
}

impl HeldMaps {
    pub(super) fn keep(&mut self, mut pmt: Pmt, max_streams: usize) {
        if !self.programs.insert(pmt.program) {
            return;
        }
        pmt.streams.truncate(max_streams - self.streams);
        self.streams += pmt.streams.len();
        if !pmt.streams.is_empty() {
            self.maps.push(pmt);
        }
    }
}

fn descriptors(mut data: &[u8]) -> Vec<(u8, Vec<u8>)> {
    let mut found = Vec::new();
    while data.len() >= 2 {
        let length = usize::from(data[1]);
        let Some(body) = data.get(2..2 + length) else {
            break;
        };
        found.push((data[0], body.to_vec()));
        data = &data[2 + length..];
    }
    found
}

pub(super) fn parse_pmt(section: &[u8]) -> Option<Pmt> {
    if section.first() != Some(&2) || section.len() < 16 {
        return None;
    }
    let program = u16::from_be_bytes([section[3], section[4]]);
    let info_length = usize::from(u16::from_be_bytes([section[10], section[11]]) & 0x0FFF);
    let mut at = 12 + info_length;
    let end = section.len() - 4;
    let mut streams = Vec::new();
    while at + 5 <= end {
        let stream_type = section[at];
        let pid = u16::from_be_bytes([section[at + 1], section[at + 2]]) & 0x1FFF;
        let length = usize::from(u16::from_be_bytes([section[at + 3], section[at + 4]]) & 0x0FFF);
        let body = section.get(at + 5..(at + 5 + length).min(end))?;
        streams.push(PmtStream {
            stream_type,
            pid,
            descriptors: descriptors(body),
        });
        at += 5 + length;
    }
    Some(Pmt { program, streams })
}
