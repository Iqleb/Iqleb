use iqleb_core::OutputFormat;

use super::support::{convert_file, numeric, single, write, Variable};

fn cell(value: u64) -> Vec<u8> {
    value.to_be_bytes().to_vec()
}

const ONE: u64 = 0x4110_0000_0000_0000;
const SECONDS_1_01_01: u64 = 0x43E4_D000_0000_0000;

fn formatted<'a>(format: &'a str) -> Variable<'a> {
    Variable {
        format,
        format_width: 9,
        ..numeric("v", 8)
    }
}

fn csv_for(format: &str, value: u64) -> String {
    let dir = tempfile::tempdir().unwrap();
    let input = write(
        dir.path(),
        "one.xpt",
        &single(vec![formatted(format)], vec![vec![cell(value)]]),
    );
    let (output, _) = convert_file(&input, OutputFormat::Csv).unwrap();
    std::fs::read_to_string(output).unwrap()
}

fn type_of(format: &str) -> String {
    let dir = tempfile::tempdir().unwrap();
    let input = write(
        dir.path(),
        "type.xpt",
        &single(vec![formatted(format)], vec![vec![cell(ONE)]]),
    );
    iqleb_core::inspect(&input, None).unwrap().columns[0]
        .ui_type
        .to_string()
}

#[test]
fn every_listed_date_format_becomes_a_date() {
    for format in [
        "DATE", "DDMMYY", "MMDDYY", "YYMMDD", "MONYY", "WORDDATE", "WORDDATX", "WEEKDATE",
        "WEEKDATX", "EURDFDE", "E8601DA", "B8601DA",
    ] {
        assert_eq!(type_of(format), "date", "{format}");
        assert_eq!(csv_for(format, ONE), "v\n1960-01-02\n", "{format}");
    }
}

#[test]
fn every_listed_datetime_format_becomes_a_timestamp() {
    for format in ["DATETIME", "DATEAMPM", "MDYAMPM", "E8601DT", "B8601DT"] {
        assert_eq!(type_of(format), "timestamp", "{format}");
        assert_eq!(csv_for(format, ONE), "v\n1960-01-01T00:00:01\n", "{format}");
    }
}

#[test]
fn a_date_format_with_a_separator_letter_becomes_a_date() {
    for base in ["DDMMYY", "MMDDYY", "YYMMDD"] {
        for separator in ["B", "C", "D", "N", "P", "S"] {
            let format = format!("{base}{separator}");
            assert_eq!(type_of(&format), "date", "{format}");
            assert_eq!(csv_for(&format, ONE), "v\n1960-01-02\n", "{format}");
        }
    }
}

#[test]
fn the_older_names_of_the_iso_formats_are_read_like_the_new_ones() {
    assert_eq!(csv_for("IS8601DA", ONE), "v\n1960-01-02\n");
    assert_eq!(csv_for("IS8601DT", ONE), "v\n1960-01-01T00:00:01\n");
}

#[test]
fn time_formats_stay_numbers_of_seconds() {
    for format in ["TIME", "HHMM", "E8601TM", "B8601TM"] {
        assert_eq!(type_of(format), "float", "{format}");
        assert_eq!(csv_for(format, SECONDS_1_01_01), "v\n3661.0\n", "{format}");
    }
}

#[test]
fn a_format_name_is_matched_without_its_width_and_in_upper_case() {
    let dir = tempfile::tempdir().unwrap();
    let variable = Variable {
        format: "worddate",
        format_width: 18,
        ..numeric("v", 8)
    };
    let input = write(
        dir.path(),
        "case.xpt",
        &single(vec![variable], vec![vec![cell(ONE)]]),
    );
    let info = iqleb_core::inspect(&input, None).unwrap();
    assert_eq!(info.columns[0].ui_type.to_string(), "float");
}

#[test]
fn formats_that_are_not_listed_stay_numbers() {
    for format in [
        "BEST", "DTDATE", "TIMEAMPM", "TOD", "MMYY", "E8601DN", "IS8601DN", "IS8601TM", "YYMMDDX",
        "YYMMDDNN", "MMYYN",
    ] {
        assert_eq!(type_of(format), "float", "{format}");
    }
}
