use crate::common::write_file;
use iqleb_core::{
    convert, default_output_format, inspect, refine_format_for, ConvertOptions, CsvOptions, Family,
    InputFormat, OutputFormat,
};

const BOM: &[u8] = b"\xef\xbb\xbf";

#[test]
fn an_empty_txt_is_a_plain_text_document_unless_the_target_is_tabular() {
    for content in [&b""[..], BOM] {
        let dir = tempfile::tempdir().unwrap();
        let input = write_file(dir.path(), "z.txt", content);
        let csv = CsvOptions::default();
        for to in [None, Some(OutputFormat::Docx), Some(OutputFormat::Markdown)] {
            let format = refine_format_for(&input, InputFormat::Txt, &csv, to).unwrap();
            assert_eq!(format, InputFormat::PlainText, "{to:?}");
        }
        for to in [OutputFormat::Csv, OutputFormat::Parquet, OutputFormat::Json] {
            let format = refine_format_for(&input, InputFormat::Txt, &csv, Some(to)).unwrap();
            assert_eq!(format, InputFormat::Txt, "{to:?}");
        }
        assert_eq!(
            default_output_format(InputFormat::PlainText),
            OutputFormat::Docx
        );
    }
}

#[test]
fn an_explicit_delimiter_keeps_an_empty_txt_tabular() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "z.txt", []);
    let csv = CsvOptions {
        delimiter: Some(b','),
        ..Default::default()
    };
    let format = refine_format_for(&input, InputFormat::Txt, &csv, None).unwrap();
    assert_eq!(format, InputFormat::Txt);
}

#[test]
fn inspecting_an_empty_txt_reports_an_empty_document() {
    for content in [&b""[..], BOM] {
        let dir = tempfile::tempdir().unwrap();
        let input = write_file(dir.path(), "z.txt", content);
        let inspection = inspect(&input, None).unwrap();
        assert_eq!(inspection.format, InputFormat::PlainText);
        assert_eq!(inspection.family, Family::Document);
    }
}

#[test]
fn an_empty_txt_converts_to_a_tabular_target_only_as_a_refusal() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "z.txt", []);
    let output = dir.path().join("out.csv");
    let options = ConvertOptions {
        to: OutputFormat::Csv,
        ..Default::default()
    };
    let error = convert(&input, &output, &options, |_| {}).unwrap_err();
    assert_eq!(error.kind(), "empty-input", "{error}");
    assert!(!output.exists());
}

#[test]
fn a_txt_with_only_white_space_or_a_bom_and_a_newline_keeps_its_tabular_reading() {
    let csv = CsvOptions::default();
    for (content, inspects_as_table) in [
        (&b"  \n\t\n\n"[..], true),
        (&b"\xef\xbb\xbf\n"[..], false),
        (&b"\n"[..], false),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let input = write_file(dir.path(), "z.txt", content);
        for to in [None, Some(OutputFormat::Csv)] {
            let format = refine_format_for(&input, InputFormat::Txt, &csv, to).unwrap();
            assert_eq!(format, InputFormat::Txt, "{content:?} {to:?}");
        }
        let inspected = inspect(&input, None);
        if inspects_as_table {
            let inspection = inspected.unwrap();
            assert_eq!(inspection.format, InputFormat::Txt, "{content:?}");
            assert_eq!(inspection.family, Family::Tabular, "{content:?}");
        } else {
            assert_eq!(inspected.unwrap_err().kind(), "empty-input", "{content:?}");
        }
    }
}

#[test]
fn a_comment_only_txt_is_prose_until_a_comment_character_is_given() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "z.txt", "# a note\n# another\n");
    let plain = CsvOptions::default();
    let format = refine_format_for(&input, InputFormat::Txt, &plain, None).unwrap();
    assert_eq!(format, InputFormat::PlainText);
    let commented = CsvOptions {
        comment: Some(b'#'),
        ..Default::default()
    };
    let format = refine_format_for(&input, InputFormat::Txt, &commented, None).unwrap();
    assert_eq!(format, InputFormat::Txt);
}

#[test]
fn inspecting_a_word_list_or_prose_txt_keeps_its_reading() {
    let dir = tempfile::tempdir().unwrap();
    for (content, format) in [
        ("id1\n", InputFormat::Txt),
        ("id1\nid2\nid3\n", InputFormat::Txt),
        ("two words\n", InputFormat::PlainText),
        ("Hello there\nsecond line\n", InputFormat::PlainText),
    ] {
        let input = write_file(dir.path(), "z.txt", content);
        let inspection = inspect(&input, None).unwrap();
        assert_eq!(inspection.format, format, "{content:?}");
    }
}
