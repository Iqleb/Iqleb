use super::*;
use crate::read::text_parallel::AFTER_FIRST_PASS;
use std::fmt::Write as _;

const LATE_TEXT_ROW: usize = 20_000;

#[derive(Clone, Copy)]
enum Change {
    Truncate,
    Append,
}

fn text_with_late_value(rows: usize, sep: char) -> String {
    let mut text = format!("id{sep}name{sep}v\n");
    for i in 0..rows {
        if i == LATE_TEXT_ROW {
            writeln!(text, "{i}{sep}name{i}{sep}n/a").unwrap();
        } else {
            writeln!(text, "{i}{sep}name{i}{sep}{i}.5").unwrap();
        }
    }
    text
}

fn change_after_first_pass(path: &Path, change: Change, keep: u64) {
    let path = path.to_path_buf();
    AFTER_FIRST_PASS.with(|hook| {
        *hook.borrow_mut() = Some(Box::new(move || match change {
            Change::Truncate => std::fs::OpenOptions::new()
                .write(true)
                .open(&path)
                .unwrap()
                .set_len(keep)
                .unwrap(),
            Change::Append => std::fs::OpenOptions::new()
                .append(true)
                .open(&path)
                .unwrap()
                .write_all(b"1,appended,1.5\n")
                .unwrap(),
        }));
    });
}

fn run(
    rows: usize,
    extension: &str,
    change: Option<Change>,
) -> (Result<ConvertReport, IqlebError>, PathBuf, Vec<PathBuf>) {
    let sep = match extension {
        "tsv" => '\t',
        "psv" => '|',
        _ => ',',
    };
    let dir = tempfile::tempdir().unwrap().keep();
    let input = dir.join(format!("in.{extension}"));
    let output = dir.join("out.jsonl");
    let text = text_with_late_value(rows, sep);
    std::fs::write(&input, &text).unwrap();
    if let Some(change) = change {
        let cut = text.len() * 6 / 10;
        let keep = cut + text[cut..].find('\n').unwrap() + 1;
        change_after_first_pass(&input, change, keep as u64);
    }
    let options = ConvertOptions {
        to: OutputFormat::Jsonl,
        ..Default::default()
    };
    let result = convert(&input, &output, &options, |_| {});
    let left = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| *p != input)
        .collect();
    (result, output, left)
}

fn assert_refused(rows: usize, extension: &str, change: Change) {
    let (result, output, left) = run(rows, extension, Some(change));
    let message = result
        .expect_err("a changed input must be refused")
        .to_string();
    assert!(message.contains(&format!("in.{extension}")), "{message}");
    assert!(
        message.contains("changed while it was being read"),
        "{message}"
    );
    assert!(left.is_empty(), "{left:?}");
    assert!(!output.exists());
}

fn assert_converted(rows: usize) {
    let (result, output, _) = run(rows, "csv", None);
    let report = result.unwrap();
    assert_eq!(report.rows, rows as u64);
    assert_eq!(
        std::fs::read_to_string(&output).unwrap().lines().count(),
        rows
    );
}

#[test]
fn a_file_truncated_before_a_second_widening_re_read_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("in.csv");
    let mut text = String::from("id,v,w\n");
    for i in 0..30_000 {
        let v = if i == 20_000 {
            "n/a".to_owned()
        } else {
            format!("{i}.5")
        };
        let w = if i == 25_000 {
            "n/a".to_owned()
        } else {
            format!("{i}.5")
        };
        writeln!(text, "{i},{v},{w}").unwrap();
    }
    std::fs::write(&input, &text).unwrap();
    let cut = text.len() * 9 / 10;
    let keep = (cut + text[cut..].find('\n').unwrap() + 1) as u64;
    let truncated = input.clone();
    AFTER_FIRST_PASS.with(|hook| {
        *hook.borrow_mut() = Some(Box::new(move || {
            AFTER_FIRST_PASS.with(|hook| {
                *hook.borrow_mut() = Some(Box::new(move || {
                    std::fs::OpenOptions::new()
                        .write(true)
                        .open(&truncated)
                        .unwrap()
                        .set_len(keep)
                        .unwrap();
                }));
            });
        }));
    });
    let options = ConvertOptions {
        to: OutputFormat::Jsonl,
        ..Default::default()
    };
    let output = dir.path().join("out.jsonl");
    let message = convert(&input, &output, &options, |_| {})
        .expect_err("a truncated input must be refused")
        .to_string();
    assert!(
        message.contains("changed while it was being read"),
        "{message}"
    );
    assert!(!output.exists());
}

#[test]
fn a_parallel_read_truncated_before_the_widening_re_read_is_refused() {
    assert_refused(700_000, "csv", Change::Truncate);
}

#[test]
fn every_delimited_format_truncated_before_the_widening_re_read_is_refused() {
    for extension in ["csv", "tsv", "psv", "txt"] {
        assert_refused(30_000, extension, Change::Truncate);
    }
}

#[test]
fn a_file_extended_before_the_widening_re_read_is_refused() {
    for extension in ["csv", "tsv", "psv", "txt"] {
        assert_refused(30_000, extension, Change::Append);
    }
    assert_refused(700_000, "csv", Change::Append);
}

#[test]
fn an_intact_parallel_file_is_widened_and_converted_completely() {
    assert_converted(700_000);
}

#[test]
fn an_intact_sequential_file_is_widened_and_converted_completely() {
    assert_converted(30_000);
}
