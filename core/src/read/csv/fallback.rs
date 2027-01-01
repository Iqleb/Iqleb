use std::collections::HashMap;
use std::path::Path;

use super::late_columns::LateColumns;
use super::line_scan::start_lines_of_records;
use super::lookup;
use crate::format::{CsvOptions, InputFormat};
use crate::note::{Note, NoteDetail, NoteKind};

pub(crate) fn fallback_notes(
    (path, format): (&Path, InputFormat),
    csv: &CsvOptions,
    late: &LateColumns,
) -> Vec<Note> {
    let LateColumns {
        forced,
        markers,
        lines,
        positions,
        ..
    } = late;
    let mut requested = HashMap::new();
    for (name, column_type) in &csv.column_types {
        requested.entry(name.as_str()).or_insert(column_type);
    }
    let (declared, inferred): (Vec<&String>, Vec<&String>) = forced
        .iter()
        .partition(|c| lookup(&requested, &c.as_str()).is_some());
    let markers: Vec<(String, String)> = markers
        .iter()
        .filter(|(column, _)| lookup(&requested, &column.as_str()).is_none())
        .cloned()
        .collect();
    let mut inferred: Vec<String> = inferred.into_iter().cloned().collect();
    inferred.sort_by_key(|c| positions.get(c).copied().unwrap_or(usize::MAX));
    let starts: HashMap<u64, u64> = start_lines_of_records(
        path,
        format,
        csv,
        &lines.iter().map(|(_, record)| *record).collect::<Vec<_>>(),
    )
    .unwrap_or_default()
    .into_iter()
    .collect();
    let mut first_record = HashMap::new();
    for (column, record) in lines {
        first_record.entry(column.as_str()).or_insert(*record);
    }
    let generic =
        (!inferred.is_empty()).then(|| crate::convert::recovery_note(&inferred, &markers));
    generic
        .into_iter()
        .chain(declared.into_iter().map(|column| {
            let requested = lookup(&requested, &column.as_str()).expect("declared column");
            let line = lookup(&first_record, &column.as_str())
                .map(|record| lookup(&starts, record).copied().unwrap_or(*record));
            let at = line.map_or(String::new(), |l| format!(" at line {l}"));
            Note::new(
                format!(
                    "Read column '{column}' as text — it was declared {}, but a value{at} does not fit that type, so every value of the column is kept as the text in the file.",
                    requested.label()
                ),
                NoteDetail {
                    key: Some(requested.label().to_owned()),
                    columns: vec![column.clone()],
                    count: line,
                    ..NoteDetail::new(NoteKind::DeclaredTypeFallback)
                },
            )
        }))
        .collect()
}
