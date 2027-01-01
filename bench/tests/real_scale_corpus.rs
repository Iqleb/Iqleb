use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use arrow::ipc::reader::FileReader;
use iqleb_bench::real_scale::{fixtures, Tier};
use iqleb_core::archive::{ArchiveLimits, Codec, CodecReader, EntryReader};
use iqleb_core::{convert, ConversionCancellation, ConvertOptions, OutputFormat};
use parquet::basic::Compression;
use parquet::file::reader::{FileReader as _, SerializedFileReader};
use rusqlite::Connection;

const HEADER: &str = "id,account_id,amount,tax_rate,quantity,active,created_date,event_ts,region,category,status,note";

struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Self {
        let dir =
            std::env::temp_dir().join(format!("iqleb-real-scale-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn helper(args: &[&str], dir: &Path) -> Output {
    Command::new(env!("CARGO_BIN_EXE_iqleb_bench_corpus"))
        .args(args)
        .arg("--output-dir")
        .arg(dir)
        .stdin(Stdio::null())
        .output()
        .unwrap()
}

fn smoke(dir: &Path) -> String {
    let output = helper(&["generate", "--tier", "smoke"], dir);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}

#[test]
fn two_smoke_runs_write_identical_fixtures_and_metadata() {
    let (first, second) = (Scratch::new("first"), Scratch::new("second"));
    assert_eq!(smoke(&first.0), smoke(&second.0));
    for fixture in fixtures(Tier::Smoke) {
        let left = fs::read(first.0.join(fixture.relative_path)).unwrap();
        let right = fs::read(second.0.join(fixture.relative_path)).unwrap();
        assert!(!left.is_empty(), "{} is empty", fixture.id);
        assert!(left == right, "{} differs between runs", fixture.id);
    }
}

#[test]
fn metadata_lists_every_fixture_with_its_ground_truth() {
    let dir = Scratch::new("metadata");
    let metadata = smoke(&dir.0);
    assert!(metadata.starts_with(
        "{\"generator_version\":\"m6-v1\",\"tier\":\"smoke\",\"seed\":1337000001,\"entries\":["
    ));
    for fixture in fixtures(Tier::Smoke) {
        assert!(
            metadata.contains(&format!("\"id\":\"{}\"", fixture.id)),
            "{}",
            fixture.id
        );
    }
    assert!(metadata.contains("{\"table\":\"accounts\",\"rows\":1000,\"columns\":8}"));
    assert!(metadata.contains("\"rows\":5000,\"columns\":8,\"tables\":5,"));
    let csv = fs::read_to_string(dir.0.join("tabular/mixed.csv")).unwrap();
    assert_eq!(csv.lines().count(), 5_001);
    assert!(csv.starts_with(&format!("{HEADER}\n1,")));
    let jsonl = fs::read_to_string(dir.0.join("tabular/mixed.jsonl")).unwrap();
    assert_eq!(jsonl.lines().count(), 5_000);
    let leftovers: Vec<_> = fs::read_dir(dir.0.join("tabular"))
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|name| name.starts_with(".staging-"))
        .collect();
    assert!(leftovers.is_empty(), "{leftovers:?}");
}

#[test]
fn an_existing_fixture_needs_force() {
    let dir = Scratch::new("force");
    smoke(&dir.0);
    let refused = helper(&["generate", "--tier", "smoke"], &dir.0);
    assert_eq!(refused.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&refused.stderr).contains("--force"));
    let forced = helper(&["generate", "--tier", "smoke", "--force"], &dir.0);
    assert!(forced.status.success());
}

#[test]
fn an_unknown_tier_is_a_usage_error() {
    let dir = Scratch::new("usage");
    let output = helper(&["generate", "--tier", "huge"], &dir.0);
    assert_eq!(output.status.code(), Some(2));
}

#[test]
fn an_unknown_subcommand_is_a_usage_error() {
    let dir = Scratch::new("subcommand");
    let output = helper(&["paint", "--tier", "smoke"], &dir.0);
    assert_eq!(output.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&output.stderr).contains("unknown subcommand 'paint'"));
}

#[test]
fn a_staging_file_left_by_a_stopped_run_is_replaced() {
    let dir = Scratch::new("staging");
    let staging = dir.0.join("tabular/.staging-multi.sqlite");
    fs::create_dir_all(staging.parent().unwrap()).unwrap();
    fs::write(&staging, "left by a stopped run").unwrap();
    smoke(&dir.0);
    assert!(!staging.exists());
}

fn decoded(path: &Path, codec: Codec) -> Vec<u8> {
    let mut reader = CodecReader::open(
        codec,
        path,
        path,
        &ArchiveLimits::default(),
        &ConversionCancellation::new(),
    )
    .unwrap();
    reader.next_entry().unwrap().unwrap();
    let (mut body, mut chunk) = (Vec::new(), vec![0; 1 << 16]);
    loop {
        let read = reader.read_body(&mut chunk).unwrap();
        if read == 0 {
            return body;
        }
        body.extend_from_slice(&chunk[..read]);
    }
}

