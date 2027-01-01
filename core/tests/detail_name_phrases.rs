use std::fs;
use std::path::{Path, PathBuf};

const BARE_FORMAT_NAMES: &[&str] = &["JSON", "JSONL", "Parquet", "SVG", "PSD", "XLS", "XLSB"];
const PHRASE_TEMPLATES: &[&str] = &[
    "{} text",
    "{} data",
    "{}-compressed data",
    "a .{} text file",
    "a {} file",
    "features a {} file can hold",
    "an image at most {} px wide and tall to write as {}",
    "an image of a size {} can hold: {}",
    "images of different sizes for one {} file",
];

fn rust_sources(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        if path.is_dir() {
            if name != "tests" {
                rust_sources(&path, out);
            }
        } else if name.ends_with(".rs") && name != "tests.rs" && !name.ends_with("_tests.rs") {
            out.push(path);
        }
    }
}

fn frontend_phrases() -> Vec<String> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../src/i18n.expectedPhrases.test.ts");
    fs::read_to_string(path)
        .unwrap()
        .lines()
        .filter_map(|line| line.trim().strip_prefix("[\""))
        .map(|rest| rest.split('"').next().unwrap().to_string())
        .collect()
}

fn leading_literal(text: &str) -> Option<&str> {
    let body = text.trim_start().strip_prefix('"')?;
    Some(&body[..body.find('"')?])
}

fn braces_emptied(template: &str) -> String {
    let mut out = String::new();
    let mut skipping = false;
    for ch in template.chars() {
        match ch {
            '{' => {
                skipping = true;
                out.push('{');
            }
            '}' => {
                skipping = false;
                out.push('}');
            }
            _ if !skipping => out.push(ch),
            _ => {}
        }
    }
    out
}

fn untagged_arguments(source: &str, allowed: &[String]) -> Vec<String> {
    let mut found = Vec::new();
    for (at, _) in source.match_indices("Detail::name(") {
        let argument = &source[at + "Detail::name(".len()..];
        let argument = argument.trim_start();
        let (literal, is_template) = match argument.strip_prefix("format!(") {
            Some(rest) => (leading_literal(rest), true),
            None => (leading_literal(argument), false),
        };
        let Some(literal) = literal else { continue };
        let normal = braces_emptied(literal);
        let known = if is_template {
            PHRASE_TEMPLATES.contains(&normal.as_str())
        } else {
            BARE_FORMAT_NAMES.contains(&literal) || allowed.iter().any(|phrase| phrase == literal)
        };
        if !known {
            found.push(literal.to_string());
        }
    }
    found
}

#[test]
fn every_literal_detail_name_is_a_format_name_or_a_localised_phrase() {
    let allowed = frontend_phrases();
    assert!(allowed.len() > 10, "the frontend phrase list was not read");
    let mut files = Vec::new();
    rust_sources(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
        &mut files,
    );
    let mut violations = Vec::new();
    for file in &files {
        for literal in untagged_arguments(&fs::read_to_string(file).unwrap(), &allowed) {
            violations.push(format!("{}: {literal}", file.display()));
        }
    }
    assert!(
        violations.is_empty(),
        "Detail::name takes a bare format name or a phrase listed in src/i18n.expectedPhrases.test.ts: {violations:#?}"
    );
}
