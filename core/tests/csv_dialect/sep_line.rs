use crate::common;
use common::{schema_of, write_file};
use iqleb_core::{
    convert, inspect_with, suggested_delimiter, ConvertOptions, CsvOptions, OutputFormat,
};

fn names_and_types(
    path: &std::path::Path,
    csv: &CsvOptions,
) -> (Vec<(String, String)>, Option<u64>) {
    let info = inspect_with(path, None, csv).unwrap();
    (schema_of(&info), info.row_count)
}

fn qty_schema() -> Vec<(String, String)> {
    vec![
        ("name".to_string(), "string".to_string()),
        ("qty".to_string(), "integer".to_string()),
    ]
}

#[test]
fn a_sep_line_names_the_delimiter_and_is_not_data() {
    let dir = tempfile::tempdir().unwrap();
    let cases = [
        ("semi.csv", "sep=;\nname;qty\nwidget;5\ngadget;7\n"),
        ("comma.csv", "sep=,\nname,qty\nwidget,5\ngadget,7\n"),
        ("semi.txt", "sep=;\r\nname;qty\r\nwidget;5\r\ngadget;7\r\n"),
        ("pipe.tsv", "sep=|\nname|qty\nwidget|5\ngadget|7\n"),
        ("bom.csv", "\u{feff}sep=;\nname;qty\nwidget;5\ngadget;7\n"),
    ];
    for (name, content) in cases {
        let input = write_file(dir.path(), name, content);
        assert_eq!(
            names_and_types(&input, &CsvOptions::default()),
            (qty_schema(), Some(2)),
            "{name}"
        );
        assert_eq!(
            suggested_delimiter(&input, &CsvOptions::default()).unwrap(),
            None
        );
    }
}

#[test]
fn a_sep_line_ended_by_a_lone_cr_is_not_data() {
    let dir = tempfile::tempdir().unwrap();
    let cases = [
        ("semi.csv", "sep=;\rname;qty\rwidget;5\rgadget;7\r"),
        ("pipe.tsv", "sep=|\rname|qty\rwidget|5\rgadget|7\r"),
        ("pipe.psv", "sep=|\rname|qty\rwidget|5\rgadget|7\r"),
        ("semi.txt", "sep=;\rname;qty\rwidget;5\rgadget;7\r"),
        ("lf_rows.csv", "sep=;\rname;qty\nwidget;5\ngadget;7\n"),
        ("bom.csv", "\u{feff}sep=;\rname;qty\rwidget;5\rgadget;7\r"),
    ];
    for (name, content) in cases {
        let input = write_file(dir.path(), name, content);
        assert_eq!(
            names_and_types(&input, &CsvOptions::default()),
            (qty_schema(), Some(2)),
            "{name}"
        );
        assert_eq!(
            suggested_delimiter(&input, &CsvOptions::default()).unwrap(),
            None,
            "{name}"
        );
    }
}

#[test]
fn an_explicit_delimiter_beats_the_sep_line_but_the_line_is_still_skipped() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "data.csv",
        "sep=,\nname;qty\nwidget;5\ngadget;7\n",
    );
    let opts = CsvOptions {
        delimiter: Some(b';'),
        ..Default::default()
    };
    assert_eq!(names_and_types(&input, &opts), (qty_schema(), Some(2)));
}

#[test]
fn a_sep_line_with_more_than_one_character_is_read_as_before() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "data.csv", "sep=;x,qty\nwidget,5\n");
    let info = inspect_with(&input, None, &CsvOptions::default()).unwrap();
    assert_eq!(info.columns[0].name, "sep=;x");
    assert_eq!(info.row_count, Some(1));
}

#[test]
fn a_sep_line_is_skipped_without_a_header_row() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "data.csv", "sep=;\nwidget;5\ngadget;7\n");
    let opts = CsvOptions {
        has_header: false,
        ..Default::default()
    };
    let info = inspect_with(&input, None, &opts).unwrap();
    assert_eq!(info.columns.len(), 2);
    assert_eq!(info.row_count, Some(2));
}

