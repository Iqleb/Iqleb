use std::collections::BTreeMap;
use std::path::Path;

use crate::common::formats_json;

const FAMILY_LABELS: [(&str, &str); 10] = [
    ("Tabular", "tabular"),
    ("Images", "image"),
    ("Documents", "document"),
    ("Audio", "audio"),
    ("Video", "video"),
    ("Captions", "subtitle"),
    ("Archives", "archive"),
    ("Fonts", "font"),
    ("Models", "model"),
    ("Decks", "presentation"),
];

type Tiers = BTreeMap<String, bool>;

fn registry_matrix(catalog: &serde_json::Value) -> BTreeMap<String, (Tiers, Tiers)> {
    let mut matrix: BTreeMap<String, (Tiers, Tiers)> = BTreeMap::new();
    for format in catalog["formats"].as_array().unwrap() {
        let (inputs, outputs) = matrix
            .entry(format["family"].as_str().unwrap().to_owned())
            .or_default();
        let tiers = format["maturity"].as_array().unwrap();
        let all_beta = tiers.iter().all(|tier| tier == "beta");
        for extension in format["acceptedExtensions"].as_array().unwrap() {
            inputs.insert(extension.as_str().unwrap().to_owned(), all_beta);
        }
        for (output, tier) in format["allowedOutputs"]
            .as_array()
            .unwrap()
            .iter()
            .zip(tiers)
        {
            let slot = outputs
                .entry(output.as_str().unwrap().to_owned())
                .or_insert(true);
            *slot &= tier == "beta";
        }
    }
    matrix
}

fn parse_cell(cell: &str) -> Tiers {
    let mut entries: Vec<(String, bool)> = Vec::new();
    let mut rest = cell;
    while let Some(start) = rest.find(['`', '*']) {
        rest = &rest[start..];
        if let Some(after) = rest.strip_prefix('`') {
            let end = after.find('`').expect("closing backtick");
            entries.push((after[..end].trim_start_matches('.').to_owned(), false));
            rest = &after[end + 1..];
        } else if let Some(after) = rest.strip_prefix("*(") {
            let end = after.find(")*").expect("closing annotation");
            if after[..end].contains("beta") {
                entries.last_mut().expect("annotation after a token").1 = true;
            }
            rest = &after[end + 2..];
        } else {
            rest = &rest[1..];
        }
    }
    entries.into_iter().collect()
}

fn readme_matrix() -> BTreeMap<String, (Tiers, Tiers)> {
    let readme =
        std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../README.md"))
            .expect("read README.md");
    let section = readme
        .split("## Supported conversions")
        .nth(1)
        .expect("Supported conversions section")
        .split("\n## ")
        .next()
        .unwrap();
    let mut matrix = BTreeMap::new();
    for row in section.lines().filter(|line| line.starts_with("| **")) {
        let cells: Vec<&str> = row.split('|').map(str::trim).collect();
        assert_eq!(cells.len(), 5, "{row}");
        let label = cells[1].trim_matches('*');
        let family = FAMILY_LABELS
            .iter()
            .find(|(known, _)| *known == label)
            .unwrap_or_else(|| panic!("README family {label} is not a registry family"))
            .1;
        let previous = matrix.insert(
            family.to_owned(),
            (parse_cell(cells[2]), parse_cell(cells[3])),
        );
        assert!(previous.is_none(), "{label} listed twice");
    }
    matrix
}

fn differences(label: &str, expected: &Tiers, found: &Tiers, out: &mut Vec<String>) {
    for (name, beta) in expected {
        match found.get(name) {
            None => out.push(format!(
                "{label} {name}: in the registry, missing from README"
            )),
            Some(found_beta) if found_beta != beta => out.push(format!(
                "{label} {name}: registry says {}, README says {}",
                tier(*beta),
                tier(*found_beta)
            )),
            Some(_) => {}
        }
    }
    for name in found.keys().filter(|name| !expected.contains_key(*name)) {
        out.push(format!("{label} {name}: in README, not in the registry"));
    }
}

fn tier(beta: bool) -> &'static str {
    if beta {
        "beta"
    } else {
        "stable"
    }
}

#[test]
fn readme_supported_conversions_match_the_formats_json() {
    let expected = registry_matrix(&formats_json());
    let found = readme_matrix();
    let mut problems = Vec::new();
    for (family, (inputs, outputs)) in &expected {
        match found.get(family) {
            None => problems.push(format!("{family}: registered, no README row")),
            Some((found_inputs, found_outputs)) => {
                differences(
                    &format!("{family} input"),
                    inputs,
                    found_inputs,
                    &mut problems,
                );
                differences(
                    &format!("{family} output"),
                    outputs,
                    found_outputs,
                    &mut problems,
                );
            }
        }
    }
    assert!(
        problems.is_empty(),
        "README drifted:\n{}",
        problems.join("\n")
    );
}
