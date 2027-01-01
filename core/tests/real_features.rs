use crate::common::options::options_for;
use flate2::write::GzEncoder;
use flate2::Compression as GzLevel;
use iqleb_core::{
    convert, convert_to_writer, Codec, ConvertOptions, OutputFormat, SheetSelector,
    MAX_ROW_GROUP_SIZE,
};
use parquet::arrow::arrow_reader::ParquetRecordBatchReaderBuilder;
use std::collections::HashSet;
use std::fs::File;
use std::io::Write;
use std::path::Path;

use crate::common;
use common::{convert_to, inspect, schema_of, write_file};

fn gz(bytes: &[u8]) -> Vec<u8> {
    let mut enc = GzEncoder::new(Vec::new(), GzLevel::default());
    enc.write_all(bytes).unwrap();
    enc.finish().unwrap()
}

fn zst(bytes: &[u8]) -> Vec<u8> {
    zstd::stream::encode_all(bytes, 0).unwrap()
}

fn parquet_probe(path: &Path) -> (usize, usize) {
    let file = File::open(path).unwrap_or_else(|e| panic!("open {}: {e}", path.display()));
    let builder = ParquetRecordBatchReaderBuilder::try_new(file).expect("valid parquet");
    let mut reader = builder.build().unwrap();
    let mut rows = 0usize;
    let mut drained = 0usize;
    while let Some(batch) = reader.next().transpose().unwrap() {
        rows += batch.num_rows();
        for col in batch.columns() {
            drained += col.len();
        }
    }
    (rows, drained)
}

fn row_groups(path: &Path) -> usize {
    let file = File::open(path).unwrap();
    let builder = ParquetRecordBatchReaderBuilder::try_new(file).unwrap();
    builder.metadata().num_row_groups()
}

fn rows_csv(n: usize) -> String {
    let mut s = String::from("n,value\n");
    for i in 0..n {
        s.push_str(&format!("{i},value {i}\n"));
    }
    s
}

#[test]
fn every_parquet_codec_round_trips_identically() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "in.csv",
        "id,name,score\n1,alice,9.5\n2,bob,7.25\n3,carol,10.0\n",
    );
    let mut fingerprints = HashSet::new();
    let codecs = [Codec::Gzip, Codec::Lz4, Codec::None, Codec::Snappy];
    for (i, codec) in codecs.iter().enumerate() {
        let out = dir.path().join(format!("out-{i}.parquet"));
        let opts = ConvertOptions {
            to: OutputFormat::Parquet,
            codec: *codec,
            ..Default::default()
        };
        convert(&input, &out, &opts, |_| {}).unwrap_or_else(|e| panic!("{codec:?}: {e}"));
        let (rows, drained) = parquet_probe(&out);
        assert_eq!(rows, 3, "{codec:?} changed the row count");
        assert!(drained > 0, "{codec:?} produced an empty page");
        fingerprints.insert(std::fs::read(&out).unwrap());
    }
    assert!(
        fingerprints.len() > 1,
        "all codecs produced byte-identical files; the codec option is inert"
    );
}

#[test]
fn row_group_size_shapes_the_file_on_disk() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "big.csv", rows_csv(50_000));

    let small = dir.path().join("small-groups.parquet");
    convert(
        &input,
        &small,
        &ConvertOptions {
            to: OutputFormat::Parquet,
            row_group_size: 1_024,
            ..Default::default()
        },
        |_| {},
    )
    .unwrap();
    assert!(
        row_groups(&small) > 10,
        "50k rows at row_group_size=1024 must produce multiple row groups, got {}",
        row_groups(&small)
    );
    assert_eq!(parquet_probe(&small).0, 50_000);

    let single = dir.path().join("single-group.parquet");
    convert(
        &input,
        &single,
        &ConvertOptions {
            to: OutputFormat::Parquet,
            row_group_size: MAX_ROW_GROUP_SIZE,
            ..Default::default()
        },
        |_| {},
    )
    .unwrap();
    assert_eq!(
        row_groups(&single),
        1,
        "50k rows at the max row_group_size must stay in one group"
    );
    assert_eq!(parquet_probe(&single).0, 50_000);

    let small_csv = convert_to(&small, OutputFormat::Csv);
    let single_csv = convert_to(&single, OutputFormat::Csv);
    assert_eq!(
        std::fs::read_to_string(&small_csv).unwrap(),
        std::fs::read_to_string(&single_csv).unwrap(),
        "parquet files with different row group sizes must decode to identical data"
    );
}

