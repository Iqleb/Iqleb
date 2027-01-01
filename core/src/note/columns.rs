use super::{listed_counts, Note, NoteDetail, NoteKind};

pub(crate) fn counted_columns_note(
    affected: Vec<(String, u64)>,
    kind: NoteKind,
    text: impl FnOnce(u64, &str) -> String,
) -> Option<Note> {
    if affected.is_empty() {
        return None;
    }
    let total = affected.iter().map(|(_, count)| count).sum();
    Some(Note::new(
        text(total, &listed_counts(&affected)),
        NoteDetail {
            columns: affected.into_iter().map(|(column, _)| column).collect(),
            count: Some(total),
            ..NoteDetail::new(kind)
        },
    ))
}
