pub use crate::common::options::options_for as to;
use iqleb_core::{allowed_outputs, convert, ConvertOptions, InputFormat, OutputFormat};
use serde_json::Value;
use std::path::{Path, PathBuf};

pub fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join(name)
}

pub fn copy_fixture(dir: &Path, name: &str, as_name: &str) -> PathBuf {
    let path = dir.join(as_name);
    std::fs::copy(fixture(name), &path).unwrap();
    path
}

pub fn write(dir: &Path, name: &str, bytes: &[u8]) -> PathBuf {
    let path = dir.join(name);
    std::fs::write(&path, bytes).unwrap();
    path
}

pub fn converted(source: &Path, options: &ConvertOptions, name: &str) -> PathBuf {
    let output = source.with_file_name(format!("{name}.{}", options.to.extension()));
    convert(source, &output, options, |_| {})
        .unwrap_or_else(|error| panic!("{} -> {}: {error}", source.display(), options.to));
    output
}

fn jsonl_rows(path: &Path) -> Vec<Value> {
    std::fs::read_to_string(path)
        .unwrap()
        .lines()
        .map(|line| match serde_json::from_str(line).unwrap() {
            Value::Object(fields) => Value::Object(
                fields
                    .into_iter()
                    .map(|(name, field)| (name, normalized(field)))
                    .collect(),
            ),
            other => panic!(
                "{} holds a row that is not an object: {other}",
                path.display()
            ),
        })
        .collect()
}

fn normalized(value: Value) -> Value {
    let text = match value {
        Value::Null => return Value::Null,
        Value::String(text) => text,
        other => other.to_string(),
    };
    match text.parse::<f64>() {
        _ if text.is_empty() => Value::Null,
        Ok(number) if number.is_finite() => Value::String(number.to_string()),
        _ if chrono::DateTime::parse_from_rfc3339(&text).is_ok() && text.ends_with('Z') => {
            Value::String(text.trim_end_matches('Z').to_string())
        }
        _ => Value::String(text),
    }
}

pub fn every_route_round_trips(input: InputFormat, source: &Path, options: &ConvertOptions) {
    every_route_but_round_trips(input, source, options, &[]);
}

pub fn every_route_but_round_trips(
    input: InputFormat,
    source: &Path,
    options: &ConvertOptions,
    skipped: &[OutputFormat],
) {
    let as_jsonl = |options: &ConvertOptions| ConvertOptions {
        to: OutputFormat::Jsonl,
        ..options.clone()
    };
    let expected = jsonl_rows(&converted(source, &as_jsonl(options), "expected"));
    assert!(!expected.is_empty(), "{input}: the source has no rows");
    for &output in allowed_outputs(input) {
        if skipped.contains(&output) {
            continue;
        }
        let options = ConvertOptions {
            to: output,
            ..options.clone()
        };
        let made = converted(source, &options, &format!("made-{output}"));
        if output == OutputFormat::Markdown {
            assert!(
                std::fs::read(&made).unwrap().starts_with(b"|"),
                "{input} -> Markdown"
            );
            continue;
        }
        if output == OutputFormat::Pdf {
            assert!(
                std::fs::read(&made).unwrap().starts_with(b"%PDF-"),
                "{input} -> PDF"
            );
            continue;
        }
        let back = if output == OutputFormat::Jsonl {
            made
        } else {
            converted(&made, &to(OutputFormat::Jsonl), &format!("back-{output}"))
        };
        assert_eq!(jsonl_rows(&back), expected, "{input} -> {output} -> JSONL");
    }
}
