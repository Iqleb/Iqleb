use std::collections::HashSet;
use std::path::Path;

use super::columns::{text, Cell, Kind};
use super::components::{Component, LeftOut, Shape};
use super::lines::Property;
use super::stream::{self, scan_line_heads};
use super::text::unescape;
use crate::detail::Detail;
use crate::format::{Sheet, SheetKind, SheetSelector};
use crate::inspect::bounded_names;
use crate::read::BatchSource;
use crate::{IqlebError, Note, NoteDetail, NoteKind};

const SPEC: &[(&str, Kind)] = &[
    ("uid", Kind::Text),
    ("recurrence_id", Kind::Text),
    ("summary", Kind::Text),
    ("start", Kind::Text),
    ("start_tzid", Kind::Text),
    ("end", Kind::Text),
    ("end_tzid", Kind::Text),
    ("duration", Kind::Text),
    ("location", Kind::Text),
    ("description", Kind::Text),
    ("status", Kind::Text),
    ("recurrence_rule", Kind::Text),
    ("attendees", Kind::List),
    ("other", Kind::Text),
];

const COLUMN_PROPERTIES: [&str; 10] = [
    "UID",
    "RECURRENCE-ID",
    "SUMMARY",
    "DTSTART",
    "DTEND",
    "DURATION",
    "LOCATION",
    "DESCRIPTION",
    "STATUS",
    "RRULE",
];

const TABLES: [(&str, &str); 3] = [
    ("events", "VEVENT"),
    ("todos", "VTODO"),
    ("journals", "VJOURNAL"),
];

const WANTED: &[&str] = &["VEVENT", "VTODO", "VJOURNAL"];

fn shape() -> Shape {
    Shape {
        root: "VCALENDAR",
        target_depth: 2,
        wanted: WANTED,
        reference: &["VTIMEZONE"],
        binary: &[],
        keeps_nested: false,
    }
}

fn left_out(path: &Path, table: Option<&str>) -> Result<Option<Note>, IqlebError> {
    let LeftOut { count, names } = stream::left_out(path, shape(), table)?;
    Ok((count > 0).then(|| {
        Note::new(
            format!(
                "Left out {count} calendar part{} no column: {}",
                if count == 1 {
                    " that has"
                } else {
                    "s that have"
                },
                bounded_names(names.iter().map(String::as_str))
            ),
            NoteDetail {
                count: Some(count),
                ..NoteDetail::new(NoteKind::CalendarPartsDropped)
            },
        )
    }))
}

fn present(path: &Path) -> Result<Vec<&'static str>, IqlebError> {
    let mut found = [false; 3];
    scan_line_heads(path, |head| {
        for (at, (_, kind)) in TABLES.iter().enumerate() {
            let begin = format!("BEGIN:{kind}");
            if head.len() >= begin.len()
                && head[..begin.len()].eq_ignore_ascii_case(begin.as_bytes())
                && head[begin.len()..].iter().all(u8::is_ascii_whitespace)
            {
                found[at] = true;
            }
        }
    })?;
    let names: Vec<&'static str> = TABLES
        .iter()
        .zip(found)
        .filter_map(|((name, _), here)| here.then_some(*name))
        .collect();
    Ok(if names.is_empty() {
        vec!["events"]
    } else {
        names
    })
}

pub(crate) fn table_names(path: &Path) -> Result<Vec<Sheet>, IqlebError> {
    Ok(present(path)?
        .into_iter()
        .map(|name| Sheet {
            name: name.to_owned(),
            kind: SheetKind::Worksheet,
            hidden: false,
        })
        .collect())
}

pub(crate) fn resolve(path: &Path, selector: Option<&SheetSelector>) -> Result<String, IqlebError> {
    choose(path, &present(path)?, selector)
}

fn choose(
    path: &Path,
    present: &[&str],
    selector: Option<&SheetSelector>,
) -> Result<String, IqlebError> {
    let names: Vec<String> = present.iter().map(|name| (*name).to_owned()).collect();
    let table =
        crate::read::sqlite::resolve_table(&names, selector).map_err(|error| match error {
            IqlebError::TableNotFound { name, available } => IqlebError::read_detail(
                path,
                Detail::people_refused(format!("it has no '{name}' table. It holds: {available}")),
            ),
            IqlebError::TableIndexOutOfRange { index, count } => IqlebError::read_detail(
                path,
                Detail::people_refused(format!(
                    "table index {index} is out of range; it holds {count}"
                )),
            ),
            other => other,
        })?;
    Ok(table)
}

