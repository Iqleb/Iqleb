use super::early_rows::{surely_holds_more_rows, unquoted_lines_pass};
use crate::cancel::ConversionCancellation;
use crate::format::{CsvOptions, FixedWidths, InputEncoding, InputFormat};

fn passes(text: &str, limit: u64) -> bool {
    unquoted_lines_pass(text.as_bytes(), limit, &ConversionCancellation::new())
}

#[test]
fn lines_with_content_are_counted_up_to_the_limit() {
    for text in ["a\nb\nc\n", "a\nb\nc", "a\r\nb\r\nc\r\n", "a\n\n\r\nb\nc\n"] {
        assert!(passes(text, 2), "{text:?}");
        assert!(!passes(text, 3), "{text:?}");
    }
}

#[test]
fn a_quote_before_the_limit_stops_the_count() {
    assert!(!passes("a\n\"b\nc\nd\"\ne\n", 2));
    assert!(passes("a\nb\nc\n\"d\"\n", 2));
}

#[test]
fn a_line_across_two_chunks_is_one_line() {
    let long = "x".repeat((1 << 20) + 5);
    let text = format!("{long}\n{long}\n");
    assert!(passes(&text, 1));
    assert!(!passes(&text, 2));
}

#[test]
fn a_cancelled_count_stops() {
    let cancellation = ConversionCancellation::new();
    cancellation.cancel();
    assert!(!unquoted_lines_pass(
        "a\nb\nc\n".as_bytes(),
        1,
        &cancellation
    ));
}

#[test]
fn only_plain_default_text_is_counted() {
    let dir = tempfile::tempdir().unwrap();
    let holds = |name: &str, format, csv: &CsvOptions| {
        let path = dir.path().join(name);
        std::fs::write(&path, "n\n1\n2\n3\n4\n5\n").unwrap();
        surely_holds_more_rows(&path, format, csv, 3, &ConversionCancellation::new())
    };
    let plain = CsvOptions::default();
    for format in [
        InputFormat::Csv,
        InputFormat::Tsv,
        InputFormat::Psv,
        InputFormat::Txt,
    ] {
        assert!(holds("in.txt", format, &plain));
    }
    assert!(!holds("in.csv.gz", InputFormat::Csv, &plain));
    assert!(!holds("in.jsonl", InputFormat::Jsonl, &plain));
    for csv in [
        CsvOptions {
            comment: Some(b'#'),
            ..plain.clone()
        },
        CsvOptions {
            quote: Some(b'x'),
            ..plain.clone()
        },
        CsvOptions {
            escape: Some(b'x'),
            ..plain.clone()
        },
        CsvOptions {
            encoding: Some(InputEncoding::Utf16Le),
            ..plain.clone()
        },
        CsvOptions {
            fixed_widths: Some(FixedWidths::parse("1,1").unwrap().into()),
            ..plain.clone()
        },
    ] {
        assert!(!holds("in.csv", InputFormat::Csv, &csv), "{csv:?}");
    }
}
