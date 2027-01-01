use super::tail::read_varint;

pub(super) const MAX_ORC_LIST_ENTRIES: u64 = 1 << 20;

#[derive(Debug)]
pub(super) enum Refusal {
    Damaged,
    Over { what: &'static str, count: u64 },
}

#[derive(Debug)]
pub(super) struct FooterCounts {
    pub(super) types: u64,
    pub(super) stripes: u64,
    pub(super) statistics: u64,
}

enum Value<'a> {
    Varint,
    Bytes(&'a [u8]),
    Other,
}

struct Fields<'a> {
    bytes: &'a [u8],
    offset: usize,
}

impl<'a> Fields<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, offset: 0 }
    }

    fn advance(&mut self, count: usize) -> Result<&'a [u8], Refusal> {
        let slice = self
            .bytes
            .get(self.offset..)
            .and_then(|rest| rest.get(..count))
            .ok_or(Refusal::Damaged)?;
        self.offset += count;
        Ok(slice)
    }

    fn varint(&mut self) -> Result<u64, Refusal> {
        read_varint(self.bytes, &mut self.offset).map_err(|_| Refusal::Damaged)
    }

    fn length(&mut self) -> Result<usize, Refusal> {
        usize::try_from(self.varint()?).map_err(|_| Refusal::Damaged)
    }

    fn skip_group(&mut self) -> Result<(), Refusal> {
        let mut depth = 1u32;
        while depth > 0 {
            match self.varint()? & 7 {
                0 => {
                    self.varint()?;
                }
                1 => {
                    self.advance(8)?;
                }
                2 => {
                    let length = self.length()?;
                    self.advance(length)?;
                }
                3 => depth += 1,
                4 => depth -= 1,
                5 => {
                    self.advance(4)?;
                }
                _ => return Err(Refusal::Damaged),
            }
        }
        Ok(())
    }

    fn step(&mut self) -> Result<(u64, Value<'a>), Refusal> {
        let key = self.varint()?;
        let field = key >> 3;
        if field == 0 || u32::try_from(key).is_err() {
            return Err(Refusal::Damaged);
        }
        let value = match key & 7 {
            0 => {
                self.varint()?;
                Value::Varint
            }
            1 => {
                self.advance(8)?;
                Value::Other
            }
            2 => {
                let length = self.length()?;
                Value::Bytes(self.advance(length)?)
            }
            3 => {
                self.skip_group()?;
                Value::Other
            }
            5 => {
                self.advance(4)?;
                Value::Other
            }
            _ => return Err(Refusal::Damaged),
        };
        Ok((field, value))
    }
}

impl<'a> Iterator for Fields<'a> {
    type Item = Result<(u64, Value<'a>), Refusal>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.offset >= self.bytes.len() {
            return None;
        }
        Some(self.step())
    }
}

fn cap(count: u64, what: &'static str) -> Result<(), Refusal> {
    if count > MAX_ORC_LIST_ENTRIES {
        return Err(Refusal::Over { what, count });
    }
    Ok(())
}

fn entries_of(message: &[u8], fields: &[u64]) -> Result<u64, Refusal> {
    let mut count = 0u64;
    for field in Fields::new(message) {
        let (number, value) = field?;
        if fields.contains(&number) {
            match value {
                Value::Bytes(_) => count += 1,
                _ => return Err(Refusal::Damaged),
            }
        }
    }
    Ok(count)
}

pub(super) fn count_footer(bytes: &[u8]) -> Result<FooterCounts, Refusal> {
    let (mut stripes, mut types, mut user, mut statistics, mut encryption) = (0u64, 0, 0, 0, 0);
    let (mut subtypes, mut names, mut attributes) = (0u64, 0, 0);
    for field in Fields::new(bytes) {
        let (number, value) = field?;
        match (number, value) {
            (3, Value::Bytes(_)) => stripes += 1,
            (4, Value::Bytes(message)) => {
                types += 1;
                for inner in Fields::new(message) {
                    match inner? {
                        (2, Value::Bytes(packed)) => {
                            subtypes +=
                                packed.iter().filter(|byte| **byte & 0x80 == 0).count() as u64
                        }
                        (2, Value::Varint) => subtypes += 1,
                        (3, Value::Bytes(_)) => names += 1,
                        (7, Value::Bytes(_)) => attributes += 1,
                        (3 | 7, _) => return Err(Refusal::Damaged),
                        _ => {}
                    }
                }
            }
            (5, Value::Bytes(_)) => user += 1,
            (7, Value::Bytes(_)) => statistics += 1,
            (10, Value::Bytes(message)) => encryption += entries_of(message, &[1, 2, 3])?,
            (3 | 4 | 5 | 7 | 10, _) => return Err(Refusal::Damaged),
            _ => {}
        }
    }
    cap(stripes, "stripes")?;
    cap(types, "types")?;
    cap(user, "user metadata items")?;
    cap(statistics, "column statistics")?;
    cap(encryption, "encryption entries")?;
    cap(names, "field names")?;
    cap(attributes, "type attributes")?;
    if statistics > types || subtypes >= types.max(1) {
        return Err(Refusal::Damaged);
    }
    Ok(FooterCounts {
        types,
        stripes,
        statistics,
    })
}

pub(super) fn count_metadata(bytes: &[u8], footer: &FooterCounts) -> Result<(), Refusal> {
    let mut stripe_stats = 0u64;
    let mut statistics = footer.statistics;
    for field in Fields::new(bytes) {
        match field? {
            (1, Value::Bytes(message)) => {
                stripe_stats += 1;
                let columns = entries_of(message, &[1])?;
                if columns > footer.types {
                    return Err(Refusal::Damaged);
                }
                statistics += columns;
                cap(statistics, "column statistics")?;
            }
            (1, _) => return Err(Refusal::Damaged),
            _ => {}
        }
    }
    if stripe_stats > footer.stripes {
        return Err(Refusal::Damaged);
    }
    Ok(())
}
