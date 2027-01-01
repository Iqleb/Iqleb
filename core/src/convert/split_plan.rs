use std::collections::HashMap;
use std::path::Path;

use arrow::array::{Array, AsArray};
use serde::Serialize;

use super::resources::process_resources;
use super::run::{lines_from, open_table};
use super::scan::{retrying_late_columns, scan_bytes};
use super::{pipelined, TableSplit};
use crate::cancel::ConversionCancellation;
use crate::format::{
    allowed_outputs, CsvOptions, Family, InputFormat, OutputFormat, SheetSelector,
};
use crate::progress::{DiscoveryProgress, Progress, ProgressThrottle};
use crate::write::xlsx::{check_cell_length, split_sheet_names, Split, MAX_SHEETS};
use crate::{read, Detail, IqlebError};

#[cfg(test)]
mod tests;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts-export", ts(rename_all = "camelCase"))]
pub struct PlannedSheet {
    pub name: String,
    pub rows: u64,
    pub follow_on: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts-export", ts(rename_all = "camelCase"))]
pub struct SplitPlan {
    pub rows: Option<u64>,
    pub values: Option<u64>,
    pub sheet_limit: u64,
    pub too_many_sheets: bool,
    pub sheets: Vec<PlannedSheet>,
}

pub fn plan_split(
    input: &Path,
    sheet: Option<&SheetSelector>,
    csv: &CsvOptions,
    split: &TableSplit,
    cancellation: &ConversionCancellation,
    mut progress: impl FnMut(Progress),
) -> Result<SplitPlan, IqlebError> {
    let to = OutputFormat::Xlsx;
    let _permit = process_resources().acquire(input, to, cancellation)?;
    let declared = InputFormat::from_path(input)?;
    read::refuse_empty_file(input)?;
    let format = crate::sniff::refine_format_for(input, declared, csv, Some(to))?;
    let offered = crate::sniff::offered_format(declared, format);
    if !allowed_outputs(offered).contains(&to) {
        return Err(IqlebError::UnsupportedConversion { from: offered, to });
    }
    if format.family() != Family::Tabular {
        return Err(IqlebError::read_detail(
            input,
            Detail::read_refused("each of its tables already gets its own sheet"),
        ));
    }
    let input_bytes = std::fs::metadata(input)
        .map_err(|error| IqlebError::io(input, error))?
        .len();
    let scan = scan_bytes(format, input_bytes);
    let total_bytes = input_bytes + scan;
    retrying_late_columns(input, format, csv, cancellation, |forced| {
        let mut discovery = DiscoveryProgress::new(&mut progress, total_bytes);
        let source = open_table(
            (input, format, to),
            sheet,
            csv,
            forced,
            &mut |bytes| discovery.report(bytes),
            cancellation,
        )?;
        let (source, _, _) = crate::nested::prepare_for(source, input, to);
        let (source, _) = crate::write::header::name_colliding_blanks(source, input, to, true);
        let split = Split::new(split, &source.schema, input)?;
        let mut throttle = ProgressThrottle::new(
            &mut progress,
            source.bytes_read.clone(),
            total_bytes,
            source.total_rows,
        )
        .after_scan(scan);
        pipelined(input, source, cancellation, |source| {
            let source = crate::binary::prepare_text(source, input);
            count(source, split, input, |rows| throttle.add(rows))
        })
        .map_err(|error| match lines_from(format, csv) {
            Some(format) => read::csv::cell_at_file_line((input, format), csv, error),
            None => error,
        })
    })
    .map(|(plan, _)| plan)
}

fn count(
    source: read::BatchSource,
    mut split: Split,
    input: &Path,
    mut counted: impl FnMut(u64),
) -> Result<SplitPlan, IqlebError> {
    let rows_per_sheet = u64::from(split.rows_per_sheet);
    let mut parts: Vec<(usize, u64)> = vec![(0, 0)];
    let mut open = HashMap::from([(0, 0)]);
    let mut rows = 0;
    let column = split.plan().0;
    for batch in source.batches {
        let batch = batch?;
        let mut group_of = split
            .group_of(&batch)
            .map_err(|error| IqlebError::read(input, error))?;
        let text = column.and_then(|column| {
            let name = source.schema.field(column).name();
            Some((column, name, batch.column(column).as_string_opt::<i32>()?))
        });
        for row in 0..batch.num_rows() {
            rows += 1;
            if let Some((column, name, text)) = text.filter(|(_, _, text)| text.is_valid(row)) {
                check_cell_length(input, name, column, rows, text.value(row))?;
            }
            let group = group_of(row);
            match open.get(&group) {
                Some(part) if parts[*part].1 < rows_per_sheet => parts[*part].1 += 1,
                _ if parts.len() == MAX_SHEETS => {
                    return Ok(SplitPlan {
                        rows: None,
                        values: None,
                        sheet_limit: MAX_SHEETS as u64,
                        too_many_sheets: true,
                        sheets: Vec::new(),
                    });
                }
                _ => {
                    open.insert(group, parts.len());
                    parts.push((group, 1));
                }
            }
        }
        counted(batch.num_rows() as u64);
    }
    parts.sort_by_key(|(group, _)| *group);
    let values = split.into_values();
    let groups: Vec<usize> = parts.iter().map(|(group, _)| *group).collect();
    Ok(SplitPlan {
        rows: Some(rows),
        values: values.as_ref().map(|values| values.len() as u64),
        sheet_limit: MAX_SHEETS as u64,
        too_many_sheets: false,
        sheets: split_sheet_names(values, &groups)
            .into_iter()
            .zip(&parts)
            .enumerate()
            .map(|(at, (name, (group, rows)))| PlannedSheet {
                name,
                rows: *rows,
                follow_on: at > 0 && groups[at - 1] == *group,
            })
            .collect(),
    })
}
