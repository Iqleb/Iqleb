use crate::common;
use common::write_file;
use iqleb_core::{convert, inspect_with, ConvertOptions, CsvOptions, InputEncoding, OutputFormat};

#[test]
fn a_final_comment_line_without_a_line_break_is_skipped() {
    let dir = tempfile::tempdir().unwrap();
    let utf16: Vec<u8> = "a,b\n1,2\n#last"
        .encode_utf16()
        .flat_map(u16::to_le_bytes)
        .collect();
    let gzip = {
        let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
        std::io::Write::write_all(&mut encoder, b"a,b\n1,2\n#last").unwrap();
        encoder.finish().unwrap()
    };
    let cases: [(&str, &[u8]); 9] = [
        ("zipped.csv.gz", &gzip),
        ("lf.csv", b"a,b\n1,2\n#last"),
        ("crlf.csv", b"a,b\r\n1,2\r\n#last"),
        ("lone.csv", b"a,b\n1,2\n#"),
        ("tabs.tsv", b"a\tb\n1\t2\n#last"),
        ("pipes.psv", b"a|b\n1|2\n#last"),
        ("text.txt", b"a,b\n1,2\n#last"),
        ("utf16.csv", &utf16),
        ("after.csv", b"a,b\n1,2\n#last\n"),
    ];
    for (name, bytes) in cases {
        let input = dir.path().join(name);
        std::fs::write(&input, bytes).unwrap();
        let csv = CsvOptions {
            comment: Some(b'#'),
            encoding: name.starts_with("utf16").then_some(InputEncoding::Utf16Le),
            ..Default::default()
        };
        let info = inspect_with(&input, None, &csv).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!(info.row_count, Some(1), "{name}");
        let output = dir.path().join(format!("{name}.jsonl"));
        let options = ConvertOptions {
            to: OutputFormat::Jsonl,
            csv,
            ..Default::default()
        };
        let report =
            convert(&input, &output, &options, |_| {}).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!(report.rows, 1, "{name}");
    }
}

#[test]
fn a_final_comment_line_without_a_line_break_adds_no_row_to_one_column() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "one.csv", "a\n1\n#last");
    let csv = CsvOptions {
        comment: Some(b'#'),
        ..Default::default()
    };
    let output = dir.path().join("one.jsonl");
    let options = ConvertOptions {
        to: OutputFormat::Jsonl,
        csv,
        ..Default::default()
    };
    let report = convert(&input, &output, &options, |_| {}).unwrap();
    assert_eq!(report.rows, 1);
    assert_eq!(std::fs::read_to_string(output).unwrap(), "{\"a\":1}\n");
}

#[test]
fn a_comment_line_ends_at_a_lone_cr_as_at_lf_and_crlf() {
    let dir = tempfile::tempdir().unwrap();
    let long = "x".repeat(100_000);
    let many: String = (0..5000).map(|i| format!("#{i}\r{i},{i}\r")).collect();
    let many_expected: String = (0..5000)
        .map(|i| format!("{{\"a\":{i},\"b\":{i}}}\n"))
        .collect();
    let two = "{\"a\":1,\"b\":2}\n{\"a\":3,\"b\":4}\n";
    let cases: Vec<(&str, String, String)> = vec![
        ("lead.csv", "#c\ra,b\r1,2\r3,4\r".into(), two.into()),
        ("mid.csv", "a,b\r1,2\r#c\r3,4\r".into(), two.into()),
        ("end.csv", "a,b\r1,2\r3,4\r#c\r".into(), two.into()),
        ("tail.csv", "a,b\r1,2\r3,4\r#c".into(), two.into()),
        (
            "crlf.csv",
            "#c\r\na,b\r\n1,2\r\n#c\r\n3,4\r\n".into(),
            two.into(),
        ),
        ("lf.csv", "#c\na,b\n1,2\n#c\n3,4\n".into(), two.into()),
        (
            "mixed.csv",
            "#c\ra,b\n1,2\r\n#c\r3,4\n#c\r\n".into(),
            two.into(),
        ),
        (
            "quoted.csv",
            "a,b\r\"#x\r\",2\r#c\r3,\"#y\"\r".into(),
            "{\"a\":\"#x\\r\",\"b\":\"2\"}\n{\"a\":\"3\",\"b\":\"#y\"}\n".into(),
        ),
        (
            "long.csv",
            format!("#{long}\ra,b\r1,2\r#{long}\r3,4\r"),
            two.into(),
        ),
        ("many.csv", format!("a,b\r{many}"), many_expected),
    ];
    for (name, content, expected) in cases {
        let input = write_file(dir.path(), name, &content);
        let csv = CsvOptions {
            comment: Some(b'#'),
            ..Default::default()
        };
        let output = dir.path().join(format!("{name}.jsonl"));
        let options = ConvertOptions {
            to: OutputFormat::Jsonl,
            csv: csv.clone(),
            ..Default::default()
        };
        let report =
            convert(&input, &output, &options, |_| {}).unwrap_or_else(|e| panic!("{name}: {e}"));
        let written = std::fs::read_to_string(&output).unwrap();
        assert_eq!(written, expected, "{name}");
        assert_eq!(report.rows, expected.lines().count() as u64, "{name}");
        let info = inspect_with(&input, None, &csv).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!(
            info.row_count,
            Some(expected.lines().count() as u64),
            "{name}"
        );
    }
}

#[test]
fn a_comment_line_may_be_as_long_as_the_record_limit_and_no_longer() {
    let dir = tempfile::tempdir().unwrap();
    let limit = 64 * 1024 * 1024;
    let csv = CsvOptions {
        comment: Some(b'#'),
        ..Default::default()
    };
    for (length, readable) in [(limit, true), (limit + 1, false)] {
        let input = write_file(
            dir.path(),
            "long.csv",
            format!("a\n1\n#{}", "x".repeat(length - 1)),
        );
        let options = ConvertOptions {
            to: OutputFormat::Jsonl,
            csv: csv.clone(),
            ..Default::default()
        };
        let result = convert(&input, &dir.path().join("long.jsonl"), &options, |_| {});
        match result {
            Ok(report) => assert_eq!((report.rows, readable), (1, true), "{length}"),
            Err(error) => {
                assert!(!readable, "{length}: {error}");
                assert!(
                    error.to_string().contains("a delimited-text record"),
                    "{error}"
                );
            }
        }
    }
}
