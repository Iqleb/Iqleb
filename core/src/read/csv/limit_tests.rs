use crate::convert::admission::MAX_BATCH_BYTES;

use crate::format::{CsvOptions, InputFormat};
use crate::IqlebError;

use super::header::{COLUMN_BUDGET, COLUMN_STATE_BYTES, NAME_BUDGET};
use super::open;
use super::quotes::RECORD_LIMIT;

fn open_with_record_limit(
    limit: usize,
    name: &str,
    content: &[u8],
    csv: &CsvOptions,
) -> Result<usize, IqlebError> {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(name);
    std::fs::write(&path, content).unwrap();
    RECORD_LIMIT.set(limit);
    let source = open(&path, InputFormat::from_path(&path).unwrap(), csv, &[]);
    let rows = source.and_then(|source| {
        source
            .batches
            .map(|batch| batch.map(|batch| batch.num_rows()))
            .sum::<Result<usize, IqlebError>>()
    });
    RECORD_LIMIT.set(MAX_BATCH_BYTES);
    rows
}

fn open_with_column_budget(
    budget: usize,
    name: &str,
    content: &[u8],
    csv: &CsvOptions,
) -> Result<usize, IqlebError> {
    COLUMN_BUDGET.set(Some(budget));
    let rows = open_with_record_limit(MAX_BATCH_BYTES, name, content, csv);
    COLUMN_BUDGET.set(None);
    rows
}

fn batch_row_counts(name: &str, content: &[u8]) -> Vec<usize> {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(name);
    std::fs::write(&path, content).unwrap();
    open(
        &path,
        InputFormat::from_path(&path).unwrap(),
        &CsvOptions::default(),
        &[],
    )
    .unwrap()
    .batches
    .map(|batch| batch.unwrap().num_rows())
    .collect()
}

#[test]
fn a_wide_file_of_small_cells_is_not_read_a_few_rows_at_a_time() {
    let columns = 16_000;
    let content = format!("{}\n", ",".repeat(columns - 1)).repeat(401);
    let counts = batch_row_counts("wide.csv", content.as_bytes());
    assert_eq!(counts.iter().sum::<usize>(), 400);
    assert!(counts.len() <= 8, "{} batches", counts.len());
}

fn wide(columns: usize, rows: usize) -> String {
    let header = (0..columns).map(|i| format!("h{i}")).collect::<Vec<_>>();
    let row = vec!["1"; columns].join(",");
    format!("{}\n{}", header.join(","), format!("{row}\n").repeat(rows))
}

#[test]
fn a_header_whose_columns_exceed_the_budget_is_refused_before_any_row() {
    let budget = 100 * COLUMN_STATE_BYTES;
    for (name, content, csv) in [
        ("wide.csv", wide(101, 1), CsvOptions::default()),
        ("header_only.csv", wide(101, 0), CsvOptions::default()),
        ("commas.csv", ",".repeat(100) + "\n", CsvOptions::default()),
        (
            "headerless.csv",
            wide(101, 1),
            CsvOptions {
                has_header: false,
                ..CsvOptions::default()
            },
        ),
        (
            "commented.csv",
            format!("\n# note\n{}", wide(101, 1)),
            CsvOptions {
                comment: Some(b'#'),
                ..CsvOptions::default()
            },
        ),
    ] {
        let result = open_with_column_budget(budget, name, content.as_bytes(), &csv);
        let err = result.expect_err(name);
        assert_eq!(err.kind(), "needs-memory", "{name}: {err}");
        assert!(err.to_string().contains(name), "{err}");
        assert!(
            err.to_string().contains("101 delimited-text columns"),
            "{err}"
        );
    }
}

#[test]
fn a_header_within_the_budget_still_converts() {
    let budget = 100 * COLUMN_STATE_BYTES;
    let quoted = format!("\"{}\"\n1\n", "a,".repeat(500));
    for (name, content) in [
        ("fits.csv", wide(100, 2)),
        ("quoted.csv", quoted),
        ("blank_first.csv", format!("\n\n{}", wide(100, 1))),
    ] {
        let rows =
            open_with_column_budget(budget, name, content.as_bytes(), &CsvOptions::default());
        assert!(rows.is_ok(), "{name}: {rows:?}");
    }
}

