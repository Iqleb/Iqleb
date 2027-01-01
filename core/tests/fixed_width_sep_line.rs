use std::sync::Arc;

use iqleb_core::{convert, ConvertOptions, FixedWidths, OutputFormat};

fn converted(name: &str, text: &str, widths: Option<&str>, has_header: bool) -> String {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join(name);
    std::fs::write(&input, text).unwrap();
    let output = dir.path().join("out.csv");
    let mut options = ConvertOptions {
        to: OutputFormat::Csv,
        ..Default::default()
    };
    options.csv.has_header = has_header;
    options.csv.fixed_widths = widths.map(|widths| Arc::new(FixedWidths::parse(widths).unwrap()));
    convert(&input, &output, &options, |_| {}).unwrap();
    std::fs::read_to_string(output).unwrap()
}

#[test]
fn a_first_fixed_width_line_like_a_delimiter_line_is_a_record() {
    for name in ["in.fwf", "in.txt"] {
        let out = converted(name, "sep=A\nrow_1\nrow_2\n", Some("5"), false);
        assert_eq!(out.lines().count(), 4, "{name}: {out}");
        for line in ["sep=A", "row_1", "row_2"] {
            assert!(out.lines().any(|found| found == line), "{name}: {out}");
        }
    }
}

#[test]
fn a_first_fixed_width_line_like_a_delimiter_line_is_the_header() {
    let out = converted("in.fwf", "sep=A\nrow_1\nrow_2\n", Some("5"), true);
    assert_eq!(out, "\"sep=A\"\nrow_1\nrow_2\n");
}

#[test]
fn a_first_fixed_width_line_like_a_delimiter_line_is_cut_into_its_columns() {
    let out = converted("in.fwf", "sep=;\nr1 a1\nr2 a2\n", Some("3,2"), true);
    assert_eq!(out, "sep,=;\nr1,a1\nr2,a2\n");
}

#[test]
fn the_same_line_still_names_the_delimiter_of_delimited_text() {
    let out = converted("in.txt", "sep=;\na;b\n1;2\n", None, true);
    assert_eq!(out, "a,b\n1,2\n");
}
