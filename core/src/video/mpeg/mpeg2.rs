use super::annexb::{reduce, Picture, PictureBuffer};

const FRAME_RATES: [(u32, u32); 9] = [
    (0, 1),
    (24000, 1001),
    (24, 1),
    (25, 1),
    (30000, 1001),
    (30, 1),
    (50, 1),
    (60000, 1001),
    (60, 1),
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Sequence {
    pub width: u32,
    pub height: u32,
    pub frame_rate: Option<(u32, u32)>,
    pub extension: bool,
    pub primaries: u8,
    pub transfer: u8,
    pub matrix: u8,
}

pub(super) struct PictureInfo {
    pub keyframe: bool,
    pub bidirectional: bool,
    pub temporal_reference: u16,
}

pub(super) struct Mpeg2Splitter {
    held: PictureBuffer,
    field_pending: bool,
    second_field: bool,
    in_picture: bool,
}

impl Mpeg2Splitter {
    pub(super) fn new() -> Self {
        Self {
            held: PictureBuffer::default(),
            field_pending: false,
            second_field: false,
            in_picture: false,
        }
    }

    pub(super) fn buffered(&self) -> usize {
        self.held.buffer.len()
    }

    pub(super) fn end_offset(&self) -> u64 {
        self.held.end_offset()
    }

    pub(super) fn push(&mut self, data: &[u8]) -> Vec<Picture> {
        self.held.buffer.extend_from_slice(data);
        let mut pictures = Vec::new();
        let mut index = self.held.scan;
        let limit = self.held.buffer.len();
        while index + 4 <= limit {
            if !(self.held.buffer[index] == 0
                && self.held.buffer[index + 1] == 0
                && self.held.buffer[index + 2] == 1)
            {
                index += 1;
                continue;
            }
            let code = self.held.buffer[index + 3];
            match code {
                0x01..=0xAF => {
                    self.held.has_slice = true;
                    self.held.candidate = None;
                    if self.held.current.is_none() {
                        self.held.current = Some(index);
                    }
                }
                0xB3 | 0xB8 | 0x00 => {
                    let starts_new = code != 0x00 || !self.field_pending;
                    if self.held.has_slice && starts_new && self.held.candidate.is_none() {
                        self.held.candidate = Some(index);
                    }
                    if code == 0x00 {
                        if self.held.has_slice && starts_new {
                            let cut = self.held.candidate.unwrap_or(index);
                            pictures.push(self.held.cut(cut));
                        }
                        if self.held.current.is_none() {
                            self.held.current = Some(index);
                        }
                        self.in_picture = true;
                        self.second_field = self.field_pending;
                        self.field_pending = false;
                    } else if self.held.current.is_none() {
                        self.held.current = Some(index);
                    }
                }
                0xB5 => {
                    let Some(&extension) = self.held.buffer.get(index + 4) else {
                        break;
                    };
                    if extension >> 4 == 8 && self.in_picture {
                        let Some(&flags) = self.held.buffer.get(index + 6) else {
                            break;
                        };
                        let structure = flags & 3;
                        self.field_pending =
                            !self.second_field && (structure == 1 || structure == 2);
                        self.in_picture = false;
                    }
                }
                _ => {}
            }
            index += 4;
        }
        self.held.scan = index.max(self.held.scan);
        self.held.compact();
        pictures
    }

    pub(super) fn finish(&mut self) -> Option<Picture> {
        let end = self.held.buffer.len();
        let picture =
            (self.held.has_slice && self.held.current.is_some()).then(|| self.held.cut(end));
        self.held.clear();
        self.field_pending = false;
        self.second_field = false;
        self.in_picture = false;
        picture
    }
}

pub(super) fn sequence(data: &[u8]) -> Option<Sequence> {
    let mut index = 0;
    while index + 4 <= data.len() {
        if data[index..index + 4] != [0, 0, 1, 0xB3] {
            index += 1;
            continue;
        }
        let header = data.get(index + 4..index + 12)?;
        let mut width = (u32::from(header[0]) << 4) | u32::from(header[1] >> 4);
        let mut height = (u32::from(header[1] & 0xF) << 8) | u32::from(header[2]);
        let code = usize::from(header[3] & 0xF);
        let base_rate = FRAME_RATES.get(code).copied().filter(|rate| rate.0 != 0);
        let mut rate = base_rate;
        let mut extension = false;
        let (mut primaries, mut transfer, mut matrix) = (2, 2, 2);
        let tail = &data[index + 12..];
        let mut at = 0;
        while at + 4 <= tail.len() {
            if tail[at..at + 3] == [0, 0, 1] {
                match tail[at + 3] {
                    0xB5 => {
                        let ext = &tail[at + 4..];
                        match ext.first().map(|byte| byte >> 4) {
                            Some(1) if ext.len() >= 6 => {
                                extension = true;
                                width |= u32::from((ext[1] & 1) << 1 | ext[2] >> 7) << 12;
                                height |= u32::from((ext[2] >> 5) & 3) << 12;
                                let numerator = u32::from((ext[5] >> 5) & 3);
                                let denominator = u32::from(ext[5] & 0x1F);
                                if let Some((num, den)) = base_rate {
                                    rate = reduce(num * (numerator + 1), den * (denominator + 1));
                                }
                            }
                            Some(2) if ext.len() >= 4 && ext[0] & 1 == 1 => {
                                primaries = ext[1];
                                transfer = ext[2];
                                matrix = ext[3];
                            }
                            _ => {}
                        }
                        at += 4;
                        continue;
                    }
                    0xB8 | 0x00 | 0x01..=0xAF => break,
                    _ => {}
                }
            }
            at += 1;
        }
        return Some(Sequence {
            width,
            height,
            frame_rate: rate,
            extension,
            primaries,
            transfer,
            matrix,
        });
    }
    None
}

pub(super) fn first_picture(data: &[u8]) -> Option<PictureInfo> {
    let mut index = 0;
    while index + 6 <= data.len() {
        if data[index..index + 4] == [0, 0, 1, 0] {
            let reference = (u16::from(data[index + 4]) << 2) | u16::from(data[index + 5] >> 6);
            let kind = (data[index + 5] >> 3) & 7;
            return Some(PictureInfo {
                keyframe: kind == 1,
                bidirectional: kind == 3,
                temporal_reference: reference,
            });
        }
        index += 1;
    }
    None
}
