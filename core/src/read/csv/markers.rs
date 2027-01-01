use arrow::datatypes::DataType;

use super::strict::{rejects, strict_date, strict_float, strict_timestamp};
use crate::note::{quoted, Note, NoteDetail, NoteKind};

pub(crate) const MISSING_MARKERS: [&str; 9] = [
    "NA", "N/A", "n/a", "NULL", "null", "#N/A", "#NA", "#N/A N/A", "1.#QNAN",
];
const LISTED_MARKERS: usize = 5;

pub(super) fn is_missing_marker(cell: &str) -> bool {
    MISSING_MARKERS.contains(&cell)
}

#[derive(Clone)]
pub(super) struct MarkerScan {
    markers: Vec<String>,
    typed: bool,
    numeric: bool,
    boolean: bool,
    date: bool,
    timestamp: bool,
}

impl Default for MarkerScan {
    fn default() -> Self {
        Self {
            markers: Vec::new(),
            typed: false,
            numeric: true,
            boolean: true,
            date: true,
            timestamp: true,
        }
    }
}

impl MarkerScan {
    pub(super) fn observe(&mut self, cell: &str, bare: bool) {
        if !(self.numeric || self.boolean || self.date || self.timestamp) {
            return;
        }
        if is_missing_marker(cell) {
            if self.markers.len() <= LISTED_MARKERS && !self.markers.iter().any(|m| m == cell) {
                self.markers.push(cell.to_owned());
            }
            return;
        }
        self.typed = true;
        self.numeric &= bare && strict_float(cell).is_some();
        self.boolean &= !rejects(&DataType::Boolean, cell);
        self.date &= strict_date(cell).is_some();
        self.timestamp &= strict_timestamp(cell).is_some();
    }

    pub(super) fn note(&self, column: &str) -> Option<Note> {
        if self.markers.is_empty() || !self.typed {
            return None;
        }
        let rest = [
            (self.numeric, "numbers"),
            (self.boolean, "booleans"),
            (self.date, "dates"),
            (self.timestamp, "timestamps"),
        ]
        .into_iter()
        .find_map(|(holds, name)| holds.then_some(name))?;
        let shown = quoted(column);
        let listed = self.markers.len().min(LISTED_MARKERS);
        let names = self.markers[..listed]
            .iter()
            .map(|m| format!("'{m}'"))
            .collect::<Vec<_>>()
            .join(", ");
        let (noun, more) = match (listed, self.markers.len() > listed) {
            (1, _) => ("marker", ""),
            (_, false) => ("markers", ""),
            _ => ("markers", " and others"),
        };
        Some(Note::new(
            format!(
                "Read column {shown} as text — its other values are {rest}, but it holds the missing-value {noun} {names}{more}, which Iqleb keeps as text instead of reading as null. To get a typed column, empty those cells or remove the markers in the program that wrote the file."
            ),
            NoteDetail {
                columns: vec![column.to_owned()],
                count: Some(listed as u64),
                ..NoteDetail::new(NoteKind::MissingMarkersAsText)
            },
        ))
    }
}
