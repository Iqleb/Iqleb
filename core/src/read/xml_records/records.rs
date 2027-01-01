use std::collections::BTreeSet;
use std::path::Path;

use super::events::{Events, Item, MAX_VALUE_BYTES};
use super::STAGE;
use crate::read::guard::{Budget, Charge};
use crate::IqlebError;

pub(super) const RECORD_TEXT: &str = "#text";
pub(super) const MAX_EMPTY: usize = 2048;
pub(super) const ENTRY_BYTES: u64 = 4 * size_of::<(String, String)>() as u64;

pub(super) struct Record {
    pub(super) values: Vec<(String, Option<String>)>,
    pub(super) mixed: u64,
    pub(super) charge: Charge,
}

impl Record {
    fn push(&mut self, name: String, value: Option<String>) -> Result<(), IqlebError> {
        let bytes = (name.len() + value.as_ref().map_or(0, String::len)) as u64 + ENTRY_BYTES;
        self.charge.extend(STAGE, bytes)?;
        self.values.push((name, value));
        Ok(())
    }
}

struct Frame {
    path: String,
    raw: String,
    chunks: Vec<String>,
    has_children: bool,
    has_attributes: bool,
    charge: Charge,
}

impl Frame {
    fn flush(&mut self) -> Result<(), IqlebError> {
        let trimmed = self.raw.trim();
        if !trimmed.is_empty() {
            self.charge
                .extend(STAGE, trimmed.len() as u64 + ENTRY_BYTES)?;
            self.chunks.push(trimmed.to_owned());
        }
        self.raw.clear();
        Ok(())
    }
}

pub(super) struct Walker {
    events: Events,
    name: String,
    budget: Budget,
    charge: Charge,
    pub(super) empty: BTreeSet<String>,
}

pub(super) fn is_declaration(key: &str) -> bool {
    key == "xmlns" || key.starts_with("xmlns:")
}

impl Walker {
    pub(super) fn open(path: &Path, name: &str, budget: &Budget) -> Result<Self, IqlebError> {
        Ok(Self {
            events: Events::open(path, budget)?,
            name: name.to_owned(),
            budget: budget.clone(),
            charge: budget.reserve(STAGE, 0)?,
            empty: BTreeSet::new(),
        })
    }

    pub(super) fn next_record(&mut self) -> Result<Option<Record>, IqlebError> {
        let mut stack: Vec<Frame> = Vec::new();
        let mut record = Record {
            values: Vec::new(),
            mixed: 0,
            charge: self.budget.reserve(STAGE, 0)?,
        };
        while let Some(item) = self.events.next()? {
            match item {
                Item::Start { name, attributes } => {
                    if stack.is_empty() && name != self.name {
                        continue;
                    }
                    let path = match stack.last_mut() {
                        None => String::new(),
                        Some(parent) => {
                            parent.flush()?;
                            parent.has_children = true;
                            if parent.path.is_empty() {
                                name.clone()
                            } else {
                                format!("{}/{name}", parent.path)
                            }
                        }
                    };
                    let known = record.values.len();
                    for (key, value) in attributes {
                        if !is_declaration(&key) {
                            record.push(format!("{path}@{key}"), Some(value))?;
                        }
                    }
                    let charge = self
                        .budget
                        .reserve(STAGE, path.len() as u64 + ENTRY_BYTES)?;
                    stack.push(Frame {
                        path,
                        raw: String::new(),
                        chunks: Vec::new(),
                        has_children: false,
                        has_attributes: record.values.len() > known,
                        charge,
                    });
                }
                Item::Text(text) => {
                    if let Some(frame) = stack.last_mut() {
                        frame.charge.extend(STAGE, 2 * text.len() as u64)?;
                        frame.raw.push_str(&text);
                        if frame.raw.len() > MAX_VALUE_BYTES {
                            return Err(self.events.refuse(format!(
                                "a text value is longer than the limit of {MAX_VALUE_BYTES} bytes"
                            )));
                        }
                    }
                }
                Item::End => {
                    let Some(mut frame) = stack.pop() else {
                        continue;
                    };
                    frame.flush()?;
                    if !frame.chunks.is_empty() {
                        if frame.has_children {
                            record.mixed += 1;
                        }
                        let path = if frame.path.is_empty() {
                            RECORD_TEXT.to_owned()
                        } else {
                            frame.path
                        };
                        record.push(path, Some(frame.chunks.join(" ")))?;
                    } else if !frame.path.is_empty() {
                        if !frame.has_children
                            && !frame.has_attributes
                            && self.empty.len() < MAX_EMPTY
                            && !self.empty.contains(&frame.path)
                        {
                            self.charge
                                .extend(STAGE, frame.path.len() as u64 + ENTRY_BYTES)?;
                            self.empty.insert(frame.path.clone());
                        }
                        record.push(frame.path, None)?;
                    }
                    if stack.is_empty() {
                        return Ok(Some(record));
                    }
                }
            }
        }
        Ok(None)
    }
}