pub(crate) fn open(
    path: &Path,
    selector: Option<&SheetSelector>,
) -> Result<BatchSource, IqlebError> {
    let present = present(path)?;
    let table = choose(path, &present, selector)?;
    let left_out = selector.map_or(present.len() - 1, |_| 0);
    let source = open_table(path, &table)?;
    Ok(BatchSource {
        note: Note::combine(
            source
                .note
                .into_iter()
                .chain(Note::sheet_chosen(&table, left_out, "table"))
                .collect(),
        ),
        ..source
    })
}

fn open_table(path: &Path, table: &str) -> Result<BatchSource, IqlebError> {
    let kind = TABLES
        .iter()
        .find(|(name, _)| *name == table)
        .map(|(_, kind)| (*kind).to_owned());
    let note = left_out(path, kind.as_deref())?;
    stream::open(path, shape(), SPEC, kind, row, note)
}

fn first<'a>(component: &'a Component, name: &str) -> Option<&'a Property> {
    component
        .props
        .iter()
        .find(|property| property.name == name)
}

fn moment(value: &str) -> String {
    let value = value.trim();
    let digits = |range: std::ops::Range<usize>| {
        value
            .get(range)
            .filter(|part| part.bytes().all(|b| b.is_ascii_digit()))
    };
    let (Some(year), Some(month), Some(day)) = (digits(0..4), digits(4..6), digits(6..8)) else {
        return value.to_owned();
    };
    let date = format!("{year}-{month}-{day}");
    match value.len() {
        8 => date,
        15 | 16 if value.as_bytes()[8] == b'T' => {
            match (digits(9..11), digits(11..13), digits(13..15)) {
                (Some(hour), Some(minute), Some(second))
                    if value.len() == 15 || value.ends_with('Z') =>
                {
                    format!("{date}T{hour}:{minute}:{second}{}", &value[15..])
                }
                _ => value.to_owned(),
            }
        }
        _ => value.to_owned(),
    }
}

fn row(component: &Component) -> Vec<Cell> {
    let value = |name: &str| first(component, name).map_or_else(String::new, |p| p.value.clone());
    let unescaped = |name: &str| unescape(&value(name));
    let tzid = |name: &str| {
        first(component, name)
            .and_then(|property| property.param("TZID"))
            .unwrap_or_default()
            .to_owned()
    };
    let (end_name, end_value) = match first(component, "DTEND") {
        Some(_) => ("DTEND", value("DTEND")),
        None => ("DUE", value("DUE")),
    };
    let mut seen = HashSet::new();
    let other: Vec<String> = component
        .props
        .iter()
        .filter(|property| {
            let name = property.name.as_str();
            let has_column = COLUMN_PROPERTIES.contains(&name) || name == end_name;
            name != "ATTENDEE" && (!has_column || !seen.insert(name))
        })
        .map(Property::as_line)
        .collect();
    let attendees: Vec<String> = component
        .props
        .iter()
        .filter(|property| property.name == "ATTENDEE")
        .map(|property| {
            let address = property.value.trim();
            address
                .get(..7)
                .filter(|prefix| prefix.eq_ignore_ascii_case("mailto:"))
                .map_or(address, |_| &address[7..])
                .to_owned()
        })
        .filter(|address| !address.is_empty())
        .collect();
    vec![
        text(unescaped("UID")),
        text(value("RECURRENCE-ID").trim()),
        text(unescaped("SUMMARY")),
        text(moment(&value("DTSTART"))),
        text(tzid("DTSTART")),
        text(moment(&end_value)),
        text(tzid(end_name)),
        text(value("DURATION").trim()),
        text(unescaped("LOCATION")),
        text(unescaped("DESCRIPTION")),
        text(value("STATUS").trim()),
        text(value("RRULE")),
        if attendees.is_empty() {
            Cell::Null
        } else {
            Cell::List(attendees)
        },
        text(other.join("\n")),
    ]
}
