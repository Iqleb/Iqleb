use crate::common;

use common::write_file;
use iqleb_core::{convert, inspect, inspect_with, ConvertOptions, CsvOptions, IqlebError};
use std::fs;
use std::io::{BufWriter, Write as _};
use std::path::Path;

fn refused(input: &Path, csv: CsvOptions) -> IqlebError {
    let output = input.with_extension("parquet");
    fs::write(&output, b"old complete output").unwrap();
    let options = ConvertOptions {
        csv,
        ..Default::default()
    };
    let err = convert(input, &output, &options, |_| {})
        .expect_err("an unbalanced quote must refuse the file");
    assert_eq!(err.kind(), "invalid-data", "{err}");
    assert_eq!(fs::read(&output).unwrap(), b"old complete output");
    err
}

fn invalid_csv(input: &Path, detail: &str) -> String {
    format!("'{}' isn't valid — expected CSV: {detail}", input.display())
}

fn custom_dialect() -> CsvOptions {
    CsvOptions {
        quote: Some(b'\''),
        escape: Some(b'\\'),
        comment: Some(b'#'),
        ..Default::default()
    }
}

#[test]
fn an_unterminated_quote_in_the_last_column_names_the_line_it_opens_on() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "stray.csv",
        "id,name\n1,\"Smith\n2,Jones\n3,Brown\n4,Lee\n",
    );

    let err = refused(&input, CsvOptions::default());
    assert_eq!(
        err.to_string(),
        invalid_csv(
            &input,
            "the quoted field starting on line 2 is not closed before the end of the file, so add the closing quote where the value ends, or, if the quote is part of the text, double it and put quotes around the whole value"
        )
    );
    assert_eq!(
        inspect(&input, None).unwrap_err().to_string(),
        err.to_string()
    );
}

#[test]
fn text_after_a_closing_quote_names_where_the_field_opens_and_closes() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "stray.csv",
        "id,note\n1,\"unterminated\n2,ok\n3,\"another\" quoted\n4,fine\n5,last\n",
    );

    assert_eq!(
        refused(&input, CsvOptions::default()).to_string(),
        invalid_csv(
            &input,
            "the quoted field starting on line 2 has text after its closing quote on line 4"
        )
    );
}

#[test]
fn a_stray_quote_above_the_parallel_threshold_names_the_line_it_opens_on() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("large.csv");
    let mut w = BufWriter::new(fs::File::create(&input).unwrap());
    writeln!(w, "id,name,note").unwrap();
    for i in 0..400_000u32 {
        if i == 999 {
            writeln!(w, "{i},name{i},\"stray quote starts here").unwrap();
        } else {
            writeln!(w, "{i},name{i},note {i}").unwrap();
        }
    }
    w.into_inner().unwrap();
    assert!(fs::metadata(&input).unwrap().len() > 8 * 1024 * 1024);

    assert_eq!(
        refused(&input, CsvOptions::default()).to_string(),
        invalid_csv(
            &input,
            "the quoted field starting on line 1001 is not closed before the end of the file, so add the closing quote where the value ends, or, if the quote is part of the text, double it and put quotes around the whole value"
        )
    );
}

#[test]
fn a_custom_quote_character_is_held_to_the_same_rule() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "custom.csv",
        "# a comment's quote is ignored\nid,note\n1,'it\\'s fine'\n2,'it's not'\n",
    );

    assert_eq!(
        refused(&input, custom_dialect()).to_string(),
        invalid_csv(
            &input,
            "the quoted field starting on line 4 has text after its closing quote on line 4"
        )
    );
}

#[test]
fn well_formed_quoting_still_reads_unchanged() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "quoted.csv",
        "id,note\r\n1,\"line one\r\nline two\"\r\n2,\"say \"\"hi\"\"\"\r\n3,\"a,b\"\r\n\
         4,plain \"inner\" quotes\r\n5,\"at the end\"",
    );

    let info = inspect(&input, None).unwrap();
    assert_eq!(info.row_count, Some(5));
    let notes: Vec<_> = info.sample.iter().map(|row| row[1].clone()).collect();
    assert_eq!(
        notes,
        [
            Some("line one\r\nline two".to_string()),
            Some("say \"hi\"".to_string()),
            Some("a,b".to_string()),
            Some("plain \"inner\" quotes".to_string()),
            Some("at the end".to_string()),
        ]
    );
}

#[test]
fn a_custom_dialect_with_escapes_and_comments_still_reads_unchanged() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "custom.csv",
        "# a comment's quote is ignored\nid,note\n1,'it\\'s fine'\n2,'two\nlines'\n",
    );

    let info = inspect_with(&input, None, &custom_dialect()).unwrap();
    assert_eq!(info.row_count, Some(2));
    let notes: Vec<_> = info.sample.iter().map(|row| row[1].clone()).collect();
    assert_eq!(
        notes,
        [
            Some("it's fine".to_string()),
            Some("two\nlines".to_string())
        ]
    );
}

