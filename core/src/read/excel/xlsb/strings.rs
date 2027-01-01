use std::fs::File;
use std::io::{self, BufReader, Read};
use std::path::Path;

use zip::ZipArchive;

use super::{
    column_of, is_part, read_len, read_type, Failure, MAX_CELL_RECORD, SHARED_STRINGS, SST_ITEM,
};
use crate::read::dimensions::{
    legacy_formula_size, reject_if_text_cells_oversized, text_cell_size, text_width_size,
    utf16_utf8_len, TextCell,
};

fn skip(input: &mut impl Read, bytes: usize) -> io::Result<()> {
    match io::copy(&mut input.take(bytes as u64), &mut io::sink())? {
        copied if copied == bytes as u64 => Ok(()),
        _ => Err(io::ErrorKind::UnexpectedEof.into()),
    }
}

pub(super) fn item_sizes(mut input: impl Read) -> Vec<(u64, u64)> {
    let mut lengths = Vec::new();
    let _ = (|| -> io::Result<()> {
        while let Some(typ) = read_type(&mut input)? {
            let len = read_len(&mut input)?;
            if typ != SST_ITEM || len < 5 {
                skip(&mut input, len)?;
                if typ == SST_ITEM {
                    lengths.push((0, 0));
                }
                continue;
            }
            let mut head = [0u8; 5];
            input.read_exact(&mut head)?;
            let characters = u32::from_le_bytes([head[1], head[2], head[3], head[4]]) as usize;
            let units = characters.min((len - 5) / 2);
            if len <= MAX_CELL_RECORD {
                let mut text = vec![0u8; (units * 2).min(MAX_CELL_RECORD)];
                input.read_exact(&mut text)?;
                skip(&mut input, len - 5 - text.len())?;
                lengths.push((text.len() as u64 / 2, utf16_utf8_len(&text)));
            } else {
                skip(&mut input, len - 5)?;
                lengths.push((units as u64, units as u64 * 3));
            }
        }
        Ok(())
    })();
    lengths
}

#[derive(Default)]
pub(super) struct SharedItems {
    items: Vec<(u64, u64)>,
    size: u64,
}

impl SharedItems {
    pub(super) fn new(items: Vec<(u64, u64)>) -> Self {
        let size = items.iter().fold(0u64, |total, &(units, utf8_bytes)| {
            total.saturating_add(text_cell_size(TextCell::Table, units, utf8_bytes))
        });
        Self { items, size }
    }
}

pub(super) struct TextCharge<'a> {
    table: &'a SharedItems,
    table_counted: bool,
    pub(super) cells: u64,
    pub(super) size: u64,
    formulas: u64,
    formula_bytes: u64,
}

impl<'a> TextCharge<'a> {
    pub(super) fn new(table: &'a SharedItems) -> Self {
        Self {
            table,
            table_counted: false,
            cells: 0,
            size: 0,
            formulas: 0,
            formula_bytes: 0,
        }
    }

    pub(super) fn formula(&mut self, body_bytes: u64) {
        self.formulas += 1;
        self.formula_bytes = self.formula_bytes.saturating_add(body_bytes);
    }

    pub(super) fn formula_size(&self) -> u64 {
        legacy_formula_size(self.formulas, self.formula_bytes)
    }

    pub(super) fn total_size(&self, width: u64) -> u64 {
        self.size
            .saturating_add(text_width_size(self.size, self.cells, width))
    }

    fn add(&mut self, kind: TextCell, units: u64, utf8_bytes: u64) {
        self.cells += 1;
        self.size = self
            .size
            .saturating_add(text_cell_size(kind, units, utf8_bytes));
    }

    pub(super) fn reference(&mut self, index: &[u8]) {
        let Some(index) = index.first_chunk::<4>() else {
            return;
        };
        if !self.table_counted {
            self.table_counted = true;
            self.size = self.size.saturating_add(self.table.size);
        }
        let (units, utf8_bytes) = self
            .table
            .items
            .get(u32::from_le_bytes(*index) as usize)
            .copied()
            .unwrap_or_default();
        self.add(TextCell::Shared, units, utf8_bytes);
    }

    pub(super) fn inline(&mut self, field: &[u8]) {
        let Some(units) = column_of(field) else {
            return;
        };
        let Some(text) = usize::try_from(4 + 2 * u64::from(units))
            .ok()
            .and_then(|end| field.get(4..end))
        else {
            return;
        };
        self.add(TextCell::Inline, u64::from(units), utf16_utf8_len(text));
    }

    pub(super) fn refuse_if_oversized(
        &self,
        path: &Path,
        sheet: &str,
        width: u64,
        memory_budget: u64,
    ) -> Result<(), Failure> {
        let size = self.total_size(width);
        reject_if_text_cells_oversized(path, sheet, self.cells, size, memory_budget)
            .map_err(|error| Failure::Refused(Box::new(error)))
    }
}

pub(super) fn shared_lengths(archive: &mut ZipArchive<BufReader<File>>) -> SharedItems {
    for index in 0..archive.len() {
        if let Ok(entry) = archive.by_index(index) {
            if is_part(&entry, SHARED_STRINGS) {
                return SharedItems::new(item_sizes(entry));
            }
        }
    }
    SharedItems::default()
}
