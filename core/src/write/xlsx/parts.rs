use rust_xlsxwriter::{Workbook, Worksheet, XlsxError};
use std::collections::BTreeMap;
use std::path::Path;

use super::sheet_names::split_sheet_names;
use super::{scratch_refused, Destination};
use crate::convert::SheetReport;
use crate::read::guard::human_bytes;
use crate::{Detail, IqlebError, Ours};

pub(crate) const MAX_SHEETS: usize = 200;
const MAX_PENDING_BYTES: usize = 256 * 1024 * 1024;
const PENDING_CELL_BYTES: usize = 128;

struct Part {
    group: usize,
    rows: u32,
    pending: usize,
}

pub(super) struct Parts<'a> {
    pub(super) workbook: Workbook,
    dest: Destination<'a>,
    columns: usize,
    parts: Vec<Part>,
    open: BTreeMap<usize, usize>,
    pending: usize,
}

impl<'a> Parts<'a> {
    pub(super) fn new(workbook: Workbook, dest: Destination<'a>, columns: usize) -> Self {
        Self {
            workbook,
            dest,
            columns,
            parts: Vec::new(),
            open: BTreeMap::new(),
            pending: 0,
        }
    }

    pub(super) fn len(&self) -> usize {
        self.parts.len()
    }

    pub(super) fn add(
        &mut self,
        group: usize,
        prepare: impl FnOnce(&mut Worksheet) -> Result<(), XlsxError>,
    ) -> Result<usize, IqlebError> {
        if self.parts.len() == MAX_SHEETS {
            return Err(IqlebError::write_ours(
                self.dest.display,
                Ours::SplitTooManySheets {
                    limit: MAX_SHEETS as u64,
                },
            ));
        }
        let display = self.dest.display;
        let index = self.parts.len();
        crate::scratch::retrying(scratch_refused, || {
            self.workbook.add_worksheet_with_constant_memory().map(drop)
        })
        .and_then(|()| self.workbook.worksheet_from_index(index))
        .and_then(prepare)
        .map_err(|e| IqlebError::write_foreign(display, e))?;
        self.parts.push(Part {
            group,
            rows: 0,
            pending: 0,
        });
        self.open.insert(group, index);
        Ok(index)
    }

    pub(super) fn with_room(&self, group: usize, rows_per_sheet: u32) -> Option<usize> {
        let index = *self.open.get(&group)?;
        (self.parts[index].rows < rows_per_sheet).then_some(index)
    }

    pub(super) fn next_row(&mut self, index: usize) -> Result<(&mut Worksheet, u32), IqlebError> {
        let part = &mut self.parts[index];
        part.rows += 1;
        let worksheet = self
            .workbook
            .worksheet_from_index(index)
            .map_err(|e| IqlebError::write_foreign(self.dest.display, e))?;
        Ok((worksheet, part.rows))
    }

    pub(super) fn hold(
        &mut self,
        index: usize,
        text: usize,
        input: &Path,
    ) -> Result<(), IqlebError> {
        let held = text + self.columns * PENDING_CELL_BYTES;
        self.pending = self.pending - self.parts[index].pending + held;
        self.parts[index].pending = held;
        if self.parts.len() > 1 && self.pending > MAX_PENDING_BYTES {
            return Err(IqlebError::NeedsMemory {
                path: input.display().to_string(),
                detail: Detail::ours(Ours::SplitPendingRows {
                    limit: human_bytes(MAX_PENDING_BYTES as u64),
                }),
            });
        }
        Ok(())
    }

    pub(super) fn finish(
        mut self,
        values: Option<Vec<String>>,
    ) -> Result<(Workbook, Vec<SheetReport>), IqlebError> {
        let sheets = self.workbook.worksheets_mut();
        let mut ordered: Vec<(Part, Worksheet)> = std::mem::take(&mut self.parts)
            .into_iter()
            .zip(std::mem::take(sheets))
            .collect();
        ordered.sort_by_key(|(part, _)| part.group);
        let groups: Vec<usize> = ordered.iter().map(|(part, _)| part.group).collect();
        let names = split_sheet_names(values, &groups);
        let mut reports = Vec::new();
        for ((part, mut worksheet), name) in ordered.into_iter().zip(names) {
            worksheet
                .set_name(&name)
                .map_err(|e| IqlebError::write_foreign(self.dest.display, e))?;
            sheets.push(worksheet);
            reports.push(SheetReport {
                name,
                rows: u64::from(part.rows),
            });
        }
        Ok((self.workbook, reports))
    }
}
