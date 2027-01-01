use crate::common;

use common::utf16::utf16;
use common::write_file;
use iqleb_core::{inspect_with, CsvOptions};

const BOM: &str = "\u{feff}";

fn first_cells(name: &str, bytes: &[u8], has_header: bool) -> (String, Option<String>) {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), name, bytes);
    let csv = CsvOptions {
        has_header,
        ..Default::default()
    };
    let info = inspect_with(&input, None, &csv).unwrap();
    (info.columns[0].name.clone(), info.sample[0][0].clone())
}

fn utf8(marks: usize, body: &str) -> Vec<u8> {
    format!("{}{body}", BOM.repeat(marks)).into_bytes()
}

#[test]
fn a_second_leading_bom_stays_in_the_header_name() {
    for name in ["in.csv", "in.tsv", "in.psv", "in.txt"] {
        let delimiter = match name {
            "in.tsv" => "\t",
            "in.psv" => "|",
            _ => ",",
        };
        let body = format!("a{delimiter}b\nx{delimiter}y\n");
        let (header, _) = first_cells(name, &utf8(2, &body), true);
        assert_eq!(header, format!("{BOM}a"), "{name}");
        let (_, data) = first_cells(name, &utf8(2, &body), false);
        assert_eq!(data.as_deref(), Some(format!("{BOM}a").as_str()), "{name}");
    }
}

#[test]
fn a_third_leading_bom_keeps_two() {
    let (header, _) = first_cells("in.csv", &utf8(3, "a,b\nx,y\n"), true);
    assert_eq!(header, format!("{BOM}{BOM}a"));
}

#[test]
fn a_second_leading_bom_stays_before_a_quoted_header() {
    let (header, _) = first_cells("in.csv", &utf8(2, "\"a\",b\nx,y\n"), true);
    assert_eq!(header, format!("{BOM}a"));
    let (header, _) = first_cells("in.csv", &utf8(1, "\"\u{feff}a\",b\nx,y\n"), true);
    assert_eq!(header, format!("{BOM}a"));
}

#[test]
fn a_second_leading_bom_stays_in_utf16_headers() {
    for little_endian in [true, false] {
        let doubled = utf16(&format!("{BOM}a,b\nx,y\n"), true, little_endian);
        let (header, _) = first_cells("in.csv", &doubled, true);
        assert_eq!(header, format!("{BOM}a"), "little endian {little_endian}");
        let (_, data) = first_cells("in.csv", &doubled, false);
        assert_eq!(data.as_deref(), Some(format!("{BOM}a").as_str()));
        let single = utf16("a,b\nx,y\n", true, little_endian);
        assert_eq!(first_cells("in.csv", &single, true).0, "a");
    }
}

#[test]
fn a_second_leading_bom_stays_after_a_sep_directive() {
    let (header, _) = first_cells("in.csv", &utf8(1, "sep=;\n\u{feff}a;b\nx;y\n"), true);
    assert_eq!(header, format!("{BOM}a"));
}

#[test]
fn a_single_leading_bom_and_a_later_bom_are_unchanged() {
    let (header, data) = first_cells("in.csv", &utf8(1, "a,b\nx,y\n"), true);
    assert_eq!((header.as_str(), data.as_deref()), ("a", Some("x")));
    let (header, data) = first_cells("in.csv", b"a,b\n\xEF\xBB\xBFx,y\n", true);
    assert_eq!((header.as_str(), data.as_deref()), ("a", Some("\u{feff}x")));
    let (header, _) = first_cells("in.csv", b"a,b\nx,y\n", true);
    assert_eq!(header, "a");
}

#[test]
fn only_the_first_header_name_gains_the_second_bom() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "in.csv", utf8(2, "a,b,c\nx,y,z\n"));
    let info = inspect_with(&input, None, &CsvOptions::default()).unwrap();
    let names: Vec<_> = info.columns.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names, ["\u{feff}a", "b", "c"]);
}

#[test]
fn a_header_sharing_the_first_two_bytes_of_the_bom_is_unchanged() {
    let (header, _) = first_cells("in.csv", &utf8(1, "\u{fec0}a,b\nx,y\n"), true);
    assert_eq!(header, "\u{fec0}a");
}

#[test]
fn an_empty_first_header_after_two_marks_is_the_second_mark() {
    let (header, _) = first_cells("in.csv", &utf8(2, ",b\nx,y\n"), true);
    assert_eq!(header, BOM);
}

#[test]
fn a_second_leading_bom_stays_data_and_names_stay_generated_without_a_header() {
    for (name, delimiter) in [("in.csv", ","), ("in.tsv", "\t")] {
        let dir = tempfile::tempdir().unwrap();
        let input = write_file(
            dir.path(),
            name,
            utf8(2, &format!("a{delimiter}b\nx{delimiter}y\n")),
        );
        let csv = CsvOptions {
            has_header: false,
            ..Default::default()
        };
        let info = inspect_with(&input, None, &csv).unwrap();
        let names: Vec<_> = info.columns.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(names, ["column_1", "column_2"], "{name}");
        assert_eq!(info.sample[0][0].as_deref(), Some("\u{feff}a"), "{name}");
    }
}
