use super::support::*;
use iqleb_core::CsvOptions;

const LAYOUT: &str = "6,5,8";

fn read(dir: &std::path::Path, name: &str, bytes: &[u8], csv: &CsvOptions) -> String {
    let path = write(dir, name, bytes);
    to_csv(&path, csv).expect("conversion succeeds")
}

#[test]
fn lf_and_crlf_endings_convert_alike() {
    let dir = tempfile::tempdir().unwrap();
    let lf = b"id    name price\n1     Ada     3.50\n22    Bo     10.00\n";
    let crlf = String::from_utf8(lf.to_vec())
        .unwrap()
        .replace('\n', "\r\n");
    let layout = widths("6,5,8");
    let a = read(dir.path(), "lf.txt", lf, &layout);
    let b = read(dir.path(), "crlf.txt", crlf.as_bytes(), &layout);
    assert_eq!(a, "id,name,price\n1,Ada,3.50\n22,Bo,10.00\n");
    assert_eq!(a, b);
}

#[test]
fn padding_is_trimmed_per_field_and_inner_spaces_are_kept() {
    let dir = tempfile::tempdir().unwrap();
    let csv = read(
        dir.path(),
        "pad.fwf",
        b"id    name price\n  7   Al Bo    1  \n",
        &widths(LAYOUT),
    );
    assert_eq!(csv, "id,name,price\n7,Al Bo,1\n");
}

#[test]
fn a_ragged_last_line_fills_missing_fields_with_empty_cells() {
    let dir = tempfile::tempdir().unwrap();
    let csv = read(
        dir.path(),
        "ragged.fwf",
        b"id    name price\n1     Ada     3.50\n2     B",
        &widths(LAYOUT),
    );
    assert_eq!(csv, "id,name,price\n1,Ada,3.50\n2,B,\n");
}

#[test]
fn multi_byte_text_counts_characters_not_bytes() {
    let dir = tempfile::tempdir().unwrap();
    let csv = read(
        dir.path(),
        "wide.fwf",
        "id    name price\n1     Zoë     3.50\n2     日本語   1.00\n".as_bytes(),
        &widths(LAYOUT),
    );
    assert_eq!(csv, "id,name,price\n1,Zoë,3.50\n2,日本語,1.00\n");
}

#[test]
fn start_end_pairs_skip_the_gaps_between_columns() {
    let dir = tempfile::tempdir().unwrap();
    let csv = read(
        dir.path(),
        "pairs.dat",
        b"id name price\n1  Ada  3.50\n",
        &widths("1-2,4-7,9-13"),
    );
    assert_eq!(csv, "id,name,price\n1,Ada,3.50\n");
}

#[test]
fn without_a_header_line_columns_are_numbered() {
    let dir = tempfile::tempdir().unwrap();
    let csv = read(
        dir.path(),
        "nohead.fwf",
        b"1     Ada     3.50\n",
        &CsvOptions {
            has_header: false,
            ..widths(LAYOUT)
        },
    );
    assert_eq!(csv, "column_1,column_2,column_3\n1,Ada,3.50\n");
}

#[test]
fn quotes_commas_and_leading_zeros_survive_as_text() {
    let dir = tempfile::tempdir().unwrap();
    let csv = read(
        dir.path(),
        "text.fwf",
        b"id    note  \n007   a,\"b\"\n",
        &widths("6,7"),
    );
    assert_eq!(csv, "id,note\n007,\"a,\"\"b\"\"\"\n");
}

#[test]
fn declared_column_types_apply_to_fixed_width_cells() {
    let dir = tempfile::tempdir().unwrap();
    let path = write(
        dir.path(),
        "typed.fwf",
        b"id    name price\n1     Ada     3.50\n",
    );
    let csv = CsvOptions {
        column_types: vec![("id".into(), iqleb_core::ColumnType::Int64)],
        ..widths(LAYOUT)
    };
    let output = path.with_extension("parquet");
    let options = iqleb_core::ConvertOptions {
        to: iqleb_core::OutputFormat::Parquet,
        csv,
        ..Default::default()
    };
    iqleb_core::convert(&path, &output, &options, |_| {}).unwrap();
    let info = iqleb_core::inspect(&output, None).unwrap();
    let types: Vec<_> = info.columns.iter().map(|c| c.ui_type.to_string()).collect();
    assert_eq!(types, ["integer", "string", "string"]);
}

#[test]
fn a_fixed_width_file_without_a_layout_refuses() {
    let dir = tempfile::tempdir().unwrap();
    let path = write(dir.path(), "none.fwf", b"id\n1\n");
    let message = refusal(&path, &CsvOptions::default());
    assert!(message.contains("--fixed-widths"), "{message}");
}

#[test]
fn a_single_column_layout_keeps_empty_lines_as_rows() {
    let dir = tempfile::tempdir().unwrap();
    let csv = read(dir.path(), "one.fwf", b"v\na\n\nb\n", &widths("3"));
    assert_eq!(csv, "v\na\n\"\"\nb\n");
}

#[test]
fn a_line_of_wide_characters_is_kept_whole() {
    let dir = tempfile::tempdir().unwrap();
    let csv = read(
        dir.path(),
        "wide.fwf",
        "abc\n😀😀😀\n".as_bytes(),
        &widths("1,1,1"),
    );
    assert_eq!(csv, "a,b,c\n😀,😀,😀\n");
}

#[test]
fn a_carriage_return_ends_an_unterminated_last_line_inside_its_field() {
    let dir = tempfile::tempdir().unwrap();
    let csv = read(dir.path(), "cr.fwf", b"id \nab\r", &widths("3"));
    assert_eq!(csv, "id\n\"ab\r\"\n");
}

#[test]
fn a_file_larger_than_one_output_chunk_converts_every_record_once() {
    let dir = tempfile::tempdir().unwrap();
    let rows = 30_000;
    let mut input = b"id  \n".to_vec();
    let mut expected = String::from("id\n");
    for n in 0..rows {
        input.extend_from_slice(format!("{:<4}\n", n % 10_000).as_bytes());
        expected.push_str(&format!("{}\n", n % 10_000));
    }
    let csv = read(dir.path(), "chunks.fwf", &input, &widths("4"));
    assert_eq!(csv, expected);
}

#[test]
fn a_cell_that_starts_with_a_quote_is_quoted_and_doubled() {
    let dir = tempfile::tempdir().unwrap();
    let csv = read(dir.path(), "q.fwf", b"v   \n\"ab \ncd  \n", &widths("4"));
    assert_eq!(csv, "v\n\"\"\"ab\"\ncd\n");
}

#[test]
fn a_cell_with_only_a_comma_is_quoted() {
    let dir = tempfile::tempdir().unwrap();
    let csv = read(dir.path(), "c.fwf", b"v   \na,b \n", &widths("4"));
    assert_eq!(csv, "v\n\"a,b\"\n");
}
