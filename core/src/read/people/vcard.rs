use std::path::Path;

use super::columns::{text, Cell, Kind};
use super::components::{Component, Shape};
use super::stream::{self, scan_line_heads};
use super::text::{split_unescaped, unescape};
use crate::read::BatchSource;
use crate::{IqlebError, Note, NoteDetail, NoteKind};

const SPEC: &[(&str, Kind)] = &[
    ("full_name", Kind::Text),
    ("family_name", Kind::Text),
    ("given_name", Kind::Text),
    ("additional_names", Kind::Text),
    ("honorific_prefixes", Kind::Text),
    ("honorific_suffixes", Kind::Text),
    ("emails", Kind::List),
    ("telephones", Kind::List),
    ("organization", Kind::Text),
    ("title", Kind::Text),
    ("addresses", Kind::List),
    ("urls", Kind::List),
    ("note", Kind::Text),
    ("birthday", Kind::Text),
    ("other", Kind::Text),
];

const SHAPE: Shape = Shape {
    root: "VCARD",
    target_depth: 1,
    wanted: &["VCARD"],
    reference: &[],
    binary: &["PHOTO", "LOGO", "SOUND", "KEY"],
    keeps_nested: true,
};

const NAME_PARTS: usize = 5;

const BINARY_NAMES: [&[u8]; 4] = [b"PHOTO", b"LOGO", b"SOUND", b"KEY"];

fn is_binary_head(head: &[u8]) -> bool {
    let start = head
        .iter()
        .position(|&b| b == b'.')
        .filter(|&dot| {
            head[..dot]
                .iter()
                .all(|b| b.is_ascii_alphanumeric() || *b == b'-')
        })
        .map_or(0, |dot| dot + 1);
    let rest = &head[start..];
    let end = rest
        .iter()
        .position(|&b| b == b';' || b == b':')
        .unwrap_or(rest.len());
    end < rest.len()
        && BINARY_NAMES
            .iter()
            .any(|name| rest[..end].eq_ignore_ascii_case(name))
}

pub(crate) fn open(path: &Path) -> Result<BatchSource, IqlebError> {
    let mut binary = 0u64;
    scan_line_heads(path, |head| binary += u64::from(is_binary_head(head)))?;
    let note = (binary > 0).then(|| {
        Note::new(
            format!(
                "Did not carry {binary} embedded photo, logo, sound or key propert{}",
                if binary == 1 { "y" } else { "ies" }
            ),
            NoteDetail {
                count: Some(binary),
                ..NoteDetail::new(NoteKind::EmbeddedBinaryNotCarried)
            },
        )
    });
    stream::open(path, SHAPE, SPEC, None, row, note)
}

fn components(value: &str) -> Vec<String> {
    split_unescaped(value, ';')
        .into_iter()
        .map(unescape)
        .collect()
}

fn address(value: &str) -> String {
    components(value)
        .into_iter()
        .filter(|part| !part.trim().is_empty())
        .collect::<Vec<_>>()
        .join(", ")
}

fn fill(slot: &mut Option<String>, value: String) -> bool {
    let free = slot.is_none() && !value.is_empty();
    if free {
        *slot = Some(value);
    }
    free
}

fn add(list: &mut Vec<String>, value: String) -> bool {
    let holds = !value.is_empty();
    if holds {
        list.push(value);
    }
    holds
}

fn row(component: &Component) -> Vec<Cell> {
    let mut full_name = None;
    let mut name: Option<Vec<String>> = None;
    let mut emails = Vec::new();
    let mut telephones = Vec::new();
    let mut organization = None;
    let mut title = None;
    let mut addresses = Vec::new();
    let mut urls = Vec::new();
    let mut note = None;
    let mut birthday = None;
    let mut other = Vec::new();
    let mut nested = 0;
    for property in component.props.iter().filter(|property| !property.binary) {
        let value = property.value.as_str();
        nested += usize::from(property.name == "BEGIN");
        let held = nested == 0
            && match property.name.as_str() {
                "FN" => fill(&mut full_name, unescape(value)),
                "N" if name.is_none() => {
                    let parts = components(value);
                    let fits = parts.iter().skip(NAME_PARTS).all(String::is_empty);
                    name = Some(parts);
                    fits
                }
                "EMAIL" => add(&mut emails, unescape(value)),
                "TEL" => add(&mut telephones, unescape(value)),
                "ORG" => fill(
                    &mut organization,
                    components(value)
                        .into_iter()
                        .filter(|part| !part.is_empty())
                        .collect::<Vec<_>>()
                        .join("; "),
                ),
                "TITLE" => fill(&mut title, unescape(value)),
                "ADR" => add(&mut addresses, address(value)),
                "URL" => add(&mut urls, unescape(value)),
                "NOTE" => fill(&mut note, unescape(value)),
                "BDAY" => fill(&mut birthday, value.trim().to_owned()),
                _ => false,
            };
        nested -= usize::from(property.name == "END");
        if !held || property.has_detail() {
            other.push(property.as_line());
        }
    }
    let part = |at: usize| {
        text(
            name.as_ref()
                .and_then(|parts| parts.get(at))
                .cloned()
                .unwrap_or_default(),
        )
    };
    let list = |values: Vec<String>| {
        if values.is_empty() {
            Cell::Null
        } else {
            Cell::List(values)
        }
    };
    vec![
        text(full_name.unwrap_or_default()),
        part(0),
        part(1),
        part(2),
        part(3),
        part(4),
        list(emails),
        list(telephones),
        text(organization.unwrap_or_default()),
        text(title.unwrap_or_default()),
        list(addresses),
        list(urls),
        text(note.unwrap_or_default()),
        text(birthday.unwrap_or_default()),
        text(other.join("\n")),
    ]
}
