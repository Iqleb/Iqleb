use crate::detail::{Detail, Ours};
use crate::format::{Sheet, SheetKind};
use crate::{read, IqlebError};
use std::path::Path;

pub(super) const LISTED_SHEETS_PER_KIND: usize = 3;
pub(super) const LISTED_SHEET_NAME_CHARS: usize = 64;

pub fn no_tables_error(input: &Path) -> IqlebError {
    no_readable_tables_error(input, &read::sqlite::unavailable_tables(input))
}

pub(crate) fn no_readable_tables_error(
    input: &Path,
    unavailable: &[(String, String)],
) -> IqlebError {
    let detail = if unavailable.is_empty() {
        " — the database has no tables, and views aren't converted".to_string()
    } else {
        let mut reasons = unavailable
            .iter()
            .take(LISTED_SHEETS_PER_KIND)
            .map(|(table, module)| {
                format!(
                    "'{table}' needs the SQLite module '{module}', which this build of Iqleb doesn't include"
                )
            })
            .collect::<Vec<_>>()
            .join("; ");
        if unavailable.len() > LISTED_SHEETS_PER_KIND {
            reasons.push_str(&format!(
                "; and {} more",
                unavailable.len() - LISTED_SHEETS_PER_KIND
            ));
        }
        format!(
            " — the database has no tables Iqleb can read, and views aren't converted ({reasons})"
        )
    };
    IqlebError::EmptyInput {
        path: input.display().to_string(),
        detail: Detail::sqlite_refused(detail),
    }
}

pub fn no_cell_sheets_error(input: &Path, sheets: &[Sheet]) -> Option<IqlebError> {
    if sheets.is_empty() || sheets.iter().any(|sheet| sheet.kind.holds_cells()) {
        return None;
    }
    let described: Vec<String> = [SheetKind::Chart, SheetKind::Dialog, SheetKind::Macro]
        .into_iter()
        .filter_map(|kind| {
            let names: Vec<&str> = sheets
                .iter()
                .filter(|sheet| sheet.kind == kind)
                .map(|sheet| sheet.name.as_str())
                .collect();
            let list = bounded_names(names.iter().copied());
            let noun = if names.len() == 1 { "sheet" } else { "sheets" };
            (!names.is_empty()).then(|| format!("{} {} {noun} ({list})", names.len(), kind.label()))
        })
        .collect();
    Some(IqlebError::EmptyInput {
        path: input.display().to_string(),
        detail: Detail::ours(Ours::NoSheetHoldsCells {
            sheets: described.join(", "),
        }),
    })
}

#[doc(hidden)]
pub fn bounded_names<'a>(names: impl ExactSizeIterator<Item = &'a str>) -> String {
    let total = names.len();
    let mut list = names
        .take(LISTED_SHEETS_PER_KIND)
        .map(shortened_sheet_name)
        .collect::<Vec<_>>()
        .join(", ");
    if total > LISTED_SHEETS_PER_KIND {
        list.push_str(&format!(" and {} more", total - LISTED_SHEETS_PER_KIND));
    }
    list
}

pub(crate) fn available_names<'a>(
    names: impl ExactSizeIterator<Item = &'a str>,
    list_flag: &str,
) -> String {
    let truncated = names.len() > LISTED_SHEETS_PER_KIND;
    let mut list = bounded_names(names);
    if truncated {
        list.push_str(&format!(
            " ('iqleb inspect <file> {list_flag}' lists them all on the command line)"
        ));
    }
    list
}

fn shortened_sheet_name(name: &str) -> String {
    if name.chars().count() <= LISTED_SHEET_NAME_CHARS {
        return name.to_string();
    }
    name.chars()
        .take(LISTED_SHEET_NAME_CHARS)
        .chain(std::iter::once('…'))
        .collect()
}
