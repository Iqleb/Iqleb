use crate::common::error_fields::tag;
use crate::common::write_file;
use iqleb_core::{
    convert, convert_to_writer, suggested_delimiter, ConvertOptions, CsvOptions, IqlebError,
    NoteKind, Ours, OutputFormat,
};
use std::path::Path;

struct Dialect {
    extension: &'static str,
    delimiter: u8,
    option: Option<u8>,
    format: &'static str,
}

const DIALECTS: &[Dialect] = &[
    Dialect {
        extension: "csv",
        delimiter: b',',
        option: None,
        format: "CSV",
    },
    Dialect {
        extension: "tsv",
        delimiter: b'\t',
        option: None,
        format: "TSV",
    },
    Dialect {
        extension: "csv",
        delimiter: b';',
        option: Some(b';'),
        format: "CSV",
    },
    Dialect {
        extension: "psv",
        delimiter: b'|',
        option: None,
        format: "PSV",
    },
];

enum Outcome {
    Table(&'static str),
    Refused {
        kind: &'static str,
        tag: Option<&'static str>,
        text: &'static str,
    },
}

use Outcome::{Refused, Table};

const RAGGED: &str = "csv-row-field-count";

const SHAPES_PER_DELIMITER: &[(&str, &[u8], Outcome)] = &[
    ("plain", b"a,b\n1,2\n", Table("{\"a\":1,\"b\":2}\n")),
    (
        "short-row",
        b"a,b,c\n1,2,3\n4,5\n",
        Refused {
            kind: "read-failed",
            tag: Some(RAGGED),
            text: "line 3 has 2 fields where 3 expected; every row must have as many fields as the first row, so add the missing values to line 3, or delete the line if it is a note such as a footer",
        },
    ),
    (
        "long-row",
        b"a,b\n1,2\n3,4,5\n",
        Refused {
            kind: "read-failed",
            tag: Some(RAGGED),
            text: "line 3 has 3 fields where 2 expected; every row must have as many fields as the first row, so remove the extra values from line 3, or put double quotes around a value that holds the delimiter",
        },
    ),
    (
        "trailing-delimiter",
        b"a,b,\n1,2,\n3,4,\n",
        Table("{\"a\":1,\"b\":2,\"column_3\":null}\n{\"a\":3,\"b\":4,\"column_3\":null}\n"),
    ),
    (
        "quoted-break-delimiter-doubled-quote",
        b"a,b\n\"x\ny, \"\"z\"\"\",1\n2,3\n",
        Table("{\"a\":\"x\\ny~ \\\"z\\\"\",\"b\":1}\n{\"a\":\"2\",\"b\":3}\n"),
    ),
    (
        "unclosed-quote",
        b"a,b\n\"x,1\n2,3\n",
        Refused {
            kind: "invalid-data",
            tag: Some("quoted-field-not-closed"),
            text: "the quoted field starting on line 2 is not closed before the end of the file, so add the closing quote where the value ends, or, if the quote is part of the text, double it and put quotes around the whole value",
        },
    ),
    (
        "quote-in-text-doubled-and-quoted",
        b"a,b\n\"\"\"x\",1\n2,3\n",
        Table("{\"a\":\"\\\"x\",\"b\":1}\n{\"a\":\"2\",\"b\":3}\n"),
    ),
    (
        "blank-lines-start-middle-end",
        b"\n\na,b\n1,2\n\n3,4\n\n\n",
        Table("{\"a\":1,\"b\":2}\n{\"a\":3,\"b\":4}\n"),
    ),
    ("header-only", b"a,b\n", Table("")),
    (
        "padded-fields",
        b"a , b\n 1 , x \n",
        Table("{\"a \":1,\" b\":\" x \"}\n"),
    ),
    (
        "footer-line",
        b"a,b\n1,2\nEnd of report\n",
        Refused {
            kind: "read-failed",
            tag: Some(RAGGED),
            text: "line 3 has 1 field where 2 expected; every row must have as many fields as the first row, so add the missing values to line 3, or delete the line if it is a note such as a footer",
        },
    ),
];

const COMMA_SHAPES: &[(&str, &[u8], Outcome)] = &[
    (
        "bom",
        b"\xEF\xBB\xBFa,b\n1,2\n",
        Table("{\"a\":1,\"b\":2}\n"),
    ),
    (
        "crlf",
        b"a,b\r\n1,2\r\n3,4\r\n",
        Table("{\"a\":1,\"b\":2}\n{\"a\":3,\"b\":4}\n"),
    ),
    (
        "cr",
        b"a,b\r1,2\r3,4\r",
        Table("{\"a\":1,\"b\":2}\n{\"a\":3,\"b\":4}\n"),
    ),
    (
        "mixed-endings",
        b"a,b\n1,2\r\n3,4\r5,6\n",
        Table("{\"a\":1,\"b\":2}\n{\"a\":3,\"b\":4}\n{\"a\":5,\"b\":6}\n"),
    ),
    (
        "cr-quoted-break",
        b"a,b\r\"x\ry\",1\r2,3\r",
        Table("{\"a\":\"x\\ry\",\"b\":1}\n{\"a\":\"2\",\"b\":3}\n"),
    ),
    (
        "crlf-trailing-blank-lines",
        b"a,b\r\n1,2\r\n\r\n\r\n",
        Table("{\"a\":1,\"b\":2}\n"),
    ),
    (
        "nul-in-cell",
        b"a,b\n1\x002,3\n",
        Table("{\"a\":\"1\\u00002\",\"b\":3}\n"),
    ),
    (
        "nul-in-header",
        b"a\x00,b\n1,2\n",
        Table("{\"a\\u0000\":1,\"b\":2}\n"),
    ),
    (
        "bell-in-cell",
        b"a,b\n1\x072,3\n",
        Table("{\"a\":\"1\\u00072\",\"b\":3}\n"),
    ),
    (
        "duplicate-header",
        b"a,a,b\n1,2,3\n",
        Refused {
            kind: "duplicate-column",
            tag: None,
            text: "Column 'a' appears twice — fix the header row and try again.",
        },
    ),
    (
        "empty-header-name",
        b"a,,b\n1,2,3\n",
        Table("{\"a\":1,\"column_2\":2,\"b\":3}\n"),
    ),
    (
        "all-header-names-empty",
        b",\n1,2\n",
        Table("{\"column_1\":1,\"column_2\":2}\n"),
    ),
    (
        "empty-file",
        b"",
        Refused {
            kind: "empty-input",
            tag: Some("no-header-row"),
            text: "contains no data to convert — no header row found.",
        },
    ),
    (
        "bom-only",
        b"\xEF\xBB\xBF",
        Refused {
            kind: "empty-input",
            tag: Some("no-header-row"),
            text: "contains no data to convert — no header row found.",
        },
    ),
    (
        "blank-lines-only",
        b"\n\n\n",
        Refused {
            kind: "empty-input",
            tag: Some("no-header-row"),
            text: "contains no data to convert — no header row found.",
        },
    ),
    (
        "sep-directive",
        b"sep=;\na;b\n1;2\n",
        Table("{\"a\":1,\"b\":2}\n"),
    ),
    (
        "sep-directive-short-row",
        b"sep=;\na;b;c\n1;2\n",
        Refused {
            kind: "read-failed",
            tag: Some(RAGGED),
            text: "line 3 has 2 fields where 3 expected",
        },
    ),
    (
        "single-column",
        b"name\nx\ny\n",
        Table("{\"name\":\"x\"}\n{\"name\":\"y\"}\n"),
    ),
    (
        "title-line-above-header",
        b"Sales report\n\na,b\n1,2\n",
        Refused {
            kind: "read-failed",
            tag: Some("csv-title-above-header"),
            text:
                "line 3 has 2 fields and line 1 has 1, so the lines above line 3 look like a title",
        },
    ),
    (
        "space-before-quote",
        b"a, \"b\"\n1, \"2\"\n",
        Table("{\"a\":1,\" \\\"b\\\"\":\" \\\"2\\\"\"}\n"),
    ),
];

fn spelled(bytes: &[u8], delimiter: u8) -> Vec<u8> {
    bytes
        .iter()
        .map(|&byte| if byte == b',' { delimiter } else { byte })
        .collect()
}

fn options(to: OutputFormat, delimiter: Option<u8>) -> ConvertOptions {
    ConvertOptions {
        to,
        csv: CsvOptions {
            delimiter,
            ..Default::default()
        },
        ..Default::default()
    }
}

fn to_xlsx_and_back(input: &Path, delimiter: Option<u8>) -> Result<String, IqlebError> {
    read_back(input, delimiter, OutputFormat::Jsonl)
}

fn read_back(input: &Path, delimiter: Option<u8>, to: OutputFormat) -> Result<String, IqlebError> {
    let xlsx = input.with_extension("xlsx");
    convert(
        input,
        &xlsx,
        &options(OutputFormat::Xlsx, delimiter),
        |_| {},
    )?;
    let mut rows = Vec::new();
    convert_to_writer(&xlsx, &options(to, None), &mut rows, |_| {})
        .expect("Iqleb reads back the workbook it wrote");
    Ok(String::from_utf8(rows).unwrap())
}

fn mismatch(
    dir: &Path,
    name: &str,
    bytes: &[u8],
    dialect: &Dialect,
    outcome: &Outcome,
) -> Option<String> {
    let input = write_file(dir, name, spelled(bytes, dialect.delimiter));
    match (to_xlsx_and_back(&input, dialect.option), outcome) {
        (Ok(rows), Table(expected)) => {
            let cell = serde_json::to_string(&(dialect.delimiter as char).to_string()).unwrap();
            let wanted = expected.replace('~', cell.trim_matches('"'));
            (rows != wanted).then(|| format!("{name}: wrote {rows:?}, expected {wanted:?}"))
        }
        (
            Err(error),
            Refused {
                kind,
                tag: wanted,
                text,
            },
        ) => {
            let found = (error.kind(), tag(&error), error.to_string());
            (found.0 != *kind || found.1.as_deref() != *wanted || !found.2.contains(text))
                .then(|| format!("{name}: refused {found:?}"))
        }
        (Ok(rows), Refused { .. }) => Some(format!("{name}: converted to {rows:?}")),
        (Err(error), Table(_)) => Some(format!("{name}: refused {error}")),
    }
}

#[test]
fn every_shape_has_one_outcome_with_each_delimiter() {
    let dir = tempfile::tempdir().unwrap();
    let mut wrong = Vec::new();
    for (index, dialect) in DIALECTS.iter().enumerate() {
        for (shape, bytes, outcome) in SHAPES_PER_DELIMITER {
            let name = format!("{shape}-{index}.{}", dialect.extension);
            wrong.extend(mismatch(dir.path(), &name, bytes, dialect, outcome));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn every_comma_shape_has_one_outcome() {
    let dir = tempfile::tempdir().unwrap();
    let wrong: Vec<String> = COMMA_SHAPES
        .iter()
        .filter_map(|(shape, bytes, outcome)| {
            mismatch(
                dir.path(),
                &format!("{shape}.csv"),
                bytes,
                &DIALECTS[0],
                outcome,
            )
        })
        .collect();
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn an_unclosed_quote_names_the_format_of_each_extension() {
    let dir = tempfile::tempdir().unwrap();
    for (index, dialect) in DIALECTS.iter().enumerate() {
        let input = write_file(
            dir.path(),
            &format!("unclosed-{index}.{}", dialect.extension),
            spelled(b"a,b\n1,2\n\"x,3\n", dialect.delimiter),
        );
        let message = to_xlsx_and_back(&input, dialect.option)
            .unwrap_err()
            .to_string();
        let wanted = format!(
            "expected {}: the quoted field starting on line 3 is not closed",
            dialect.format
        );
        assert!(message.contains(&wanted), "{message}");
    }
}

#[test]
fn a_semicolon_file_named_csv_is_one_column_with_a_suggested_delimiter() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "semicolon.csv", b"a;b\n1;2\n3;4\n");
    assert_eq!(
        suggested_delimiter(&input, &CsvOptions::default())
            .unwrap()
            .as_deref(),
        Some(";")
    );
    assert_eq!(
        to_xlsx_and_back(&input, None).unwrap(),
        "{\"a;b\":\"1;2\"}\n{\"a;b\":\"3;4\"}\n",
        "the separator is suggested but not applied"
    );
}

#[test]
fn a_long_line_converts_up_to_the_cell_ceiling() {
    let dir = tempfile::tempdir().unwrap();
    let cell = "x".repeat(32_767);
    let input = write_file(dir.path(), "long.csv", format!("a,b\n{cell},1\n"));
    assert_eq!(
        to_xlsx_and_back(&input, None).unwrap(),
        format!("{{\"a\":\"{cell}\",\"b\":1}}\n")
    );
    let over = write_file(dir.path(), "over.csv", format!("a,b\n{cell}x,1\n"));
    let error = to_xlsx_and_back(&over, None).unwrap_err();
    assert!(
        error
            .to_string()
            .contains("over.csv' holds 32,768 characters on line 2. Shorten the value or convert to CSV, JSONL, or Parquet instead."),
        "{error}"
    );
}

#[test]
fn a_wide_file_converts_up_to_the_column_ceiling() {
    let dir = tempfile::tempdir().unwrap();
    let wide = |columns: usize| {
        let header: Vec<String> = (0..columns).map(|i| format!("c{i}")).collect();
        format!("{}\n{}\n", header.join(","), vec!["1"; columns].join(","))
    };
    let input = write_file(dir.path(), "wide.csv", wide(16_384));
    assert_eq!(
        read_back(&input, None, OutputFormat::Csv).unwrap(),
        wide(16_384)
    );
    let over = write_file(dir.path(), "wider.csv", wide(16_385));
    let error = to_xlsx_and_back(&over, None).unwrap_err();
    assert!(
        error.to_string().contains(
            "Excel format supports up to 16,384 columns; this file has 16,385 columns. Convert to CSV or Parquet instead."
        ),
        "{error}"
    );
}

#[test]
fn only_a_row_longer_than_the_first_asks_to_remove_values() {
    let sentence = |found| {
        Ours::CsvRowFieldCount {
            line: 3,
            expected: 2,
            found,
        }
        .to_string()
    };
    assert!(sentence(2).contains("so add the missing values to line 3"));
    assert!(sentence(3).contains("so remove the extra values from line 3"));
}

const TITLE: &str = "csv-title-above-header";

#[test]
fn a_title_line_above_the_header_is_named_in_the_refusal() {
    let dir = tempfile::tempdir().unwrap();
    let body = b"Sales report\n\nName,Total\nA,1\nB,2\n";
    for dialect in DIALECTS {
        let input = write_file(
            dir.path(),
            &format!("title.{}", dialect.extension),
            spelled(body, dialect.delimiter),
        );
        let error = to_xlsx_and_back(&input, dialect.option).unwrap_err();
        assert_eq!(tag(&error).as_deref(), Some(TITLE), "{}", dialect.format);
        assert!(
            error.to_string().contains(
                "line 3 has 2 fields and line 1 has 1, so the lines above line 3 look like a title, not the header row; delete every line above line 3 in a text editor, or, if line 1 is the header row, make it name all 2 columns"
            ),
            "{error}"
        );
    }
}

#[test]
fn a_title_above_semicolon_rows_in_a_csv_is_refused_instead_of_one_column() {
    let dir = tempfile::tempdir().unwrap();
    for body in [
        "Kontoauszug\nDatum;Betrag;Text\n2026-01-02;10;Miete\n2026-01-03;11;Strom\n",
        "Kontoauszug\nDatum;Betrag;Text\n2026-01-02;10,5;Miete\n2026-01-03;11,5;Strom\n",
    ] {
        let input = write_file(dir.path(), "konto.csv", body);
        let error = to_xlsx_and_back(&input, None).unwrap_err();
        assert_eq!(tag(&error).as_deref(), Some(TITLE), "{error}");
        let message = error.to_string();
        assert!(message.contains("line 2 has 3 fields"), "{message}");
        assert!(
            message.ends_with("to keep one column, set the delimiter to a comma (--delimiter ',' on the command line)"),
            "{message}"
        );
    }
}

#[test]
fn an_explicit_comma_keeps_the_one_column_reading() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "list.csv", "tags\na;b\nc\n");
    assert!(to_xlsx_and_back(&input, None).is_ok());
    let titled = write_file(dir.path(), "titled.csv", "tags\nx\na;b\nc;d\ne;f\n");
    assert!(to_xlsx_and_back(&titled, None).is_err());
    assert_eq!(
        to_xlsx_and_back(&titled, Some(b','))
            .unwrap()
            .lines()
            .count(),
        4
    );
}

#[test]
fn without_a_header_row_a_title_keeps_the_field_count_message() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "title.csv", "Report\na,b\n1,2\n");
    let mut options = options(OutputFormat::Xlsx, None);
    options.csv.has_header = false;
    let error = convert(&input, &input.with_extension("xlsx"), &options, |_| {}).unwrap_err();
    assert_eq!(tag(&error).as_deref(), Some(RAGGED), "{error}");
}

