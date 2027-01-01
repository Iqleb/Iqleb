use std::collections::{BTreeSet, HashSet};
use std::path::{Path, PathBuf};

use arrow::array::RecordBatch;
use arrow::datatypes::SchemaRef;

use self::events::{Events, Item};
use self::records::{is_declaration, Record, Walker, ENTRY_BYTES, MAX_EMPTY, RECORD_TEXT};
use self::table::{Columns, Rows};
use super::dimensions::group_digits;
use super::guard::{Budget, Charge};
use super::sqlite::resolve_table;
use super::BatchSource;
use crate::format::{Sheet, SheetKind, SheetSelector};
use crate::inspect::bounded_names;
use crate::note::{Note, NoteDetail, NoteKind};
use crate::{Detail, InputFormat, IqlebError};

mod events;

pub(super) fn refused(path: &Path, message: impl ToString) -> IqlebError {
    IqlebError::ReadFailed {
        path: path.display().to_string(),
        detail: Detail::xml_records_refused(message),
    }
}

pub(crate) use events::{MAX_ATTRIBUTES, MAX_DEPTH, MAX_ELEMENTS, MAX_NAME_BYTES};
mod records;
mod table;

#[cfg(test)]
mod census_tests;
#[cfg(test)]
mod memory_tests;

#[cfg(test)]
thread_local! {
    static STEPS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

const STAGE: &str = "XML records";
const NAME_COPIES: u64 = 4;
const BATCH_COPIES: u64 = 3;
const ROOM_FOR_NEXT: u64 = 4;
const BUILDER_BYTES: u64 = 10 * 1024;
const MAX_COLUMNS: usize = 2048;
const MAX_NAMES: usize = 10_000;

struct Census {
    root: String,
    root_values: Vec<String>,
    root_children: HashSet<String>,
    candidates: Vec<String>,
    namespaces: Vec<String>,
    _charge: Charge,
}

fn name_bytes(name: &str) -> u64 {
    NAME_COPIES * name.len() as u64 + ENTRY_BYTES
}

fn census(path: &Path, budget: &Budget) -> Result<Census, IqlebError> {
    let mut events = Events::open(path, budget)?;
    let mut charge = budget.reserve(STAGE, 0)?;
    let mut stack: Vec<String> = Vec::new();
    let mut order: Vec<String> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    let mut rich: HashSet<String> = HashSet::new();
    let mut root_children: HashSet<String> = HashSet::new();
    let mut namespaces: Vec<String> = Vec::new();
    let mut known_namespaces: HashSet<String> = HashSet::new();
    let mut root = String::new();
    let mut root_values: Vec<String> = Vec::new();
    let mut root_text = false;
    while let Some(item) = events.next()? {
        match item {
            Item::Start { name, attributes } => {
                for (key, value) in &attributes {
                    if is_declaration(key)
                        && namespaces.len() < MAX_NAMES
                        && known_namespaces.insert(value.clone())
                    {
                        charge.extend(STAGE, name_bytes(value))?;
                        namespaces.push(value.clone());
                    }
                }
                if let Some(parent) = stack.last() {
                    if stack.len() > 1 {
                        rich.insert(parent.clone());
                    } else {
                        root_children.insert(name.clone());
                    }
                    if attributes.iter().any(|(key, _)| !is_declaration(key)) {
                        rich.insert(name.clone());
                    }
                    if seen.insert(name.clone()) {
                        if order.len() >= MAX_NAMES {
                            return Err(events.refuse(format!(
                                "it has more than the limit of {MAX_NAMES} distinct element names"
                            )));
                        }
                        charge.extend(STAGE, name_bytes(&name))?;
                        order.push(name.clone());
                    }
                } else {
                    if root.is_empty() {
                        root = name.clone();
                    }
                    for (key, _) in &attributes {
                        if !is_declaration(key) {
                            charge.extend(STAGE, name_bytes(key))?;
                            root_values.push(format!("@{key}"));
                        }
                    }
                }
                stack.push(name);
            }
            Item::End => {
                stack.pop();
            }
            Item::Text(text) => {
                if stack.len() == 1 && !root_text && !text.trim().is_empty() {
                    root_text = true;
                    root_values.push(RECORD_TEXT.to_owned());
                }
            }
        }
    }
    let candidates = order
        .into_iter()
        .filter(|name| rich.contains(name) || root_children.contains(name))
        .collect();
    Ok(Census {
        root,
        root_values,
        root_children,
        candidates,
        namespaces,
        _charge: charge,
    })
}

fn listing(names: &[String]) -> String {
    crate::inspect::available_names(names.iter().map(String::as_str), "--list-tables")
}

pub(crate) fn table_names(path: &Path) -> Result<Vec<Sheet>, IqlebError> {
    Ok(census(path, &Budget::for_conversion(path))?
        .candidates
        .into_iter()
        .map(|name| Sheet {
            name,
            kind: SheetKind::Worksheet,
            hidden: false,
        })
        .collect())
}

pub(crate) fn resolve(path: &Path, selector: Option<&SheetSelector>) -> Result<String, IqlebError> {
    choose(
        path,
        &census(path, &Budget::for_conversion(path))?,
        selector,
    )
}

fn choose(
    path: &Path,
    found: &Census,
    selector: Option<&SheetSelector>,
) -> Result<String, IqlebError> {
    if found.candidates.is_empty() {
        return Err(refused(
            path,
            "it has no element below the root to read as a record",
        ));
    }
    match selector {
        None | Some(SheetSelector::All) => {
            let mut names = found.root_children.iter();
            match (names.next(), names.next()) {
                (Some(only), None) => Ok(only.clone()),
                _ => Err(refused(
                    path,
                    format!(
                        "the root's children are not all the same element, so name the record element with --record. It holds: {}",
                        listing(&found.candidates)
                    ),
                )),
            }
        }
        Some(selector) => {
            resolve_table(&found.candidates, Some(selector)).map_err(|error| match error {
                IqlebError::TableNotFound { name, .. } => refused(
                    path,
                    format!(
                        "it has no '{name}' record element. It holds: {}",
                        listing(&found.candidates)
                    ),
                ),
                IqlebError::TableIndexOutOfRange { index, count } => refused(
                    path,
                    format!("record index {index} is out of range; it holds {count}"),
                ),
                other => other,
            })
        }
    }
}

struct Shape {
    columns: Columns,
    rows: u64,
    mixed: u64,
    empty: Vec<String>,
    more_empty: bool,
    charge: Charge,
}

fn always_empty(empty: &BTreeSet<String>, columns: &Columns) -> Vec<String> {
    let names: BTreeSet<&str> = columns
        .names
        .iter()
        .chain(empty)
        .map(String::as_str)
        .collect();
    let holds = |start: &str| {
        names
            .range(start..)
            .inspect(|_| {
                #[cfg(test)]
                STEPS.with(|steps| steps.set(steps.get() + 1));
            })
            .next()
            .is_some_and(|name| name.starts_with(start))
    };
    empty
        .iter()
        .filter(|path| {
            !holds(&format!("{path}/"))
                && !holds(&format!("{path}@"))
                && columns.index_of(path).is_none()
        })
        .cloned()
        .collect()
}

fn shape(path: &Path, record: &str, budget: &Budget) -> Result<Shape, IqlebError> {
    let mut walker = Walker::open(path, record, budget)?;
    let mut charge = budget.reserve(STAGE, 0)?;
    let mut columns = Columns::default();
    let mut rows = 0u64;
    let mut mixed = 0u64;
    while let Some(found) = walker.next_record()? {
        columns.learn(&found, path, record, &mut charge)?;
        rows += 1;
        mixed += found.mixed;
    }
    let empty = always_empty(&walker.empty, &columns);
    for name in &empty {
        charge.extend(STAGE, name_bytes(name))?;
    }
    Ok(Shape {
        columns,
        rows,
        mixed,
        empty,
        more_empty: walker.empty.len() == MAX_EMPTY,
        charge,
    })
}

struct Batches {
    walker: Walker,
    columns: Columns,
    schema: SchemaRef,
    path: PathBuf,
    budget: Budget,
    _names: Charge,
    done: bool,
}

impl Batches {
    fn batch(&mut self) -> Result<Option<RecordBatch>, IqlebError> {
        let columns = self.columns.names.len() as u64;
        let mut charge = self.budget.reserve(STAGE, columns * BUILDER_BYTES)?;
        let mut rows = Rows::new(&self.columns.lists);
        let (mut bytes, mut last) = (0, 0);
        while !rows.is_full() && bytes + ROOM_FOR_NEXT * last <= self.budget.limit() / 2 {
            let Some(Record {
                values,
                charge: _held,
                ..
            }) = self.walker.next_record()?
            else {
                self.done = true;
                break;
            };
            let text: u64 = values
                .iter()
                .filter_map(|(_, value)| value.as_ref())
                .map(|value| value.len() as u64)
                .sum();
            last = BATCH_COPIES * (text + 8 * (columns + values.len() as u64));
            charge.extend(STAGE, last)?;
            bytes += last;
            let values = values
                .into_iter()
                .filter_map(|(name, value)| self.columns.index_of(&name).map(|at| (at, value)))
                .collect();
            rows.push(values);
        }
        if rows.is_empty() {
            return Ok(None);
        }
        rows.finish(&self.schema)
            .map(Some)
            .map_err(|error| IqlebError::read(&self.path, error))
    }
}

impl Iterator for Batches {
    type Item = Result<RecordBatch, IqlebError>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.done {
            return None;
        }
        let batch = self.batch();
        self.done |= batch.is_err();
        batch.transpose()
    }
}