#[test]
fn a_writer_header_shaped_like_a_sep_line_survives_a_round_trip() {
    use iqleb_core::{verify_output, DelimitedOutputOptions, LineEnding};
    let dir = tempfile::tempdir().unwrap();
    let cases = [
        ("sep=;", ',', LineEnding::Lf, "\"sep=;\"\nwidget\ngadget\n"),
        ("sep=|", ',', LineEnding::Lf, "\"sep=|\"\nwidget\ngadget\n"),
        (
            "sep=;",
            ',',
            LineEnding::Crlf,
            "\"sep=;\"\r\nwidget\r\ngadget\r\n",
        ),
        ("sep=;", '|', LineEnding::Lf, "\"sep=;\"\nwidget\ngadget\n"),
        ("sep=,", ',', LineEnding::Lf, "\"sep=,\"\nwidget\ngadget\n"),
        (
            "ordinary",
            ',',
            LineEnding::Lf,
            "ordinary\nwidget\ngadget\n",
        ),
        (
            "sep=;x",
            ',',
            LineEnding::Lf,
            "\"sep=;x\"\nwidget\ngadget\n",
        ),
    ];
    for (index, (name, delimiter, line_ending, expected)) in cases.into_iter().enumerate() {
        let source = write_file(
            dir.path(),
            &format!("source{index}.json"),
            format!("[{{\"{name}\":\"widget\"}},{{\"{name}\":\"gadget\"}}]"),
        );
        let output = dir.path().join(format!("out{index}.csv"));
        let options = ConvertOptions {
            to: OutputFormat::DelimitedText,
            delimited: DelimitedOutputOptions {
                delimiter: Some(delimiter as u8),
                header: true,
                line_ending,
            },
            ..Default::default()
        };
        let report = convert(&source, &output, &options, |_| {}).unwrap();
        assert_eq!(
            std::fs::read_to_string(&output).unwrap(),
            expected,
            "{name}"
        );

        let info = inspect_with(&output, None, &CsvOptions::default()).unwrap();
        assert_eq!(info.columns[0].name, name);
        assert_eq!(info.row_count, Some(2));

        verify_output(
            &source,
            &output,
            OutputFormat::DelimitedText,
            report.rows,
            None,
            &CsvOptions::default(),
            &options.delimited,
        )
        .unwrap();
    }
}

#[test]
fn a_first_cell_shaped_like_a_sep_line_survives_a_headerless_write() {
    use iqleb_core::{DelimitedOutputOptions, LineEnding};
    let dir = tempfile::tempdir().unwrap();
    let source = write_file(
        dir.path(),
        "source.json",
        "[{\"v\":\"sep=;\"},{\"v\":\"gadget\"}]",
    );
    let output = dir.path().join("out.csv");
    let options = ConvertOptions {
        to: OutputFormat::DelimitedText,
        delimited: DelimitedOutputOptions {
            delimiter: Some(b','),
            header: false,
            line_ending: LineEnding::Lf,
        },
        ..Default::default()
    };
    convert(&source, &output, &options, |_| {}).unwrap();
    assert_eq!(
        std::fs::read_to_string(&output).unwrap(),
        "\"sep=;\"\ngadget\n"
    );
    let opts = CsvOptions {
        has_header: false,
        ..Default::default()
    };
    let info = inspect_with(&output, None, &opts).unwrap();
    assert_eq!(info.row_count, Some(2));
}

#[test]
fn too_many_columns_for_xlsx_are_refused_before_a_later_row_is_read() {
    let dir = tempfile::tempdir().unwrap();
    let header = ";".repeat(16_384);
    let input = write_file(dir.path(), "wide.csv", format!("sep=;\n{header}\n1\n"));
    let options = ConvertOptions {
        to: OutputFormat::Xlsx,
        ..Default::default()
    };
    let error = convert(&input, &dir.path().join("wide.xlsx"), &options, |_| {}).unwrap_err();
    assert!(error.to_string().contains("16,385"), "{error}");
}

#[test]
fn only_header_fields_count_toward_the_xlsx_column_limit() {
    let dir = tempfile::tempdir().unwrap();
    let delimiters = ",".repeat(20_000);
    let custom = CsvOptions {
        quote: Some(b'\''),
        ..Default::default()
    };
    let cases = [
        (format!("'{delimiters}'\n1\n"), custom, true),
        (
            format!("\"a\"\n{delimiters}\n"),
            CsvOptions::default(),
            false,
        ),
    ];
    for (text, csv, readable) in cases {
        let input = write_file(dir.path(), "one.csv", &text);
        let options = ConvertOptions {
            to: OutputFormat::Xlsx,
            csv,
            ..Default::default()
        };
        match convert(&input, &dir.path().join("one.xlsx"), &options, |_| {}) {
            Ok(report) => assert_eq!((report.rows, readable), (1, true)),
            Err(error) => {
                assert!(!readable, "{error}");
                assert!(error.to_string().contains("where 1 expected"), "{error}");
            }
        }
    }
}
