use std::collections::HashMap;

use calamine::{Data, Range};

use super::guard::walk;
use super::index::Index;
use super::{is_formula, u16_at, Path, Stream, CONTINUE};
use crate::IqlebError;

const STRING: u16 = 0x0207;
const LABELS: [u16; 2] = [0x0204, 0x00D6];
const LABEL_HEAD: usize = 6;
const STRING_HEAD: usize = 5;
const LONGEST_RECORDS: usize = 1 << 18;
const MAX_RECORD_BYTES: usize = u16::MAX as usize;

struct Pending {
    position: (u32, u32),
    characters: usize,
    segments: Vec<Vec<u8>>,
    bytes: usize,
    marked: bool,
}

struct Collector {
    strings: HashMap<(u32, u32), String>,
    retained: u64,
    budget: u64,
    position: (u32, u32),
    pending: Option<Pending>,
}

fn starts_marked(head: &[u8]) -> bool {
    head.get(2).is_some_and(|flags| flags & 1 != 0)
        && matches!(u16_at(head, 3), Some(0xFEFF | 0xFFFE))
}

fn decode(characters: usize, segments: &[Vec<u8>]) -> Option<String> {
    let mut units: Vec<u16> = Vec::with_capacity(characters.min(MAX_RECORD_BYTES));
    for (index, data) in segments.iter().enumerate() {
        let flag = if index == 0 { 2 } else { 0 };
        let body = data.get(flag + 1..)?;
        if *data.get(flag)? & 1 == 0 {
            units.extend(body.iter().map(|byte| u16::from(*byte)));
        } else if body.len() % 2 == 0 {
            units.extend(
                body.as_chunks::<2>()
                    .0
                    .iter()
                    .filter_map(|pair| u16_at(pair, 0)),
            );
        } else {
            return None;
        }
    }
    (units.len() >= characters).then(|| String::from_utf16_lossy(&units[..characters]))
}

impl Collector {
    fn flush(&mut self) {
        let Some(pending) = self
            .pending
            .take()
            .filter(|p| p.segments.len() > 1 || p.marked)
        else {
            return;
        };
        if let Some(text) = decode(pending.characters, &pending.segments) {
            self.retain(pending.position, text);
        }
    }

    fn retain(&mut self, position: (u32, u32), text: String) {
        self.retained = self.retained.saturating_add(text.len() as u64);
        if self.retained <= self.budget {
            self.strings.insert(position, text);
        }
    }

    fn visit(&mut self, stream: &mut Stream<'_>, kind: u16, length: usize) -> Option<()> {
        if kind == CONTINUE {
            if let Some(pending) = self.pending.as_mut() {
                pending.bytes += length;
                if pending.bytes > LONGEST_RECORDS {
                    self.pending = None;
                } else {
                    let mut data = vec![0; length.min(MAX_RECORD_BYTES)];
                    stream.read(&mut data)?;
                    pending.segments.push(data);
                }
            }
            return Some(());
        }
        self.flush();
        if LABELS.contains(&kind) && length >= LABEL_HEAD + STRING_HEAD {
            let mut head = [0; LABEL_HEAD + STRING_HEAD];
            stream.read(&mut head)?;
            if starts_marked(&head[LABEL_HEAD..]) {
                let mut data = head[LABEL_HEAD..].to_vec();
                data.resize((length - LABEL_HEAD).min(MAX_RECORD_BYTES), 0);
                stream.read(&mut data[STRING_HEAD..])?;
                self.pending = Some(Pending {
                    position: (u16_at(&head, 0)?.into(), u16_at(&head, 2)?.into()),
                    characters: usize::from(u16_at(&data, 0)?),
                    segments: vec![data],
                    bytes: length,
                    marked: true,
                });
            }
        } else if is_formula(kind) && length >= 4 {
            let mut head = [0; 4];
            stream.read(&mut head)?;
            self.position = (u16_at(&head, 0)?.into(), u16_at(&head, 2)?.into());
        } else if kind == STRING && length >= 3 {
            let mut data = vec![0; length.min(MAX_RECORD_BYTES)];
            stream.read(&mut data)?;
            self.pending = Some(Pending {
                position: self.position,
                characters: usize::from(u16_at(&data, 0)?),
                marked: starts_marked(&data),
                segments: vec![data],
                bytes: length,
            });
        }
        Some(())
    }
}

fn collect(
    path: &Path,
    sheet: &str,
    budget: u64,
    index: Option<&Index>,
) -> Result<HashMap<(u32, u32), String>, IqlebError> {
    let Some(index) = index.filter(|index| index.biff8) else {
        return Ok(HashMap::new());
    };
    let strings = index.in_sheet(path, sheet, |stream, start| {
        let mut collector = Collector {
            strings: HashMap::new(),
            retained: 0,
            budget,
            position: (0, 0),
            pending: None,
        };
        walk(stream, start, |stream, kind, length| {
            collector.visit(stream, kind, length)
        });
        collector.flush();
        Some(collector.strings)
    })?;
    Ok(strings.unwrap_or_default())
}

pub(in crate::read::excel) fn restore(
    path: &Path,
    sheet: &str,
    memory_budget: u64,
    index: Option<&Index>,
    range: &mut Range<Data>,
) -> Result<(), IqlebError> {
    for (position, text) in collect(path, sheet, memory_budget / 2, index)? {
        if matches!(range.get_value(position), Some(Data::String(_))) {
            range.set_value(position, Data::String(text));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn restored_text_beyond_the_budget_is_not_kept() {
        let mut collector = Collector {
            strings: HashMap::new(),
            retained: 0,
            budget: 10,
            position: (0, 0),
            pending: None,
        };
        collector.retain((0, 0), "abcdef".into());
        collector.retain((1, 0), "abcdef".into());
        assert_eq!(collector.strings.keys().collect::<Vec<_>>(), [&(0, 0)]);
    }
}
