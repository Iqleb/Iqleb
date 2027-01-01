use super::support::*;
use crate::common;
use common::write_file;
use iqleb_core::OutputFormat;

const HARD: &[&str] = &[
    "5.885755164896772e+184",
    "2.2250738585072011e-308",
    "8.98846567431158e307",
    "1.7976931348623157e308",
    "5e-324",
    "0.1",
    "1.2345678901234567",
    "9.007199254740993e15",
    "2.2250738585072012e-308",
    "7.8459735791271921e65",
];

fn oracle() -> Vec<f64> {
    HARD.iter()
        .map(|lit| lit.parse::<f64>().expect("a valid float literal"))
        .collect()
}

fn v_field(line: &str) -> f64 {
    let rest = line
        .split_once("\"v\":")
        .unwrap_or_else(|| panic!("no \"v\" field in {line}"))
        .1;
    let text = rest
        .trim_start()
        .trim_end_matches('}')
        .split(&[',', '}'][..])
        .next()
        .expect("a value after the key");
    text.trim()
        .parse::<f64>()
        .unwrap_or_else(|e| panic!("output {text:?} is not a float: {e}"))
}

fn assert_exact(lines: &[String]) {
    let want = oracle();
    assert_eq!(lines.len(), want.len(), "row count");
    for (line, expected) in lines.iter().zip(&want) {
        let got = v_field(line);
        assert_eq!(
            got.to_bits(),
            expected.to_bits(),
            "value shifted: wrote {line}, which is {got:e}, but the literal denotes {expected:e}"
        );
    }
}

#[test]
fn json_array_reader_keeps_every_significant_digit() {
    let dir = tempfile::tempdir().unwrap();
    let body = HARD
        .iter()
        .map(|lit| format!("  {{\"v\": {lit}}}"))
        .collect::<Vec<_>>()
        .join(",\n");
    let input = write_file(dir.path(), "hard.json", format!("[\n{body}\n]\n"));
    assert_exact(&to_jsonl_lines(&input));
}

#[test]
fn jsonl_reader_agrees_with_the_json_reader() {
    let dir = tempfile::tempdir().unwrap();
    let body = HARD
        .iter()
        .map(|lit| format!("{{\"v\": {lit}}}"))
        .collect::<Vec<_>>()
        .join("\n");
    let input = write_file(dir.path(), "hard.jsonl", format!("{body}\n"));
    assert_exact(&jsonl_lines_via_parquet(&input));
}

#[test]
fn jsonl_manual_path_keeps_every_significant_digit() {
    let dir = tempfile::tempdir().unwrap();
    let lines: Vec<String> = HARD
        .iter()
        .enumerate()
        .map(|(i, lit)| {
            let nest = if i % 2 == 0 {
                "{\"a\": 1}".to_string()
            } else {
                i.to_string()
            };
            format!("{{\"nest\": {nest}, \"v\": {lit}}}")
        })
        .collect();
    let input = write_file(dir.path(), "mixed.jsonl", format!("{}\n", lines.join("\n")));
    assert_exact(&jsonl_lines_via_parquet(&input));
}

#[test]
fn full_precision_floats_survive_json_to_parquet_to_jsonl() {
    let dir = tempfile::tempdir().unwrap();
    let body = HARD
        .iter()
        .map(|lit| format!("{{\"v\": {lit}}}"))
        .collect::<Vec<_>>()
        .join(",");
    let input = write_file(dir.path(), "hard.json", format!("[{body}]\n"));
    let parquet = common::convert_to(&input, OutputFormat::Parquet);
    assert_exact(&to_jsonl_lines(&parquet));
}

#[test]
fn the_shrunk_literal_round_trips_verbatim() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "one.json", "[{\"v\":5.885755164896772e+184}]\n");
    assert_eq!(
        to_jsonl_lines(&input),
        vec!["{\"v\":5.885755164896772e+184}"]
    );
}