fn parquet_shape(path: &Path) -> (i64, usize, Compression) {
    let reader = SerializedFileReader::new(fs::File::open(path).unwrap()).unwrap();
    let metadata = reader.metadata().file_metadata();
    (
        metadata.num_rows(),
        metadata.schema_descr().num_columns(),
        reader.metadata().row_group(0).column(0).compression(),
    )
}

fn as_csv(path: &Path) -> String {
    let target = path.with_extension("readback.csv");
    let options = ConvertOptions {
        to: OutputFormat::Csv,
        ..ConvertOptions::default()
    };
    convert(path, &target, &options, |_| {}).unwrap();
    fs::read_to_string(&target).unwrap()
}

fn assert_table(text: &str, rows: u64, id: &str) {
    assert_eq!(text.lines().next(), Some(HEADER), "{id}");
    assert_eq!(text.lines().count() as u64, rows + 1, "{id}");
    assert!(
        text.lines().all(|line| line.splitn(12, ',').count() == 12),
        "{id}"
    );
}

#[test]
fn written_fixtures_hold_the_rows_and_columns_the_metadata_claims() {
    let dir = Scratch::new("readback");
    let metadata = smoke(&dir.0);
    let at = |relative: &str| dir.0.join(relative);
    for fixture in fixtures(Tier::Smoke) {
        let path = at(fixture.relative_path);
        let rows = fixture.rows;
        let columns = if fixture.format == "sqlite" { 8 } else { 12 };
        assert!(
            metadata.contains(&format!(
                "\"relative_path\":\"{}\",\"expected\":{{\"rows\":{rows},\"columns\":{columns},",
                fixture.relative_path
            )),
            "{}",
            fixture.id
        );
        match fixture.format {
            "parquet" => {
                let (count, columns, compression) = parquet_shape(&path);
                assert_eq!((count, columns), (rows as i64, 12), "{}", fixture.id);
                assert_eq!(
                    matches!(compression, Compression::ZSTD(_)),
                    fixture.id == "parquet_zstd"
                );
                assert_eq!(
                    compression == Compression::SNAPPY,
                    fixture.id != "parquet_zstd"
                );
            }
            "arrow" => {
                let reader = FileReader::try_new(fs::File::open(&path).unwrap(), None).unwrap();
                assert_eq!(reader.schema().fields().len(), 12);
                let total: usize = reader.map(|batch| batch.unwrap().num_rows()).sum();
                assert_eq!(total as u64, rows);
            }
            "sqlite" => {
                let connection = Connection::open(&path).unwrap();
                let tables: Vec<String> = connection
                    .prepare("SELECT name FROM sqlite_master WHERE type = 'table' ORDER BY name")
                    .unwrap()
                    .query_map([], |row| row.get(0))
                    .unwrap()
                    .map(Result::unwrap)
                    .collect();
                assert_eq!(fixture.tables(), Some(tables.len() as u64));
                for table in tables {
                    let (count, columns): (i64, i64) = connection
                        .query_row(
                            &format!(
                                "SELECT (SELECT count(*) FROM {table}), (SELECT count(*) FROM pragma_table_info('{table}'))"
                            ),
                            [],
                            |row| Ok((row.get(0)?, row.get(1)?)),
                        )
                        .unwrap();
                    assert_eq!((count as u64, columns), (rows / 5, 8), "{table}");
                }
            }
            "csv" => assert_table(&fs::read_to_string(&path).unwrap(), rows, fixture.id),
            "json" | "jsonl" | "xlsx" => assert_table(&as_csv(&path), rows, fixture.id),
            "csv.gz" => assert_eq!(
                decoded(&path, Codec::Gzip),
                fs::read(at("tabular/mixed.csv")).unwrap()
            ),
            "jsonl.zst" => assert_eq!(
                decoded(&path, Codec::Zstd),
                fs::read(at("tabular/mixed.jsonl")).unwrap()
            ),
            other => panic!("no readback for {other}"),
        }
    }
}

#[test]
fn without_host_compressors_the_in_process_codecs_write_the_same_content() {
    let dir = Scratch::new("fallback");
    let output = Command::new(env!("CARGO_BIN_EXE_iqleb_bench_corpus"))
        .args(["generate", "--tier", "smoke", "--output-dir"])
        .arg(&dir.0)
        .env("PATH", "")
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("(iqleb-core gzip codec)") && stderr.contains("(iqleb-core zstd codec)")
    );
    let tabular = dir.0.join("tabular");
    assert_eq!(
        decoded(&tabular.join("mixed.csv.gz"), Codec::Gzip),
        fs::read(tabular.join("mixed.csv")).unwrap()
    );
    assert_eq!(
        decoded(&tabular.join("mixed.jsonl.zst"), Codec::Zstd),
        fs::read(tabular.join("mixed.jsonl")).unwrap()
    );
}
