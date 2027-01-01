use std::collections::{BTreeMap, HashMap};
use std::path::Path;
use std::sync::atomic::AtomicU64;
use std::sync::Arc;

use arrow::datatypes::{Field, Schema};

use self::batches::{count_missing, StataBatches};
use self::decode::Output;
use self::input::Input;
use self::labels::{as_json, read_tables, value_key};
use self::layout::read_layout;
use self::strl::StrlIndex;
use super::dimensions::group_digits;
use super::guard::Budget;
use super::BatchSource;
use crate::format::InputFormat;
use crate::note::{Note, NoteDetail, NoteKind};
use crate::types::check_duplicate_fields;
use crate::IqlebError;

mod batches;
mod decode;
#[cfg(test)]
mod family_tests;
mod input;
mod labels;
mod layout;
mod strl;
mod text;

pub(crate) const STORAGE_TYPE_KEY: &str = "iqleb.stata.storage_type";
pub(crate) const DISPLAY_FORMAT_KEY: &str = "iqleb.stata.display_format";
pub(crate) const VARIABLE_LABEL_KEY: &str = "iqleb.stata.variable_label";
pub(crate) const VALUE_LABELS_KEY: &str = "iqleb.stata.value_labels";

pub(crate) fn open(path: &Path, count_missing_values: bool) -> Result<BatchSource, IqlebError> {
    open_with(path, count_missing_values, Budget::for_conversion(path))
}

fn open_with(
    path: &Path,
    count_missing_values: bool,
    budget: Budget,
) -> Result<BatchSource, IqlebError> {
    let mut input = Input::open(path, budget.clone())?;
    let layout = read_layout(&mut input)?;
    let tables: HashMap<String, Vec<(i64, String)>> = read_tables(&mut input, &layout, &budget)?
        .into_iter()
        .map(|table| (table.name, table.entries))
        .collect();
    let outputs: Vec<Output> = layout.variables.iter().map(Output::plan).collect();
    let mut labelled = Vec::new();
    let mut value_labelled = Vec::new();
    let fields: Vec<Field> = layout
        .variables
        .iter()
        .zip(&outputs)
        .map(|(variable, output)| {
            let mut metadata = BTreeMap::from([
                (STORAGE_TYPE_KEY.to_owned(), variable.kind.declared()),
                (
                    DISPLAY_FORMAT_KEY.to_owned(),
                    variable.display_format.clone(),
                ),
            ]);
            if !variable.label.is_empty() {
                labelled.push(variable.name.clone());
                metadata.insert(VARIABLE_LABEL_KEY.to_owned(), variable.label.clone());
            }
            if let Some(entries) = tables.get(&variable.value_label) {
                value_labelled.push(variable.name.clone());
                metadata.insert(VALUE_LABELS_KEY.to_owned(), as_json(entries, &budget)?);
            }
            Ok(Field::new(&variable.name, output.data_type(), true)
                .with_metadata(metadata.into_iter().collect()))
        })
        .collect::<Result<_, IqlebError>>()?;
    let schema = Arc::new(Schema::new(fields));
    check_duplicate_fields(schema.fields(), InputFormat::Stata)?;
    let counts = if count_missing_values {
        Some(count_missing(&mut input, &layout, &budget)?)
    } else {
        None
    };
    let note = report(
        &layout,
        &labelled,
        &value_labelled,
        counts.as_ref().map(|counts| counts.as_slice()),
    );
    let strls = StrlIndex::build(&mut input, &layout, &budget)?;
    let rows = layout.rows;
    let bytes_read = Arc::new(AtomicU64::new(0));
    let batches = StataBatches {
        input,
        layout,
        outputs,
        strls,
        schema: schema.clone(),
        budget,
        next_row: 0,
        bytes_read: bytes_read.clone(),
        path: path.to_path_buf(),
        failed: false,
    };
    Ok(BatchSource {
        schema,
        total_rows: Some(rows),
        bytes_read: Some(bytes_read),
        batches: Box::new(batches),
        note: Some(note),
        metadata_stats: None,
    })
}

fn report(
    layout: &layout::Layout,
    labelled: &[String],
    value_labelled: &[String],
    missing: Option<&[u64]>,
) -> Note {
    let missing_text = missing_text(missing, |index| value_key(2_147_483_621 + index as i64));
    let text = format!(
        "Stata release {} file with {} columns and {} rows; variable labels on {} columns and value labels on {} columns go into the column metadata of Parquet and Arrow IPC output and are not applied to the data; {missing_text}",
        layout.release,
        group_digits(layout.variables.len() as u64),
        group_digits(layout.rows),
        group_digits(labelled.len() as u64),
        group_digits(value_labelled.len() as u64),
    );
    statistical_note(text, labelled, value_labelled, missing)
}

pub(super) fn missing_text(missing: Option<&[u64]>, name: impl Fn(usize) -> String) -> String {
    let Some(counts) = missing else {
        return "missing-value counts are reported when the file is converted".to_owned();
    };
    let kinds: Vec<String> = counts
        .iter()
        .enumerate()
        .filter(|(_, count)| **count > 0)
        .map(|(index, count)| format!("{} {}", name(index), group_digits(*count)))
        .collect();
    if kinds.is_empty() {
        "no missing values".to_owned()
    } else {
        format!("missing values read as null: {}", kinds.join(", "))
    }
}

pub(super) fn statistical_note(
    text: String,
    labelled: &[String],
    others: &[String],
    missing: Option<&[u64]>,
) -> Note {
    let columns = labelled
        .iter()
        .chain(others)
        .cloned()
        .collect::<std::collections::BTreeSet<_>>()
        .into_iter()
        .collect();
    Note::new(
        text,
        NoteDetail {
            columns,
            count: missing.map(|counts| counts.iter().sum()),
            ..NoteDetail::new(NoteKind::StatisticalFileReport)
        },
    )
}
