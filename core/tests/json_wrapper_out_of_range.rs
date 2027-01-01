use iqleb_core::{convert, ConvertOptions, OutputFormat};

use crate::common::write_file;

#[derive(Debug, PartialEq)]
struct Outcome {
    csv: String,
    rows: u64,
    notes: Vec<String>,
}

fn run(name: &str, body: &str) -> Result<Outcome, String> {
    let dir = tempfile::tempdir().unwrap();
    let path = write_file(dir.path(), name, body);
    let out = dir.path().join("out.csv");
    let options = ConvertOptions {
        to: OutputFormat::Csv,
        ..Default::default()
    };
    let report = convert(&path, &out, &options, |_| {}).map_err(|e| e.to_string())?;
    Ok(Outcome {
        csv: std::fs::read_to_string(&out).unwrap(),
        rows: report.rows,
        notes: report.notes,
    })
}

fn numbers() -> Vec<String> {
    let mut all: Vec<String> = [
        "1e400",
        "-1e400",
        "1e-400",
        "1E+999",
        "0e999999999999",
        "1.5e308",
        "1e308",
    ]
    .map(String::from)
    .to_vec();
    all.push(format!("1{}", "0".repeat(1_000_000)));
    all
}

fn record(n: &str) -> String {
    format!("{{\"a\":{n}}}")
}

fn wrappers(n: &str) -> Vec<(String, String)> {
    let one = record("1");
    let rec = record(n);
    vec![
        (format!("{{\"data\":[{rec}]}}"), format!("[{rec}]")),
        (format!("{{\"x\":1,\"data\":[{rec}]}}"), format!("[{rec}]")),
        (
            format!("{{\"data\":[{{\"a\":{{\"b\":[{n}]}}}}]}}"),
            format!("[{{\"a\":{{\"b\":[{n}]}}}}]"),
        ),
        (
            format!("{{\"data\":[{one}],\"n\":[{n}]}}"),
            format!("[{one}]"),
        ),
        (
            format!("{{\"data\":[{one}],\"n\":{n}}}"),
            format!("[{one}]"),
        ),
        (
            format!("{{\"data\":[{one}],\"n\":{{\"k\":{{\"j\":[{n},[{n}]]}}}}}}"),
            format!("[{one}]"),
        ),
        (
            format!("{{\"n\":[{n}],\"data\":[{one}],\"m\":[{n}]}}"),
            format!("[{one}]"),
        ),
        (
            format!("{{\"data\":[{rec},{rec}],\"n\":[{n}]}}"),
            format!("[{rec},{rec}]"),
        ),
    ]
}

#[test]
fn a_wrapper_converts_every_number_exactly_as_the_plain_array_does() {
    let plain = wrappers("1");
    for n in numbers() {
        for (i, (wrapper, array)) in wrappers(&n).into_iter().enumerate() {
            let shown = &wrapper[..wrapper.len().min(80)];
            let expected = run("array.json", &array);
            let mut actual = run("wrapper.json", &wrapper);
            if let Ok(outcome) = &mut actual {
                let framing = run("plain.json", &plain[i].0).unwrap();
                assert_eq!(outcome.notes, framing.notes, "{shown}");
                outcome.notes.clear();
            }
            assert_eq!(actual, expected, "{shown}");
        }
    }
}

#[test]
fn the_three_files_of_the_issue_keep_1e400_as_text() {
    for body in [
        "{\"data\":[{\"a\":1e400}]}",
        "{\"x\":1,\"data\":[{\"a\":1e400}]}",
    ] {
        let outcome = run("w.json", body).expect("must convert");
        assert_eq!(outcome.csv, "a\n1e400\n", "{body}");
        assert_eq!(outcome.rows, 1);
    }
    let outcome = run("w2.json", "{\"data\":[{\"a\":1}],\"n\":[1e400]}").expect("must convert");
    assert_eq!(outcome.csv, "a\n1\n");
}

#[test]
fn a_jsonl_line_converts_every_number_exactly_as_the_plain_array_does() {
    for n in numbers() {
        let rec = record(&n);
        assert_eq!(
            run("lines.jsonl", &format!("{rec}\n")),
            run("array.json", &format!("[{rec}]")),
            "{}",
            &rec[..rec.len().min(40)]
        );
    }
}

#[test]
fn a_wrapper_with_a_syntax_fault_beside_an_out_of_range_number_is_still_refused() {
    for body in [
        "{\"data\":[{\"a\":1}],\"n\":[1e400,}]}",
        "{\"data\":[{\"a\":1}],\"n\":[1e400],}",
        "{\"data\":[{\"a\":1}],\"n\":[1e400 1]}",
        "{\"data\":[{\"a\":1}],\"n\":[1e400,01]}",
    ] {
        let message = run("w.json", body).expect_err(body);
        assert!(
            !message.contains("number out of range"),
            "{body}: {message}"
        );
    }
}