fn assert_record_refused(result: Result<usize, IqlebError>, name: &str) {
    let err = result.expect_err(name);
    assert_eq!(err.kind(), "needs-memory", "{name}: {err}");
    assert!(err.to_string().contains(name), "{err}");
}

#[test]
fn a_first_line_past_the_record_bound_is_refused_whatever_the_options() {
    let line = "a".repeat(8_000);
    let option_sets = [
        CsvOptions::default(),
        CsvOptions {
            has_header: false,
            ..Default::default()
        },
        CsvOptions {
            all_strings: true,
            ..Default::default()
        },
        CsvOptions {
            delimiter: Some(b';'),
            ..Default::default()
        },
    ];
    for name in ["h.csv", "h.tsv", "h.psv", "h.txt"] {
        for csv in &option_sets {
            assert_record_refused(
                open_with_record_limit(4_096, name, line.as_bytes(), csv),
                name,
            );
        }
    }
}

#[test]
fn a_data_record_and_an_unclosed_quote_past_the_record_bound_are_refused() {
    let long = "a".repeat(8_000);
    for (name, content) in [
        ("row.csv", format!("id,v\n1,{long}")),
        ("quote.csv", format!("\"{long}")),
        (
            "late.csv",
            format!("a,b\n{}1,{long}", "1,2\n".repeat(10_100)),
        ),
        (
            "quoted_lines.csv",
            format!("id,v\n1,\"{}", "line\n".repeat(2_000)),
        ),
    ] {
        assert_record_refused(
            open_with_record_limit(4_096, name, content.as_bytes(), &CsvOptions::default()),
            name,
        );
    }
}

#[test]
fn a_byte_order_mark_and_a_sep_directive_do_not_hide_an_oversized_header() {
    let long = "a".repeat(8_000);
    let content = format!("\u{feff}sep=;\n{long}");
    assert_record_refused(
        open_with_record_limit(4_096, "sep.csv", content.as_bytes(), &CsvOptions::default()),
        "sep.csv",
    );
    let small = "\u{feff}sep=;\na;b\n1;2\n";
    assert_eq!(
        open_with_record_limit(4_096, "sep.csv", small.as_bytes(), &CsvOptions::default()).unwrap(),
        1
    );
}

#[test]
fn a_compressed_oversized_header_is_refused_like_a_plain_one() {
    use std::io::Write;
    let line = "a".repeat(8_000);
    type Compress = fn(&[u8]) -> Vec<u8>;
    let compressors: [(&str, Compress); 4] = [
        ("h.csv.gz", |raw| {
            let mut out = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
            out.write_all(raw).unwrap();
            out.finish().unwrap()
        }),
        ("h.csv.zst", |raw| zstd::encode_all(raw, 1).unwrap()),
        ("h.csv.bz2", |raw| {
            let mut out = bzip2::write::BzEncoder::new(Vec::new(), bzip2::Compression::fast());
            out.write_all(raw).unwrap();
            out.finish().unwrap()
        }),
        ("h.csv.xz", |raw| {
            let mut out = liblzma::write::XzEncoder::new(Vec::new(), 1);
            out.write_all(raw).unwrap();
            out.finish().unwrap()
        }),
    ];
    for (name, compress) in compressors {
        assert_record_refused(
            open_with_record_limit(
                4_096,
                name,
                &compress(line.as_bytes()),
                &CsvOptions::default(),
            ),
            name,
        );
    }
}

#[test]
fn records_within_the_bound_convert_however_large_the_file_is() {
    let wide: String = (0..4_096)
        .map(|i| format!("column_name_{i:04}_{}", "x".repeat(8)))
        .collect::<Vec<_>>()
        .join(",");
    let wide_content = format!("{wide}\n{}\n", vec!["1"; 4_096].join(","));
    let many: String = (0..20_000).map(|i| format!("{i},{i}\n")).collect();
    let quoted = format!("a,b\n1,\"{}\"\n2,x\r\n3,y\r4,z\n", "ab\r\n".repeat(500));
    for (name, content, limit, rows) in [
        ("wide.csv", wide_content, 200_000, 1),
        ("many.csv", format!("a,b\n{many}"), 4_096, 20_000),
        ("quoted.csv", quoted, 4_096, 4),
    ] {
        assert_eq!(
            open_with_record_limit(limit, name, content.as_bytes(), &CsvOptions::default())
                .unwrap(),
            rows,
            "{name}"
        );
    }
}

