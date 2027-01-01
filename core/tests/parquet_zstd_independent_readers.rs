use iqleb_core::{convert, Codec, ConvertOptions, DEFAULT_ZSTD_LEVEL};
use parquet::basic::Compression;
use parquet::file::reader::{FileReader, SerializedFileReader};
use std::fmt::Write as _;
use std::fs::File;
use std::path::Path;
use std::process::{Command, Stdio};

const ROWS: usize = 20_000;

const READ_BACK: &str = r#"
import csv, sys
import duckdb
import pyarrow.parquet as pq

parquet_path, csv_path = sys.argv[1], sys.argv[2]
with open(csv_path, newline="", encoding="utf-8") as handle:
    expected = [
        (int(r["id"]), r["name"], None if r["score"] == "" else float(r["score"]), r["active"] == "true")
        for r in csv.DictReader(handle)
    ]
table = pq.read_table(parquet_path)
by_pyarrow = list(zip(*(table.column(name).to_pylist() for name in ["id", "name", "score", "active"])))
by_duckdb = duckdb.connect().execute(
    "SELECT id, name, score, active FROM read_parquet(?) ORDER BY id", [parquet_path]
).fetchall()
typed = lambda rows: [tuple((type(value), value) for value in row) for row in rows]
for reader, rows in [("pyarrow", by_pyarrow), ("duckdb", by_duckdb)]:
    if typed(rows) != typed(expected):
        sys.exit(f"{reader} read different rows")
print(f"ok {len(expected)} rows, pyarrow and duckdb agree with the source")
"#;

fn python() -> Option<String> {
    let candidate = std::env::var("IQLEB_READERS_PYTHON").unwrap_or_else(|_| "python3".to_string());
    let usable = Command::new(&candidate)
        .args(["-I", "-c", "import pyarrow.parquet, duckdb"])
        .stdin(Stdio::null())
        .output()
        .map(|output| output.status.success())
        .unwrap_or(false);
    usable.then_some(candidate)
}

fn write_source(path: &Path) {
    let mut text = String::from("id,name,score,active\n");
    for id in 0..ROWS {
        let name = match id % 4 {
            0 => format!("user {id}"),
            1 => format!("\"Doe, {id}\""),
            2 => format!("مستخدم {id}"),
            _ => format!("名前{id}"),
        };
        let score = if id % 7 == 0 {
            String::new()
        } else {
            format!("{}.{}", id % 1000, [0, 25, 5, 75][id % 4])
        };
        let active = if id % 3 == 0 { "true" } else { "false" };
        writeln!(text, "{id},{name},{score},{active}").unwrap();
    }
    std::fs::write(path, text).unwrap();
}

fn column_codecs(path: &Path) -> Vec<Compression> {
    let reader = SerializedFileReader::new(File::open(path).unwrap()).unwrap();
    reader
        .metadata()
        .row_groups()
        .iter()
        .flat_map(|group| group.columns().iter().map(|column| column.compression()))
        .collect()
}

#[test]
fn bare_zstd_parquet_reads_back_in_pyarrow_and_duckdb() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("source.csv");
    let output = dir.path().join("bare_zstd.parquet");
    write_source(&source);
    let options = ConvertOptions {
        codec: "zstd".parse::<Codec>().unwrap(),
        row_group_size: 4096,
        ..Default::default()
    };
    assert_eq!(
        options.codec,
        Codec::Zstd {
            level: DEFAULT_ZSTD_LEVEL
        }
    );
    convert(&source, &output, &options, |_| {}).expect("conversion succeeds");

    let codecs = column_codecs(&output);
    assert!(
        codecs.len() > 4,
        "expected several row groups, got {codecs:?}"
    );
    assert!(
        codecs
            .iter()
            .all(|codec| matches!(codec, Compression::ZSTD(_))),
        "every column chunk must be zstd: {codecs:?}"
    );

    let Some(python) = python() else {
        eprintln!("skipped: pyarrow and duckdb are not importable; install them or set IQLEB_READERS_PYTHON to a Python that has both");
        return;
    };
    let result = Command::new(&python)
        .args(["-I", "-c", READ_BACK])
        .arg(&output)
        .arg(&source)
        .stdin(Stdio::null())
        .output()
        .expect("run python");
    let stdout = String::from_utf8_lossy(&result.stdout);
    assert!(
        result.status.success(),
        "independent readers failed: {}{stdout}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(
        stdout.trim(),
        format!("ok {ROWS} rows, pyarrow and duckdb agree with the source")
    );
}
