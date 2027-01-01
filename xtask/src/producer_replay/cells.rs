use std::collections::BTreeMap;

const SHOWN: usize = 3;

#[derive(Clone, Copy)]
pub(super) enum Rule {
    NumberByValue,
}

impl Rule {
    fn accepts(self, expected: &str, got: &str) -> bool {
        match self {
            Rule::NumberByValue => matches!(
                (expected.parse::<f64>(), got.parse::<f64>()),
                (Ok(left), Ok(right)) if left == right
            ),
        }
    }
}

pub(super) fn parse_rules(root: &serde_json::Value) -> Result<BTreeMap<String, Vec<Rule>>, String> {
    let mut rules = BTreeMap::new();
    let Some(producers) = root["cell_rules"].as_object() else {
        return Ok(rules);
    };
    for (producer, list) in producers {
        let mut parsed = Vec::new();
        for entry in list.as_array().into_iter().flatten() {
            let name = entry["rule"].as_str().unwrap_or_default();
            if entry["reason"].as_str().is_none_or(str::is_empty) {
                return Err(format!(
                    "expected file: cell rule '{name}' of '{producer}' needs a 'reason'"
                ));
            }
            parsed.push(match name {
                "number-by-value" => Rule::NumberByValue,
                other => return Err(format!("expected file: unknown cell rule '{other}'")),
            });
        }
        rules.insert(producer.clone(), parsed);
    }
    Ok(rules)
}

fn parse_csv(text: &str) -> Vec<Vec<String>> {
    let mut rows = Vec::new();
    let mut row = Vec::new();
    let mut cell = String::new();
    let mut quoted = false;
    let mut chars = text.trim_start_matches('\u{feff}').chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' if quoted && chars.peek() == Some(&'"') => {
                chars.next();
                cell.push('"');
            }
            '"' if quoted => quoted = false,
            '"' if cell.is_empty() => quoted = true,
            ',' if !quoted => row.push(std::mem::take(&mut cell)),
            '\r' if !quoted && chars.peek() == Some(&'\n') => {}
            '\n' if !quoted => {
                row.push(std::mem::take(&mut cell));
                rows.push(std::mem::take(&mut row));
            }
            other => cell.push(other),
        }
    }
    if !cell.is_empty() || !row.is_empty() {
        row.push(cell);
        rows.push(row);
    }
    rows
}

fn address(row: usize, column: usize) -> String {
    let mut letters = Vec::new();
    let mut left = column + 1;
    while left > 0 {
        left -= 1;
        letters.push(char::from(b'A' + (left % 26) as u8));
        left /= 26;
    }
    letters.reverse();
    format!("{}{}", letters.into_iter().collect::<String>(), row + 1)
}

pub(super) fn differences(expected: &str, got: &str, rules: &[Rule]) -> Vec<String> {
    let (expected, got) = (parse_csv(expected), parse_csv(got));
    let mut found = Vec::new();
    let mut total = 0;
    for row in 0..expected.len().max(got.len()) {
        let left = expected.get(row).map_or(&[][..], Vec::as_slice);
        let right = got.get(row).map_or(&[][..], Vec::as_slice);
        for column in 0..left.len().max(right.len()) {
            let difference = match (left.get(column), right.get(column)) {
                (Some(want), Some(have))
                    if want == have || rules.iter().any(|rule| rule.accepts(want, have)) =>
                {
                    continue
                }
                (Some(want), Some(have)) => format!("changed: '{want}' became '{have}'"),
                (Some(want), None) => format!("missing: '{want}'"),
                (None, have) => format!("extra: '{}'", have.map_or("", String::as_str)),
            };
            total += 1;
            if found.len() < SHOWN {
                found.push(format!("cell {} {difference}", address(row, column)));
            }
        }
    }
    if total > found.len() {
        found.push(format!("{} more cells differ", total - found.len()));
    }
    found
}
