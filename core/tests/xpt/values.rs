use crate::common::arrow_fixtures::metadata_of;

use iqleb_core::{NoteKind, OutputFormat};

use super::support::{character, convert_file, fixture, numeric, single, text, write, Variable};

fn copy_fixture(dir: &std::path::Path, name: &str) -> std::path::PathBuf {
    let input = dir.join(name);
    std::fs::copy(fixture(name), &input).unwrap();
    input
}

#[test]
fn files_from_an_independent_writer_convert_to_the_values_it_stored() {
    let dir = tempfile::tempdir().unwrap();
    for (name, expected) in [
        ("numbers_v5.xpt", "numbers.expected.csv"),
        ("dates_v5.xpt", "dates.expected.csv"),
        ("empty_v5.xpt", "empty.expected.csv"),
    ] {
        let input = copy_fixture(dir.path(), name);
        let (output, _) = convert_file(&input, OutputFormat::Csv).unwrap();
        let expected = std::fs::read_to_string(fixture(expected)).unwrap();
        assert_eq!(std::fs::read_to_string(output).unwrap(), expected, "{name}");
    }
}

#[test]
fn a_file_converts_to_every_tabular_output() {
    let dir = tempfile::tempdir().unwrap();
    let input = copy_fixture(dir.path(), "numbers_v5.xpt");
    for to in [
        OutputFormat::Parquet,
        OutputFormat::Arrow,
        OutputFormat::Csv,
        OutputFormat::Tsv,
        OutputFormat::Psv,
        OutputFormat::Json,
        OutputFormat::Jsonl,
        OutputFormat::Xlsx,
        OutputFormat::Ods,
    ] {
        let (output, report) = convert_file(&input, to).unwrap();
        assert_eq!(report.rows, 8, "{to:?}");
        assert!(output.metadata().unwrap().len() > 0, "{to:?}");
    }
}

#[test]
fn dates_and_datetimes_keep_their_declared_types() {
    let dir = tempfile::tempdir().unwrap();
    let input = copy_fixture(dir.path(), "dates_v5.xpt");
    let info = iqleb_core::inspect(&input, None).unwrap();
    let types: Vec<String> = info.columns.iter().map(|c| c.ui_type.to_string()).collect();
    assert_eq!(types, ["date", "timestamp"]);
}

#[test]
fn labels_and_formats_travel_as_column_metadata_and_the_data_is_not_changed() {
    let dir = tempfile::tempdir().unwrap();
    let input = copy_fixture(dir.path(), "dates_v5.xpt");
    let (arrow, report) = convert_file(&input, OutputFormat::Arrow).unwrap();
    let day = metadata_of(&arrow, "day");
    assert_eq!(day["iqleb.sas.variable_label"], "A day");
    assert_eq!(day["iqleb.sas.display_format"], "DATE9.");
    assert_eq!(day["iqleb.sas.storage_type"], "numeric(8)");
    let moment = metadata_of(&arrow, "moment");
    assert_eq!(moment["iqleb.sas.display_format"], "DATETIME20.");
    let numbers = copy_fixture(dir.path(), "numbers_v5.xpt");
    let (numbers_arrow, _) = convert_file(&numbers, OutputFormat::Arrow).unwrap();
    let words = metadata_of(&numbers_arrow, "s");
    assert_eq!(words["iqleb.sas.storage_type"], "character(11)");
    assert_eq!(words["iqleb.sas.display_format"], "");
    assert!(
        !words.contains_key("iqleb.sas.variable_label")
            || words["iqleb.sas.variable_label"] == "Some text"
    );
    let note = report
        .note_details
        .iter()
        .find(|detail| detail.kind == NoteKind::StatisticalFileReport)
        .unwrap();
    assert_eq!(note.columns, ["day", "moment"]);
    let text = report.notes.join("\n");
    assert!(text.contains("member 'DATES'"), "{text}");
    assert!(text.contains("variable labels on 2 columns"), "{text}");
}

#[test]
fn a_file_with_no_rows_keeps_its_columns() {
    let dir = tempfile::tempdir().unwrap();
    let input = copy_fixture(dir.path(), "empty_v5.xpt");
    let (output, report) = convert_file(&input, OutputFormat::Csv).unwrap();
    assert_eq!(report.rows, 0);
    assert_eq!(std::fs::read_to_string(output).unwrap(), "n,s\n");
}

