use std::collections::HashSet;

use super::MAX_SHEETS;

const MAX_UNITS: usize = 31;

pub(crate) fn split_sheet_names(values: Option<Vec<String>>, groups: &[usize]) -> Vec<String> {
    match values {
        Some(values) if !values.is_empty() => sheet_names(&values, groups),
        _ => (1..=MAX_SHEETS).map(|n| format!("Sheet{n}")).collect(),
    }
}

pub(super) fn sheet_names(values: &[String], groups: &[usize]) -> Vec<String> {
    let labels: Vec<String> = values.iter().map(|value| label(value)).collect();
    let mut taken = HashSet::new();
    let mut firsts: Vec<String> = labels
        .iter()
        .map(|label| free_name(label, &mut taken))
        .collect();
    groups
        .iter()
        .map(|group| match std::mem::take(&mut firsts[*group]) {
            used if used.is_empty() => free_name(&labels[*group], &mut taken),
            first => first,
        })
        .collect()
}

fn label(value: &str) -> String {
    if value.is_empty() {
        return "(blank)".to_string();
    }
    if value.trim().is_empty() {
        return "(spaces)".to_string();
    }
    let allowed: String = value
        .chars()
        .take(MAX_UNITS)
        .map(|c| match c {
            '*' | '?' | ':' | '[' | ']' | '\\' | '/' | '\u{fffe}' | '\u{ffff}' => '_',
            c if c.is_control() => '_',
            c => c,
        })
        .collect();
    let mut name = cut(&allowed, MAX_UNITS).to_string();
    if name.starts_with('\'') {
        name.replace_range(..1, "_");
    }
    if name.ends_with('\'') {
        name.replace_range(name.len() - 1.., "_");
    }
    if name.eq_ignore_ascii_case("history") {
        name.push('_');
    }
    name
}

fn cut(text: &str, units: usize) -> &str {
    let mut used = 0;
    let end = text.char_indices().find_map(|(at, c)| {
        used += c.len_utf16();
        (used > units).then_some(at)
    });
    &text[..end.unwrap_or(text.len())]
}

fn free_name(label: &str, taken: &mut HashSet<String>) -> String {
    let numbered = (2..).map(|number| {
        let suffix = format!(" ({number})");
        format!("{}{suffix}", cut(label, MAX_UNITS - suffix.len()))
    });
    std::iter::once(label.to_string())
        .chain(numbered)
        .find(|name| taken.insert(name.to_lowercase().to_uppercase()))
        .expect("numbered names never run out")
}