pub(crate) fn open(
    path: &Path,
    selector: Option<&SheetSelector>,
) -> Result<BatchSource, IqlebError> {
    open_with(path, selector, Budget::for_conversion(path))
}

fn open_with(
    path: &Path,
    selector: Option<&SheetSelector>,
    budget: Budget,
) -> Result<BatchSource, IqlebError> {
    let found = census(path, &budget)?;
    let record = choose(path, &found, selector)?;
    let shape = shape(path, &record, &budget)?;
    if shape.columns.names.is_empty() {
        return Err(refused(
            path,
            format!("the '{record}' records carry no attributes, text or child elements to read"),
        ));
    }
    let schema = shape.columns.schema();
    crate::types::check_duplicate_fields(schema.fields(), InputFormat::Xml)?;
    let note = report(&record, &shape, &found);
    let rows = shape.rows;
    let batches = Batches {
        walker: Walker::open(path, &record, &budget)?,
        columns: shape.columns,
        schema: schema.clone(),
        path: path.to_path_buf(),
        budget,
        _names: shape.charge,
        done: false,
    };
    Ok(BatchSource {
        schema,
        total_rows: Some(rows),
        bytes_read: None,
        batches: Box::new(batches),
        note: Some(note),
        metadata_stats: None,
    })
}