#[test]
fn text_loses_its_padding_but_keeps_interior_spaces() {
    let dir = tempfile::tempdir().unwrap();
    let rows = vec![
        vec![text("a b", 8)],
        vec![text("  lead", 8)],
        vec![text("", 8)],
    ];
    let input = write(
        dir.path(),
        "text.xpt",
        &single(vec![character("t", 8)], rows),
    );
    let (output, _) = convert_file(&input, OutputFormat::Csv).unwrap();
    assert_eq!(std::fs::read_to_string(output).unwrap(), "t\na b\n  lead\n");
}

#[test]
fn date_and_datetime_formats_decide_the_type_and_other_formats_stay_numbers() {
    let dir = tempfile::tempdir().unwrap();
    let formatted = |name, format| Variable {
        format,
        format_width: 9,
        ..numeric(name, 8)
    };
    let variables = vec![
        formatted("a", "DATE"),
        formatted("b", "MMDDYY"),
        formatted("c", "DATETIME"),
        formatted("d", "TIME"),
        formatted("e", "BEST"),
    ];
    let cell = |value: u64| value.to_be_bytes().to_vec();
    let rows = vec![vec![
        cell(0x4110_0000_0000_0000),
        cell(0x4110_0000_0000_0000),
        cell(0x4110_0000_0000_0000),
        cell(0x4110_0000_0000_0000),
        cell(0x4110_0000_0000_0000),
    ]];
    let input = write(dir.path(), "kinds.xpt", &single(variables, rows));
    let info = iqleb_core::inspect(&input, None).unwrap();
    let types: Vec<String> = info.columns.iter().map(|c| c.ui_type.to_string()).collect();
    assert_eq!(types, ["date", "date", "timestamp", "float", "float"]);
}

#[test]
fn a_declared_date_that_is_not_a_whole_day_is_refused_by_column() {
    let dir = tempfile::tempdir().unwrap();
    let variable = Variable {
        format: "DATE",
        format_width: 9,
        ..numeric("when", 8)
    };
    let rows = vec![vec![0x4118_0000_0000_0000u64.to_be_bytes().to_vec()]];
    let input = write(dir.path(), "half.xpt", &single(vec![variable], rows));
    let message = convert_file(&input, OutputFormat::Csv)
        .unwrap_err()
        .to_string();
    assert!(message.contains("column 'when'"), "{message}");
}

#[test]
fn a_display_format_keeps_only_the_width_and_name_it_declares() {
    let dir = tempfile::tempdir().unwrap();
    let variables = vec![
        Variable {
            format: "DATE",
            ..numeric("named", 8)
        },
        Variable {
            format_width: 8,
            ..numeric("sized", 8)
        },
    ];
    let one = 0x4110_0000_0000_0000u64.to_be_bytes().to_vec();
    let rows = vec![vec![one.clone(), one]];
    let input = write(dir.path(), "edges.xpt", &single(variables, rows));
    let (arrow, _) = convert_file(&input, OutputFormat::Arrow).unwrap();
    assert_eq!(
        metadata_of(&arrow, "named")["iqleb.sas.display_format"],
        "DATE."
    );
    assert_eq!(
        metadata_of(&arrow, "sized")["iqleb.sas.display_format"],
        "8."
    );
}

#[test]
fn the_note_counts_only_the_columns_that_carry_a_label_or_a_format() {
    let dir = tempfile::tempdir().unwrap();
    let variables = vec![
        Variable {
            label: "Labelled",
            ..numeric("a", 8)
        },
        Variable {
            format: "BEST",
            format_width: 12,
            ..numeric("b", 8)
        },
        numeric("c", 8),
    ];
    let one = 0x4110_0000_0000_0000u64.to_be_bytes().to_vec();
    let rows = vec![vec![one.clone(), one.clone(), one]];
    let input = write(dir.path(), "some.xpt", &single(variables, rows));
    let (_, report) = convert_file(&input, OutputFormat::Csv).unwrap();
    let text = report.notes.join("\n");
    assert!(text.contains("variable labels on 1 columns"), "{text}");
    assert!(text.contains("display formats on 1 columns"), "{text}");
}

#[test]
fn a_blank_last_row_that_fills_a_whole_record_is_kept() {
    let dir = tempfile::tempdir().unwrap();
    let rows = vec![vec![text("a", 80)], vec![text("", 80)]];
    let input = write(
        dir.path(),
        "wide.xpt",
        &single(vec![character("t", 80)], rows),
    );
    let (output, report) = convert_file(&input, OutputFormat::Csv).unwrap();
    assert_eq!(report.rows, 2);
    assert_eq!(std::fs::read_to_string(output).unwrap(), "t\na\n\"\"\n");
}
