use std::collections::{HashMap, HashSet};

use serde_json::Value;

use super::{names, Tally};

pub(super) fn text_of(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        other => other.to_string(),
    }
}

fn allowed(c: char) -> bool {
    matches!(c, '\t' | '\n' | '\r')
        || ('\u{20}'..='\u{D7FF}').contains(&c)
        || ('\u{E000}'..='\u{FFFD}').contains(&c)
        || c >= '\u{10000}'
}

pub(super) fn escape(text: &str, tally: &mut Tally) -> String {
    let mut out = String::new();
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\r' => out.push_str("&#13;"),
            c if allowed(c) => out.push(c),
            _ => tally.dropped_text += 1,
        }
    }
    out
}

pub(super) fn attribute(text: &str, tally: &mut Tally) -> String {
    escape(text, tally)
        .replace('\n', "&#10;")
        .replace('\t', "&#9;")
}

fn element_name(name: &str) -> String {
    let mut out: String = name
        .chars()
        .map(|c| if names::continues(c) { c } else { '_' })
        .collect();
    if !out.starts_with(names::starts) {
        out.insert(0, '_');
    }
    out
}

struct Changed {
    element: String,
    written: bool,
}

pub(super) struct ElementNames(HashMap<String, Changed>);

impl ElementNames {
    pub(super) fn new<'a>(columns: impl Iterator<Item = &'a String>) -> Self {
        let (kept, changed): (Vec<_>, Vec<_>) = columns
            .map(|column| (column, element_name(column)))
            .partition(|(column, element)| *column == element);
        let mut taken: HashSet<String> = kept.into_iter().map(|(_, element)| element).collect();
        let mut last: HashMap<String, usize> = HashMap::new();
        let mut names = HashMap::new();
        for (column, base) in changed {
            let mut element = base.clone();
            let number = last.entry(base.clone()).or_insert(1);
            while !taken.insert(element.clone()) {
                *number += 1;
                element = format!("{base}_{number}");
            }
            names.insert(
                column.clone(),
                Changed {
                    element,
                    written: false,
                },
            );
        }
        Self(names)
    }

    pub(super) fn write<'a>(&'a mut self, column: &'a str) -> &'a str {
        match self.0.get_mut(column) {
            Some(changed) => {
                changed.written = true;
                &changed.element
            }
            None => column,
        }
    }

    pub(super) fn written(&self) -> u64 {
        self.0.values().filter(|changed| changed.written).count() as u64
    }
}

pub(super) fn number(value: f64) -> String {
    value.to_string()
}
