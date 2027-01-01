use arrow::datatypes::Schema;
use std::path::Path;

use crate::error::bounded_name;
use crate::{Detail, IqlebError, Ours};

const LISTED_NAMES: usize = 3;
const CLOSE_EDITS: usize = 2;
const COMPARED_CHARS: usize = 64;

pub(crate) fn find_split_column(
    schema: &Schema,
    column: &str,
    input: &Path,
) -> Result<usize, IqlebError> {
    let names: Vec<&str> = schema.fields().iter().map(|f| f.name().as_str()).collect();
    let by_name = names.iter().position(|name| *name == column);
    let by_index = || {
        column
            .bytes()
            .all(|b| b.is_ascii_digit())
            .then(|| column.parse().ok())
            .flatten()
            .filter(|index| *index < names.len())
    };
    by_name.or_else(by_index).ok_or_else(|| {
        let mut available: Vec<String> = names
            .iter()
            .take(LISTED_NAMES)
            .map(|name| format!("'{}'", bounded_name(name)))
            .collect();
        if names.len() > LISTED_NAMES {
            available.push("…".to_string());
        }
        IqlebError::read_detail(
            input,
            Detail::ours(Ours::SplitColumnNotFound {
                column: bounded_name(column),
                available: available.join(", "),
                closest: closest(&names, column).map(bounded_name),
            }),
        )
    })
}

fn closest<'a>(names: &[&'a str], column: &str) -> Option<&'a str> {
    let plain = |text: &str| -> Vec<char> {
        text.trim()
            .to_lowercase()
            .chars()
            .take(COMPARED_CHARS)
            .collect()
    };
    let wanted = plain(column);
    names
        .iter()
        .map(|name| (edits(&plain(name), &wanted), *name))
        .filter(|(edits, _)| *edits <= CLOSE_EDITS && 2 * edits <= wanted.len())
        .min_by_key(|(edits, _)| *edits)
        .map(|(_, name)| name)
}

fn edits(from: &[char], to: &[char]) -> usize {
    if from.len().abs_diff(to.len()) > CLOSE_EDITS {
        return usize::MAX;
    }
    let mut row: [usize; COMPARED_CHARS + 1] = std::array::from_fn(|at| at);
    for (at, c) in from.iter().enumerate() {
        let mut diagonal = row[0];
        row[0] = at + 1;
        for (index, wanted) in to.iter().enumerate() {
            let substituted = diagonal + usize::from(c != wanted);
            diagonal = row[index + 1];
            row[index + 1] = substituted.min(diagonal + 1).min(row[index] + 1);
        }
    }
    row[to.len()]
}