fn report(record: &str, shape: &Shape, found: &Census) -> Note {
    let lists: Vec<String> = shape
        .columns
        .names
        .iter()
        .zip(&shape.columns.lists)
        .filter(|(_, list)| **list)
        .map(|(name, _)| name.clone())
        .collect();
    let mut text = format!(
        "XML records: '{record}' elements read as {} rows with {} columns",
        group_digits(shape.rows),
        group_digits(shape.columns.names.len() as u64),
    );
    if !lists.is_empty() {
        text.push_str(&format!(
            "; {} repeated children read as list columns",
            group_digits(lists.len() as u64)
        ));
    }
    if shape.columns.missing > 0 {
        text.push_str(&format!(
            "; missing children or attributes in repeated elements: {}. Their columns omit these positions",
            group_digits(shape.columns.missing)
        ));
    }
    if shape.mixed > 0 {
        text.push_str(&format!(
            "; {} elements with mixed content kept their own text, joined with spaces, and their child elements as separate columns",
            group_digits(shape.mixed)
        ));
    }
    if !found.root_values.is_empty() && found.root != record {
        text.push_str(&format!(
            "; not in the output: {} values of the root element '{}', {}",
            found.root_values.len(),
            found.root,
            bounded_names(found.root_values.iter().map(String::as_str))
        ));
    }
    if !shape.empty.is_empty() {
        text.push_str(&format!(
            "; empty in every record and not in the output: {}{} elements, {}",
            if shape.more_empty { "at least " } else { "" },
            group_digits(shape.empty.len() as u64),
            bounded_names(shape.empty.iter().map(String::as_str))
        ));
    }
    if !found.namespaces.is_empty() {
        text.push_str(&format!(
            "; {} namespace declarations are reported, not resolved: {}",
            group_digits(found.namespaces.len() as u64),
            found.namespaces.join(", ")
        ));
    }
    let mut note = Note::new(
        text,
        NoteDetail {
            columns: lists,
            count: Some(shape.mixed),
            ..NoteDetail::new(NoteKind::StatisticalFileReport)
        },
    );
    if shape.columns.missing > 0 {
        note.more.push(NoteDetail {
            columns: shape
                .columns
                .names
                .iter()
                .enumerate()
                .filter(|(at, _)| shape.columns.affected.contains(at))
                .map(|(_, name)| name.clone())
                .collect(),
            count: Some(shape.columns.missing),
            ..NoteDetail::new(NoteKind::ValueDetailLost)
        });
    }
    note
}