fn bom_roundtrip(to: iqleb_core::OutputFormat, record: &str, header: bool) -> Vec<u8> {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "in.json", record);
    let output = dir.path().join(format!("out.{}", to.extension()));
    let options = ConvertOptions {
        to,
        delimited: iqleb_core::DelimitedOutputOptions {
            header,
            ..Default::default()
        },
        ..Default::default()
    };
    convert(&input, &output, &options, |_| {}).unwrap();
    let bytes = fs::read(&output).unwrap();
    let csv = CsvOptions {
        has_header: header,
        ..Default::default()
    };
    let info = inspect_with(&output, None, &csv).unwrap();
    if header {
        assert_eq!(info.columns[0].name, "\u{feff}name");
    } else {
        assert_eq!(info.sample[0][0].as_deref(), Some("\u{feff}Ada"));
    }
    bytes
}

#[test]
fn a_literal_bom_in_the_first_header_survives_every_delimited_format() {
    for to in [
        iqleb_core::OutputFormat::Csv,
        iqleb_core::OutputFormat::Tsv,
        iqleb_core::OutputFormat::Psv,
        iqleb_core::OutputFormat::DelimitedText,
    ] {
        let bytes = bom_roundtrip(to, r#"[{"\ufeffname":"Ada"}]"#, true);
        assert_eq!(bytes, "\"\u{feff}name\"\nAda\n".as_bytes());
    }
}

#[test]
fn a_literal_bom_in_the_first_value_survives_without_an_output_header() {
    for to in [
        iqleb_core::OutputFormat::Csv,
        iqleb_core::OutputFormat::Tsv,
        iqleb_core::OutputFormat::Psv,
        iqleb_core::OutputFormat::DelimitedText,
    ] {
        let bytes = bom_roundtrip(to, r#"[{"name":"\ufeffAda"}]"#, false);
        assert_eq!(bytes, "\"\u{feff}Ada\"\n".as_bytes());
    }
}

#[test]
fn a_crlf_comment_line_counts_as_one_line_in_quote_refusals() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "commented.csv",
        "#note\r\nid,name\r\n1,\"Smith\r\n",
    );
    let csv = CsvOptions {
        comment: Some(b'#'),
        ..Default::default()
    };
    let message = refused(&input, csv).to_string();
    assert!(
        message.contains("the quoted field starting on line 3 is not closed"),
        "{message}"
    );
}

#[test]
fn a_comment_character_inside_a_line_does_not_hide_a_later_open_quote() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "mid.csv", "a,b,c\n1,x#,\"open\n");
    let csv = CsvOptions {
        comment: Some(b'#'),
        ..Default::default()
    };
    let message = refused(&input, csv).to_string();
    assert!(
        message.contains("the quoted field starting on line 2 is not closed"),
        "{message}"
    );
}

fn rows_then(head: &str, rows: usize, tail: &str) -> String {
    let rows: String = (0..rows).map(|i| format!("{i};row\n")).collect();
    format!("{head}{rows}{tail}")
}

#[test]
fn a_quote_refusal_after_a_sep_line_names_the_file_line() {
    let dir = tempfile::tempdir().unwrap();
    let cases = [
        (
            "sep=;\nid;name\n1;\"Smith\n2;Jones\n".to_owned(),
            "starting on line 3 is not closed",
        ),
        (
            "sep=;\nid;name\n1;\"x\" y\n".to_owned(),
            "starting on line 3 has text after its closing quote on line 3",
        ),
        (
            "\u{feff}sep=;\r\nid;name\r\n1;\"Smith\r\n2;Jones\r\n".to_owned(),
            "starting on line 3 is not closed",
        ),
        (
            "\u{feff}sep=;\r\nid;name\r\n1;\"x\r\nz\" y\r\n".to_owned(),
            "starting on line 3 has text after its closing quote on line 4",
        ),
        (
            rows_then("sep=;\nid;name\n", 12_000, "1;\"Smith\n"),
            "starting on line 12003 is not closed",
        ),
        (
            "sep=;\nid;name\n1;2;3\n4;\"x\" y\n".to_owned(),
            "starting on line 4 has text after its closing quote on line 4",
        ),
    ];
    for (text, expected) in cases {
        let input = write_file(dir.path(), "sep.csv", &text);
        let message = refused(&input, CsvOptions::default()).to_string();
        assert!(message.contains(expected), "{expected}: {message}");
    }
}

#[test]
fn a_quote_refusal_without_a_sep_line_counts_no_extra_line() {
    let dir = tempfile::tempdir().unwrap();
    let text = rows_then("id;name\n", 12_000, "1;\"Smith\n");
    for (text, expected) in [
        ("id;name\n1;\"Smith\n", "starting on line 2 is not closed"),
        (&text, "starting on line 12002 is not closed"),
    ] {
        let input = write_file(dir.path(), "plain.csv", text);
        let csv = CsvOptions {
            delimiter: Some(b';'),
            ..Default::default()
        };
        let message = refused(&input, csv).to_string();
        assert!(message.contains(expected), "{expected}: {message}");
    }
}
