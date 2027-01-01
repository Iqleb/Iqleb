use super::support::*;
use crate::common;
use crate::common::options::options_for;
use common::{inspect, schema_of};

#[test]
fn gzipped_csv_reads_like_plain_csv() {
    let dir = tempfile::tempdir().unwrap();
    let gz = gzip(dir.path(), "data.csv.gz", CSV.as_bytes());

    let info = inspect(&gz);
    assert_eq!(info.format.to_string(), "CSV");
    assert_eq!(info.row_count, Some(3));
    assert_eq!(
        schema_of(&info),
        vec![
            ("id".to_string(), "integer".to_string()),
            ("name".to_string(), "string".to_string()),
            ("score".to_string(), "float".to_string()),
        ]
    );
    assert_eq!(info.sample[0][1], Some("Amina".to_string()));
}

#[test]
fn gzipped_csv_converts_to_parquet() {
    let dir = tempfile::tempdir().unwrap();
    let gz = gzip(dir.path(), "data.csv.gz", CSV.as_bytes());
    let out = dir.path().join("data.parquet");

    let opts = options_for(iqleb_core::OutputFormat::Parquet);
    let report = iqleb_core::convert(&gz, &out, &opts, |_| {}).expect("convert .csv.gz");
    assert_eq!(report.rows, 3);
    assert_eq!(inspect(&out).row_count, Some(3));
}

#[test]
fn zstd_csv_converts_to_jsonl() {
    let dir = tempfile::tempdir().unwrap();
    let zst = zstd_file(dir.path(), "data.csv.zst", CSV.as_bytes());
    let out = dir.path().join("data.jsonl");

    let opts = options_for(iqleb_core::OutputFormat::Jsonl);
    let report = iqleb_core::convert(&zst, &out, &opts, |_| {}).expect("convert .csv.zst");
    assert_eq!(report.rows, 3);
    let text = std::fs::read_to_string(&out).unwrap();
    assert_eq!(text.lines().count(), 3);
    assert!(text.contains("\"name\":\"Amina\""));
}

#[test]
fn gzipped_jsonl_converts_to_csv() {
    let dir = tempfile::tempdir().unwrap();
    let jsonl = "{\"a\":1,\"b\":\"x\"}\n{\"a\":2,\"b\":\"y\"}\n";
    let gz = gzip(dir.path(), "data.jsonl.gz", jsonl.as_bytes());
    let out = dir.path().join("data.csv");

    let opts = options_for(iqleb_core::OutputFormat::Csv);
    let report = iqleb_core::convert(&gz, &out, &opts, |_| {}).expect("convert .jsonl.gz");
    assert_eq!(report.rows, 2);
    assert_eq!(std::fs::read_to_string(&out).unwrap(), "a,b\n1,x\n2,y\n");
}

#[test]
fn bzip2_xz_and_lzma_csv_inputs_read_like_plain_csv() {
    let dir = tempfile::tempdir().unwrap();
    let inputs = [
        bzip2_file(dir.path(), "data.csv.bz2", CSV.as_bytes()),
        xz_file(dir.path(), "data.CSV.XZ", CSV.as_bytes()),
        lzma_file(dir.path(), "data.csv.lzma", CSV.as_bytes()),
    ];

    for input in inputs {
        let info = inspect(&input);
        assert_eq!(info.format.to_string(), "CSV", "{}", input.display());
        assert_eq!(info.row_count, Some(3), "{}", input.display());
        assert_eq!(info.sample[0][1], Some("Amina".to_string()));
    }
}

#[test]
fn a_compression_wrapper_still_opens_every_streaming_text_format() {
    let dir = tempfile::tempdir().unwrap();
    for (name, content) in [
        ("data.csv.gz", "id,name\n1,Amina\n"),
        ("data.tsv.gz", "id\tname\n1\tAmina\n"),
        ("data.psv.gz", "id|name\n1|Amina\n"),
        ("data.txt.gz", "id,name\n1,Amina\n"),
        ("data.json.gz", "[{\"id\":1,\"name\":\"Amina\"}]"),
        ("data.jsonl.gz", "{\"id\":1,\"name\":\"Amina\"}\n"),
        ("data.ndjson.gz", "{\"id\":1,\"name\":\"Amina\"}\n"),
    ] {
        let wrapped = gzip(dir.path(), name, content.as_bytes());
        assert_eq!(inspect(&wrapped).row_count, Some(1), "{name}");
    }
}

#[test]
fn a_lone_cr_sep_directive_survives_every_compression_wrapper() {
    let dir = tempfile::tempdir().unwrap();
    let content = b"sep=;\rid;name\r1;Amina\r";
    for wrapped in [
        gzip(dir.path(), "a.csv.gz", content),
        zstd_file(dir.path(), "b.csv.zst", content),
        bzip2_file(dir.path(), "c.csv.bz2", content),
        xz_file(dir.path(), "d.csv.xz", content),
    ] {
        let info = inspect(&wrapped);
        let names: Vec<_> = info.columns.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(names, ["id", "name"], "{wrapped:?}");
        assert_eq!(info.row_count, Some(1), "{wrapped:?}");
    }
}

#[test]
fn gzipped_csv_with_leading_bom_is_handled() {
    let dir = tempfile::tempdir().unwrap();
    let mut with_bom = vec![0xEF, 0xBB, 0xBF];
    with_bom.extend_from_slice(CSV.as_bytes());
    let gz = gzip(dir.path(), "bom.csv.gz", &with_bom);

    let info = inspect(&gz);
    assert_eq!(info.columns[0].name, "id");
    assert_eq!(info.row_count, Some(3));
}
