use crate::note::{listed, quoted, Note, NoteDetail, NoteKind};
use crate::read;

pub(crate) fn recovery_note(columns: &[String], markers: &[(String, String)]) -> Note {
    let list = listed(columns.iter().map(|c| quoted(c)), ", ");
    let word = if columns.len() == 1 {
        "column"
    } else {
        "columns"
    };
    let marker_hint = if markers.is_empty() {
        String::new()
    } else {
        let names = listed(
            markers
                .iter()
                .map(|(column, value)| format!("'{value}' in column {}", quoted(column))),
            ", ",
        );
        format!(
            " Missing-value markers among the rejected values: {names}. Iqleb keeps markers as \
             text instead of reading them as null; to get a typed column, empty those cells or \
             remove the markers in the program that wrote the file."
        )
    };
    Note::new(
        format!(
            "Read {word} {list} as text — a value past the {}-row inference sample didn't match \
             the type inferred from it.{marker_hint}",
            read::INFER_SAMPLE_ROWS
        ),
        NoteDetail {
            columns: columns.to_vec(),
            count: Some(read::INFER_SAMPLE_ROWS as u64),
            ..NoteDetail::new(NoteKind::TypeRecovery)
        },
    )
}