#[test]
fn arabic_and_cjk_survive_csv_parquet_csv_round_trip() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "in.csv",
        "الاسم,name,备注\nمرحبا,alice,数据\nعالم,bob,转换\n",
    );
    let parquet = convert_to(&input, OutputFormat::Parquet);
    let csv_out = convert_to(&parquet, OutputFormat::Csv);
    let text = std::fs::read_to_string(&csv_out).unwrap();
    for needle in ["الاسم", "مرحبا", "عالم", "name", "备注", "数据", "转换"] {
        assert!(
            text.contains(needle),
            "CSV→Parquet→CSV lost {needle:?}: {text:?}"
        );
    }
}

#[test]
fn arabic_and_cjk_survive_json_csv_json_round_trip() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "in.json",
        "[{\"الاسم\":\"مرحبا\",\"name\":\"数据转换\"},{\"الاسم\":\"عالم\",\"name\":\"ترميز\"}]",
    );
    let csv = convert_to(&input, OutputFormat::Csv);
    let json = convert_to(&csv, OutputFormat::Json);
    let text = std::fs::read_to_string(&json).unwrap();
    for needle in ["مرحبا", "عالم", "数据转换", "ترميز"] {
        assert!(
            text.contains(needle),
            "JSON→CSV→JSON lost {needle:?}: {text:?}"
        );
    }
}

#[test]
fn compressed_input_extension_matrix() {
    let dir = tempfile::tempdir().unwrap();
    let tsv = write_file(dir.path(), "t.tsv.gz", gz(b"a\tb\n1\t2\n"));
    assert_eq!(
        inspect(&convert_to(&tsv, OutputFormat::Parquet)).row_count,
        Some(1)
    );
    let txt = write_file(dir.path(), "t.txt.gz", gz(b"name,age\nx,1\n"));
    assert_eq!(
        inspect(&convert_to(&txt, OutputFormat::Parquet)).row_count,
        Some(1)
    );
    let ndj = write_file(
        dir.path(),
        "n.ndjson.zst",
        zst(b"{\"a\":1}\n{\"a\":2}\n{\"a\":3}\n"),
    );
    assert_eq!(
        inspect(&convert_to(&ndj, OutputFormat::Parquet)).row_count,
        Some(3)
    );
    let z = write_file(dir.path(), "t.csv.zstd", zst(b"name\nx\n"));
    assert_eq!(
        inspect(&convert_to(&z, OutputFormat::Parquet)).row_count,
        Some(1)
    );
}

#[test]
fn ndjson_extension_converts_end_to_end() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "data.ndjson",
        "{\"id\":1,\"ok\":true}\n{\"id\":2,\"ok\":false}\n",
    );
    let out = convert_to(&input, OutputFormat::Parquet);
    let info = inspect(&out);
    assert_eq!(info.row_count, Some(2));
    assert_eq!(
        schema_of(&info),
        vec![
            ("id".to_string(), "integer".to_string()),
            ("ok".to_string(), "boolean".to_string())
        ]
    );
}

#[test]
fn stdout_streaming_from_non_csv_inputs() {
    let dir = tempfile::tempdir().unwrap();
    let cases: &[(&str, &[u8], &str)] = &[
        ("a.json", b"[{\"x\":1}]", "x\n1\n"),
        ("b.jsonl", b"{\"x\":1}\n{\"x\":2}\n", "x\n1\n2\n"),
        ("c.tsv", b"x\ty\n1\t2\n", "x,y\n1,2\n"),
        ("d.txt", b"x,y\n1,2\n", "x,y\n1,2\n"),
    ];
    for (name, content, expect) in cases {
        let input = write_file(dir.path(), name, *content);
        let mut out = Vec::new();
        let opts = options_for(OutputFormat::Csv);
        convert_to_writer(&input, &opts, &mut out, |_| {})
            .unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!(String::from_utf8(out).unwrap(), *expect, "{name}");
    }
}

