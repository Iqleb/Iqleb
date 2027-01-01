use crate::common::options::options_for;
use crate::common::write_file;
use iqleb_core::{convert, inspect_with, ConvertOptions, CsvOptions, IqlebError};
use std::fmt::Write as _;
use std::path::Path;

struct Case {
    name: &'static str,
    bytes: &'static [u8],
    comment: Option<u8>,
    line: usize,
    got: usize,
}

const fn case(name: &'static str, bytes: &'static [u8], line: usize, got: usize) -> Case {
    Case {
        name,
        bytes,
        comment: None,
        line,
        got,
    }
}

const CASES: &[Case] = &[
    case("plain.csv", b"a,b\n1,2\n3\n", 3, 1),
    case("blank.csv", b"a,b\n1,2\n\n3\n", 4, 1),
    Case {
        comment: Some(b'#'),
        ..case("comment.csv", b"# c\na,b\n1\n", 3, 1)
    },
    case("quoted.csv", b"a,b\n\"x\ny\",1\n2\n", 4, 1),
    case("sep.csv", b"sep=;\na;b\n1\n", 3, 1),
    case("crlf.csv", b"a,b\r\n1,2\r\n\r\n3\r\n", 4, 1),
    case("crlf-quoted.csv", b"a,b\r\n\"x\r\ny\",1\r\n2\r\n", 4, 1),
    case("long.tsv", b"a\tb\n\n1\t2\t3\n", 3, 3),
    case("bom.csv", b"\xEF\xBB\xBFa,b\n\n1\n", 3, 1),
];

fn options(comment: Option<u8>) -> ConvertOptions {
    ConvertOptions {
        csv: CsvOptions {
            comment,
            ..Default::default()
        },
        ..Default::default()
    }
}

fn refusal(input: &Path, comment: Option<u8>) -> IqlebError {
    convert(
        input,
        &input.with_extension("out"),
        &options(comment),
        |_| {},
    )
    .expect_err("a ragged row must be refused")
}

fn late(blank_every: usize) -> (String, usize) {
    let mut text = String::from("a,b\n");
    let mut line = 1;
    for row in 0..10_100 {
        writeln!(text, "{row},{row}").unwrap();
        line += 1;
        if row % blank_every == 0 {
            text.push('\n');
            line += 1;
        }
    }
    text.push_str("7\n");
    (text, line + 1)
}

#[test]
fn a_ragged_row_is_refused_at_the_file_line_it_starts_on() {
    let dir = tempfile::tempdir().unwrap();
    for case in CASES {
        let input = write_file(dir.path(), case.name, case.bytes);
        let message = refusal(&input, case.comment).to_string();
        let noun = if case.got == 1 { "field" } else { "fields" };
        let wanted = format!(
            "line {} has {} {noun} where 2 expected",
            case.line, case.got
        );
        assert!(message.contains(&wanted), "{}: {message}", case.name);
    }
}

#[test]
fn inspect_refuses_a_ragged_row_at_the_same_line() {
    let dir = tempfile::tempdir().unwrap();
    for case in CASES {
        let input = write_file(dir.path(), case.name, case.bytes);
        let csv = CsvOptions {
            comment: case.comment,
            ..Default::default()
        };
        let message = inspect_with(&input, None, &csv).unwrap_err().to_string();
        let wanted = format!("line {} has ", case.line);
        assert!(message.contains(&wanted), "{}: {message}", case.name);
    }
}

#[test]
fn a_delimiterless_text_file_names_the_file_line() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "blank.txt", b"a\nb\n\nc,d\n");
    let message = refusal(&input, None).to_string();
    assert!(
        message.contains("line 4 has 2 fields where 1 expected"),
        "{message}"
    );
}

#[test]
fn a_ragged_row_after_the_inference_sample_names_the_file_line() {
    let dir = tempfile::tempdir().unwrap();
    for blank_every in [7, 1000] {
        let (text, line) = late(blank_every);
        let input = write_file(dir.path(), "late.csv", text);
        let message = refusal(&input, None).to_string();
        let wanted = format!("line {line} has 1 field where 2 expected");
        assert!(message.contains(&wanted), "{message}");
    }
}

#[test]
fn a_ragged_row_past_the_first_batch_of_a_large_parquet_conversion_names_the_file_line() {
    let dir = tempfile::tempdir().unwrap();
    let mut text = String::from("id,name,val\n");
    for i in 0..400_000u64 {
        if i == 299_999 {
            text.push_str("999999,only-two-fields\n");
        } else {
            writeln!(text, "{i},name{i},{i}").unwrap();
        }
        if i % 100 == 0 && i < 299_999 {
            text.push('\n');
        }
    }
    assert!(text.len() >= 8 * 1024 * 1024);
    let input = write_file(dir.path(), "big.csv", text);
    let options = options_for(iqleb_core::OutputFormat::Parquet);
    let message = convert(&input, &input.with_extension("parquet"), &options, |_| {})
        .unwrap_err()
        .to_string();
    assert!(
        message.contains("line 303001 has 2 fields where 3 expected"),
        "{message}"
    );
}
