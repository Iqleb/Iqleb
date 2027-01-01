use arrow::datatypes::Schema;
use arrow::error::ArrowError;
use arrow::record_batch::RecordBatch;
use arrow::util::display::{ArrayFormatter, FormatOptions};
use std::collections::HashMap;
use std::fmt::Write;
use std::num::NonZeroU32;
use std::path::Path;

use super::split_column::find_split_column;
use super::XLSX_MAX_DATA_ROWS;
use crate::convert::TableSplit;
use crate::IqlebError;

type GroupOf<'a> = Box<dyn FnMut(usize) -> usize + 'a>;

pub(crate) struct Split {
    column: Option<usize>,
    groups: HashMap<String, usize>,
    pub(crate) rows_per_sheet: u32,
}

impl Split {
    pub(crate) fn new(
        split: &TableSplit,
        schema: &Schema,
        input: &Path,
    ) -> Result<Self, IqlebError> {
        Ok(match split {
            TableSplit::Rows(rows) => Self::by_rows(*rows),
            TableSplit::Column(name) => Self::by_column(find_split_column(schema, name, input)?),
        })
    }

    pub(crate) fn by_rows(rows_per_sheet: NonZeroU32) -> Self {
        Self {
            column: None,
            groups: HashMap::new(),
            rows_per_sheet: rows_per_sheet.get().min(XLSX_MAX_DATA_ROWS as u32),
        }
    }

    pub(crate) fn by_column(column: usize) -> Self {
        Self {
            column: Some(column),
            groups: HashMap::new(),
            rows_per_sheet: XLSX_MAX_DATA_ROWS as u32,
        }
    }

    pub(crate) fn plan(&self) -> (Option<usize>, u32) {
        (self.column, self.rows_per_sheet)
    }

    pub(crate) fn group_of<'a>(
        &'a mut self,
        batch: &'a RecordBatch,
    ) -> Result<GroupOf<'a>, ArrowError> {
        let Some(column) = self.column else {
            return Ok(Box::new(|_| 0));
        };
        let options = FormatOptions::default();
        let formatter = ArrayFormatter::try_new(batch.column(column), &options)?;
        let mut text = String::new();
        Ok(Box::new(move |row| {
            text.clear();
            let _ = write!(text, "{}", formatter.value(row));
            if let Some(group) = self.groups.get(&text) {
                return *group;
            }
            let group = self.groups.len();
            self.groups.insert(text.clone(), group);
            group
        }))
    }

    pub(crate) fn into_values(self) -> Option<Vec<String>> {
        self.column?;
        let mut values: Vec<_> = self.groups.into_iter().collect();
        values.sort_unstable_by_key(|(_, group)| *group);
        Some(values.into_iter().map(|(value, _)| value).collect())
    }
}