#[test]
fn inspect_reports_real_metadata_for_binary_outputs() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "in.csv", "id,name\n1,alice\n2,bob\n3,carol\n");
    for to in [
        OutputFormat::Parquet,
        OutputFormat::Arrow,
        OutputFormat::Xlsx,
    ] {
        let out = convert_to(&input, to);
        let info = inspect(&out);
        assert_eq!(info.row_count, Some(3), "{to:?} inspect row count");
        let names: Vec<String> = info.columns.iter().map(|c| c.name.clone()).collect();
        assert_eq!(
            names,
            vec!["id".to_string(), "name".to_string()],
            "{to:?} schema"
        );
        if to == OutputFormat::Xlsx {
            assert!(
                !info.sheet_names.is_empty(),
                "xlsx inspect must report sheet names"
            );
        } else {
            assert!(info.sheet_names.is_empty(), "{to:?} must not report sheets");
        }
    }
}

#[test]
fn date_column_survives_csv_parquet_csv_with_values_intact() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "in.csv",
        "date,amount\n2024-01-15,10\n2023-12-31,20\n",
    );
    let parquet = convert_to(&input, OutputFormat::Parquet);
    let info = inspect(&parquet);
    let date_col = info.columns.iter().find(|c| c.name == "date").unwrap();
    assert_eq!(
        date_col.ui_type.to_string(),
        "date",
        "date column demoted: {info:?}"
    );
    let csv_out = convert_to(&parquet, OutputFormat::Csv);
    let text = std::fs::read_to_string(&csv_out).unwrap();
    for needle in ["2024-01-15", "2023-12-31"] {
        assert!(text.contains(needle), "date lost through Parquet: {text:?}");
    }
}

#[test]
fn sheet_all_degrades_to_first_sheet_never_errors() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "in.csv", "a,b\n1,2\n");
    let out = dir.path().join("out.parquet");
    let opts = ConvertOptions {
        to: OutputFormat::Parquet,
        sheet: Some(SheetSelector::All),
        ..Default::default()
    };
    convert(&input, &out, &opts, |_| {}).unwrap();
    assert_eq!(inspect(&out).row_count, Some(1));
}

#[test]
fn empty_csv_is_a_clean_empty_input_error() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "empty.csv", b"");
    let out = dir.path().join("empty.parquet");
    let err = convert(&input, &out, &ConvertOptions::default(), |_| {})
        .expect_err("an empty csv must be rejected");
    assert_eq!(err.kind(), "empty-input");
}

#[test]
fn header_only_and_single_row_csv_convert() {
    let dir = tempfile::tempdir().unwrap();
    let header_only = write_file(dir.path(), "h.csv", "a,b\n");
    let h_out = convert_to(&header_only, OutputFormat::Parquet);
    assert_eq!(
        inspect(&h_out).row_count,
        Some(0),
        "header-only csv must yield 0 rows"
    );

    let single = write_file(dir.path(), "s.csv", "a,b\n1,2\n");
    let s_out = convert_to(&single, OutputFormat::Parquet);
    assert_eq!(inspect(&s_out).row_count, Some(1));
}

#[test]
fn one_byte_text_file_converts() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "tiny.txt", b"x");
    let info = inspect(&convert_to(&input, OutputFormat::Parquet));
    assert_eq!(info.row_count, Some(0));
    assert_eq!(info.columns.len(), 1);

    let input = write_file(
        dir.path(),
        "two.txt",
        b"x
y
",
    );
    let info = inspect(&convert_to(&input, OutputFormat::Parquet));
    assert_eq!(info.row_count, Some(1));
}