#[test]
fn a_ragged_row_that_is_not_below_a_title_keeps_the_field_count_message() {
    let dir = tempfile::tempdir().unwrap();
    for body in [
        "a,b\n1,2\n3,4,5\n6,7,8\n",
        "Report\na,b\n",
        "x\ny\nz\na,b\n1,2\n",
    ] {
        let input = write_file(dir.path(), "ragged.csv", body);
        let error = to_xlsx_and_back(&input, None).unwrap_err();
        assert_eq!(tag(&error).as_deref(), Some(RAGGED), "{body:?}: {error}");
    }
}

#[test]
fn a_padded_title_converts_with_a_note_naming_the_header_line() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "padded.csv",
        "Sales report,,\n,,\nName,Total,Day\nA,1,x\nB,2,y\n",
    );
    let outcome = convert(
        &input,
        &input.with_extension("xlsx"),
        &options(OutputFormat::Xlsx, None),
        |_| {},
    )
    .unwrap();
    let note = outcome
        .note_details
        .iter()
        .find(|note| note.kind == NoteKind::TitleLineAsHeader)
        .expect("a title note");
    assert_eq!(note.count, Some(3));
}

#[test]
fn a_header_with_unnamed_trailing_columns_and_no_later_header_gets_no_note() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "sparse.csv", "Name,,\nA,,\nB,,\n");
    let outcome = convert(
        &input,
        &input.with_extension("xlsx"),
        &options(OutputFormat::Xlsx, None),
        |_| {},
    )
    .unwrap();
    assert!(outcome
        .note_details
        .iter()
        .all(|note| note.kind != NoteKind::TitleLineAsHeader));
}

#[test]
fn an_over_long_cell_refusal_names_the_file_line() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "long.csv",
        format!("a,b\n\n\n{},1\n", "x".repeat(40_000)),
    );
    let message = to_xlsx_and_back(&input, None).unwrap_err().to_string();
    assert!(message.contains("line 4"), "{message}");
}
