use std::collections::BTreeMap;
use std::path::Path;
use std::sync::atomic::AtomicU64;
use std::sync::Arc;

use arrow::datatypes::{Field, Schema};

use self::batches::{count_missing, XptBatches};
use self::decode::Output;
use self::input::Input;
use self::layout::{members, read_layout, Layout, Member};
use super::dimensions::group_digits;
use super::guard::Budget;
use super::sqlite::resolve_table;
use super::stata::{missing_text, statistical_note};
use super::BatchSource;
use crate::format::{Sheet, SheetKind, SheetSelector};
use crate::note::Note;
use crate::types::check_duplicate_fields;
use crate::{InputEncoding, InputFormat, IqlebError};

mod batches;
mod decode;
mod input;
pub(crate) mod layout;

pub(crate) const STORAGE_TYPE_KEY: &str = "iqleb.sas.storage_type";
pub(crate) const DISPLAY_FORMAT_KEY: &str = "iqleb.sas.display_format";
pub(crate) const VARIABLE_LABEL_KEY: &str = "iqleb.sas.variable_label";

fn names(members: &[Member]) -> Vec<String> {
    members.iter().map(|member| member.name.clone()).collect()
}

pub(crate) fn table_names(path: &Path) -> Result<Vec<Sheet>, IqlebError> {
    let mut input = Input::open(path, Budget::for_conversion(path))?;
    Ok(names(&members(&mut input)?)
        .into_iter()
        .map(|name| Sheet {
            name,
            kind: SheetKind::Worksheet,
            hidden: false,
        })
        .collect())
}

pub(crate) fn resolve(path: &Path, selector: Option<&SheetSelector>) -> Result<String, IqlebError> {
    let mut input = Input::open(path, Budget::for_conversion(path))?;
    resolve_table(&names(&members(&mut input)?), selector)
}

pub(crate) fn open(
    path: &Path,
    selector: Option<&SheetSelector>,
    count_missing_values: bool,
    encoding: Option<InputEncoding>,
) -> Result<BatchSource, IqlebError> {
    if matches!(
        encoding,
        Some(InputEncoding::Utf16Le | InputEncoding::Utf16Be)
    ) {
        return Err(input::invalid(
            path,
            "the input encoding is UTF-16, which a transport file never uses",
        ));
    }
    if let Some(encoding @ (InputEncoding::Gbk | InputEncoding::Big5)) = encoding {
        return Err(input::invalid(
            path,
            format!(
                "the input encoding is {encoding}, which Iqleb does not apply to a transport file"
            ),
        ));
    }
    let budget = Budget::for_conversion(path);
    let mut input = Input::open(path, budget.clone())?;
    let listed = members(&mut input)?;
    if listed.is_empty() {
        return Err(IqlebError::EmptyInput {
            path: path.display().to_string(),
            detail: crate::Detail::None,
        });
    }
    let chosen = resolve_table(&names(&listed), selector)?;
    let member = listed
        .iter()
        .find(|member| member.name == chosen)
        .ok_or_else(|| {
            IqlebError::read_detail(
                path,
                crate::Detail::read_refused("the chosen member vanished"),
            )
        })?;
    let left_out = selector.map_or(listed.len() - 1, |_| 0);
    let layout = read_layout(&mut input, member, encoding)?;
    let outputs: Vec<Output> = layout.variables.iter().map(Output::plan).collect();
    let mut labelled = Vec::new();
    let mut formatted = Vec::new();
    let fields: Vec<Field> = layout
        .variables
        .iter()
        .zip(&outputs)
        .map(|(variable, output)| {
            let storage = if variable.numeric {
                "numeric"
            } else {
                "character"
            };
            let mut metadata = BTreeMap::from([
                (
                    STORAGE_TYPE_KEY.to_owned(),
                    format!("{storage}({})", variable.width),
                ),
                (DISPLAY_FORMAT_KEY.to_owned(), variable.format.clone()),
            ]);
            if !variable.label.is_empty() {
                labelled.push(variable.name.clone());
                metadata.insert(VARIABLE_LABEL_KEY.to_owned(), variable.label.clone());
            }
            if !variable.format.is_empty() {
                formatted.push(variable.name.clone());
            }
            Field::new(&variable.name, output.data_type(), true)
                .with_metadata(metadata.into_iter().collect())
        })
        .collect();
    let schema = Arc::new(Schema::new(fields));
    check_duplicate_fields(schema.fields(), InputFormat::Xpt)?;
    let counts = if count_missing_values {
        Some(count_missing(&mut input, &layout, &budget)?)
    } else {
        None
    };
    let note = report(
        &layout,
        &labelled,
        &formatted,
        counts.as_ref().map(|counts| counts.as_slice()),
    );
    let rows = layout.rows;
    let bytes_read = Arc::new(AtomicU64::new(0));
    let batches = XptBatches {
        input,
        layout,
        outputs,
        schema: schema.clone(),
        budget,
        next_row: 0,
        bytes_read: bytes_read.clone(),
        path: path.to_path_buf(),
        encoding,
        failed: false,
    };
    Ok(BatchSource {
        schema,
        total_rows: Some(rows),
        bytes_read: Some(bytes_read),
        batches: Box::new(batches),
        note: Note::combine(
            [note]
                .into_iter()
                .chain(Note::sheet_chosen(&chosen, left_out, "table"))
                .collect(),
        ),
        metadata_stats: None,
    })
}

fn missing_name(index: usize) -> String {
    match index {
        0 => ".".to_owned(),
        1 => "._".to_owned(),
        _ => format!(".{}", char::from(b'A' + (index - 2) as u8)),
    }
}

fn report(
    layout: &Layout,
    labelled: &[String],
    formatted: &[String],
    missing: Option<&[u64]>,
) -> Note {
    let missing_text = missing_text(missing, missing_name);
    let text = format!(
        "SAS transport file (version 5), member '{}' with {} columns and {} rows; variable labels on {} columns and display formats on {} columns go into the column metadata of Parquet and Arrow IPC output and are not applied to the data; {missing_text}",
        layout.name,
        group_digits(layout.variables.len() as u64),
        group_digits(layout.rows),
        group_digits(labelled.len() as u64),
        group_digits(formatted.len() as u64),
    );
    statistical_note(text, labelled, formatted, missing)
}
