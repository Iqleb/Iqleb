use std::path::Path;

use super::{group_digits, MAX_EXCEL_COLUMNS, MAX_EXCEL_ROWS};
use crate::{Detail, IqlebError, Ours};

pub(super) fn reject_unaddressable_ref(
    path: &Path,
    sheet: &str,
    dim: &str,
) -> Result<(), IqlebError> {
    let Some(reason) = unaddressable_reason(dim) else {
        return Ok(());
    };
    let detail = if reason == "whose last cell precedes its first" {
        Ours::DimensionReversed {
            sheet: sheet.to_string(),
            dim: dim.to_string(),
        }
    } else {
        Ours::DimensionOutsideGrid {
            sheet: sheet.to_string(),
            dim: dim.to_string(),
            columns: group_digits(MAX_EXCEL_COLUMNS),
            rows: group_digits(u64::from(MAX_EXCEL_ROWS)),
        }
    };
    Err(IqlebError::InvalidData {
        path: path.display().to_string(),
        expected: Detail::ours(Ours::ExcelWritableSpreadsheet),
        detail: Detail::ours(detail),
    })
}

pub(super) fn unaddressable_reason(dim: &str) -> Option<String> {
    let (first, last) = match dim.split_once(':') {
        Some((a, b)) => (a, b),
        None => (dim, dim),
    };
    let (c1, r1) = parse_cell_clamped(first.trim())?;
    let (c2, r2) = parse_cell_clamped(last.trim())?;

    if [c1, c2].iter().any(|c| *c > MAX_EXCEL_COLUMNS)
        || [r1, r2].iter().any(|r| *r > u64::from(MAX_EXCEL_ROWS))
    {
        return Some(format!(
            "which names a cell outside Excel's {} × {} grid",
            group_digits(MAX_EXCEL_COLUMNS),
            group_digits(u64::from(MAX_EXCEL_ROWS)),
        ));
    }
    (c2 < c1 || r2 < r1).then(|| "whose last cell precedes its first".to_string())
}

fn parse_cell_clamped(cell: &str) -> Option<(u64, u64)> {
    let split = cell.find(|c: char| c.is_ascii_digit())?;
    let (letters, digits) = cell.split_at(split);
    if letters.is_empty() || !letters.bytes().all(|b| b.is_ascii_alphabetic()) {
        return None;
    }
    if !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let col = column_to_number(letters).unwrap_or(u64::MAX);
    let row = digits.parse::<u64>().unwrap_or(u64::MAX);
    (row > 0).then_some((col, row))
}

pub(super) fn dimension_ref(sheet_xml: &str) -> Option<String> {
    let tag = element_tags(sheet_xml, "<dimension").next()?;
    attr(tag, "ref").map(str::to_owned)
}

#[cfg(test)]
thread_local! {
    pub(super) static SCAN_STEPS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
fn charge(steps: usize) {
    SCAN_STEPS.with(|total| total.set(total.get() + steps));
}

pub(crate) fn element_tags<'a>(xml: &'a str, open: &'a str) -> impl Iterator<Item = &'a str> {
    xml.match_indices(open).filter_map(move |(start, _)| {
        let after = &xml[start + open.len()..];
        let end = after.find(['<', '>']);
        #[cfg(test)]
        charge(end.unwrap_or(after.len()) + 1);
        end.filter(|end| after.as_bytes()[*end] == b'>')
            .map(|end| &after[..end])
    })
}

pub(crate) fn attr<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let mut search = 0;
    while let Some(rel) = tag[search..].find(name) {
        let at = search + rel;
        #[cfg(test)]
        charge(rel + 1);
        let before_ok = at == 0 || tag.as_bytes()[at - 1].is_ascii_whitespace();
        let rest = &tag[at + name.len()..];
        if before_ok {
            if let Some(after_eq) = rest.strip_prefix("=\"") {
                return after_eq.find('"').map(|end| &after_eq[..end]);
            }
        }
        search = at + name.len();
    }
    None
}

pub(super) fn parse_ref(dim: &str) -> Option<(u64, u64)> {
    let (first, last) = match dim.split_once(':') {
        Some((a, b)) => (a, b),
        None => (dim, dim),
    };
    let (c1, r1) = parse_cell(first.trim())?;
    let (c2, r2) = parse_cell(last.trim())?;
    let cols = c1.max(c2) - c1.min(c2) + 1;
    let rows = r1.max(r2) - r1.min(r2) + 1;
    Some((rows, cols))
}

pub(super) fn parse_cell(cell: &str) -> Option<(u64, u64)> {
    let split = cell.find(|c: char| c.is_ascii_digit())?;
    let (letters, digits) = cell.split_at(split);
    let col = column_to_number(letters)?;
    let row: u64 = digits.parse().ok()?;
    (row > 0).then_some((col, row))
}

pub(crate) fn column_to_number(letters: &str) -> Option<u64> {
    if letters.is_empty() {
        return None;
    }
    let mut n: u64 = 0;
    for b in letters.bytes() {
        let d = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a',
            _ => return None,
        };
        n = n.checked_mul(26)?.checked_add(d as u64 + 1)?;
    }
    Some(n)
}