fn open_with_name_budget(
    budget: usize,
    name: &str,
    content: &[u8],
    csv: &CsvOptions,
) -> Result<usize, IqlebError> {
    NAME_BUDGET.set(Some(budget));
    let rows = open_with_record_limit(MAX_BATCH_BYTES, name, content, csv);
    NAME_BUDGET.set(None);
    rows
}

fn charge_of(columns: usize, name_bytes: usize) -> usize {
    columns * COLUMN_STATE_BYTES + name_bytes * 9
}

#[test]
fn a_header_whose_charge_equals_the_name_budget_converts_and_one_byte_over_is_refused() {
    let content = format!("{}\n1\n", "n".repeat(500));
    let charge = charge_of(1, 500);
    let at = open_with_name_budget(charge, "at.csv", content.as_bytes(), &CsvOptions::default());
    assert_eq!(at.unwrap(), 1);
    let over = open_with_name_budget(
        charge - 1,
        "over.csv",
        content.as_bytes(),
        &CsvOptions::default(),
    );
    let err = over.expect_err("one byte over");
    assert_eq!(err.kind(), "needs-memory", "{err}");
    assert!(err.to_string().contains("over.csv"), "{err}");
    assert!(
        err.to_string()
            .contains("500 bytes of delimited-text column names"),
        "{err}"
    );
}

#[test]
fn a_header_of_few_long_names_is_refused_where_many_short_names_are_not() {
    let few = format!("{},{}\n1,2\n", "a".repeat(3000), "b".repeat(3000));
    let many = format!("{}\n1,1,1,1,1,1,1,1,1,1\n", "c0,c1,c2,c3,c4,c5,c6,c7,c8,c9");
    let budget = 55_000;
    let refused = open_with_name_budget(budget, "few.csv", few.as_bytes(), &CsvOptions::default());
    assert_eq!(refused.expect_err("long names").kind(), "needs-memory");
    let kept = open_with_name_budget(budget, "many.csv", many.as_bytes(), &CsvOptions::default());
    assert_eq!(kept.unwrap(), 1);
}

#[test]
fn the_charge_counts_name_bytes_not_quotes_delimiters_or_line_ends() {
    let csv_escape = CsvOptions {
        escape: Some(b'\\'),
        ..CsvOptions::default()
    };
    let default = CsvOptions::default();
    let comment = CsvOptions {
        comment: Some(b'#'),
        ..CsvOptions::default()
    };
    for (name, content, csv, name_bytes, columns) in [
        ("comment.csv", "# note\nab,cd\n1,2\n", &comment, 4, 2),
        ("plain.csv", "abc,de\n1,2\n", &default, 5, 2),
        ("quoted.csv", "\"abc\",\"d,e\"\n1,2\n", &default, 6, 2),
        ("crlf.csv", "abc,de\r\n1,2\r\n", &default, 5, 2),
        ("doubled.csv", "\"a\"\"b\",c\n1,2\n", &default, 4, 2),
        ("escaped.csv", "\"a\\\"b\",c\n1,2\n", &csv_escape, 5, 2),
        ("header_only.csv", "abc,de\n", &default, 5, 2),
        ("bom.csv", "\u{feff}abc,de\n1,2\n", &default, 5, 2),
        ("quoted_newline.csv", "\"a\nb\",c\n1,2\n", &default, 4, 2),
        ("empty_names.csv", ",,\n,,\n", &default, 0, 3),
    ] {
        let charge = charge_of(columns, name_bytes);
        let at = open_with_name_budget(charge, name, content.as_bytes(), csv);
        assert!(at.is_ok(), "{name} at the charge: {at:?}");
        let over = open_with_name_budget(charge - 1, name, content.as_bytes(), csv);
        assert!(over.is_err(), "{name} one byte under the charge");
    }
}
