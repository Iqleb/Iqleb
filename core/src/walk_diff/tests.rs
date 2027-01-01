use std::path::Path;
use std::process::Command;
use std::sync::Arc;

use arrow::array::{ArrayRef, Int32Array, RecordBatch};
use parquet::arrow::ArrowWriter;
use parquet::file::metadata::{ParquetMetaData, ParquetMetaDataWriter};
use parquet::file::properties::WriterProperties;

use super::run_bare_decode;

#[test]
fn diff_child() {
    if std::env::var("IQLEB_DIFF_CHILD").as_deref() != Ok("1") {
        return;
    }
    eprintln!("IQLEB_DIFF_START");
    let seed = std::env::var("IQLEB_DIFF_SEED").expect("child needs IQLEB_DIFF_SEED");
    let _ = run_bare_decode(Path::new(&seed));
    println!("IQLEB_DIFF_SURVIVED");
}

#[cfg(target_os = "linux")]
const CHILD_ADDRESS_SPACE_CAP_MIB: u64 = 192;

const CHILD_TEST: &str = "walk_diff::tests::diff_child";

fn run_child(seed: &Path, cap_mb: Option<u64>) -> std::process::ExitStatus {
    let exe = std::env::current_exe().unwrap();
    let mut base = Command::new(&exe);
    base.stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped());
    base.arg("--exact")
        .arg(CHILD_TEST)
        .arg("--nocapture")
        .env("IQLEB_DIFF_CHILD", "1")
        .env("IQLEB_DIFF_SEED", seed);
    #[cfg(target_os = "linux")]
    if let Some(mb) = cap_mb {
        return Command::new("sh")
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .arg("-c")
            .arg(format!(
                "ulimit -v {}; exec \"$0\" --exact {} --nocapture",
                mb * 1024,
                CHILD_TEST
            ))
            .arg(&exe)
            .env("IQLEB_DIFF_CHILD", "1")
            .env("IQLEB_DIFF_SEED", seed)
            .status()
            .expect("spawn capped diff child");
    }
    #[cfg(not(target_os = "linux"))]
    if cap_mb.is_some() {
        panic!("the memory-cap tests are Linux-only (ulimit -v is RLIMIT_AS)");
    }
    base.status().expect("spawn diff child")
}

fn seed_bytes(name: &str) -> Vec<u8> {
    std::fs::read(
        Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("fuzz/corpus/parquet_read/{name}")),
    )
    .unwrap_or_else(|_| panic!("missing corpus seed {name}"))
}

fn write_temp(dir: &std::path::Path, name: &str, bytes: &[u8]) -> std::path::PathBuf {
    let path = dir.join(name);
    std::fs::write(&path, bytes).unwrap();
    path
}

#[test]
fn an_empty_buffer_is_not_a_parquet_footer() {
    assert!(!super::walk_accepts_bytes(&[]));
}

#[test]
fn an_encrypted_footer_is_not_walk_accepted() {
    let metadata = [0x15, 0x02, 0x7C, 0x1C, 0x00, 0x00, 0x00];
    let mut file = b"PAR1".to_vec();
    file.extend_from_slice(&metadata);
    file.extend_from_slice(&(metadata.len() as u32).to_le_bytes());
    file.extend_from_slice(b"PAR1");
    assert!(!super::walk_accepts_bytes(&file));
}

#[test]
fn a_footer_the_reader_refuses_ends_the_child_cleanly() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    let path = write_temp(
        dir,
        "negative_offset.parquet",
        &seed_bytes("column_chunk_negative_offset"),
    );

    assert!(super::walk_accepts_bytes(&std::fs::read(&path).unwrap()));

    assert_eq!(run_child(&path, None).code(), Some(0));
}

#[test]
fn a_genuine_fixture_is_clean() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/people.parquet");

    assert!(super::walk_accepts_bytes(&std::fs::read(&path).unwrap()));
    let status = run_child(&path, None);
    assert_eq!(status.code(), Some(0), "people.parquet must decode cleanly");
}

#[test]
fn the_field4_i08_oom_footer_is_walk_rejected() {
    assert!(!super::walk_accepts_bytes(&seed_bytes(
        "footer_field4_i08_oom"
    )));
}

#[cfg(target_os = "linux")]
fn huge_count_footer() -> Vec<u8> {
    fn varint(mut v: u64) -> Vec<u8> {
        let mut out = Vec::new();
        loop {
            let byte = (v & 0x7F) as u8;
            v >>= 7;
            if v == 0 {
                out.push(byte);
                return out;
            }
            out.push(byte | 0x80);
        }
    }
    let mut metadata = vec![0x29u8, 0x1C, 0x48, 0x01, b'r', 0x00, 0x29, 0xFC];
    metadata.extend(varint(2_000_000_000));
    metadata.push(0x00);
    let mut file = b"PAR1".to_vec();
    file.extend_from_slice(&metadata);
    file.extend_from_slice(&(metadata.len() as u32).to_le_bytes());
    file.extend_from_slice(b"PAR1");
    file
}

#[cfg(target_os = "linux")]
#[test]
fn the_memory_cap_kills_a_huge_declared_allocation_in_the_child() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    let path = write_temp(dir, "oom.parquet", &huge_count_footer());

    let status = run_child(&path, Some(CHILD_ADDRESS_SPACE_CAP_MIB));
    assert!(
        status.code() != Some(0),
        "the bare decode of a 2e9-element row-group list must die under a {CHILD_ADDRESS_SPACE_CAP_MIB} MiB cap"
    );
}

#[cfg(target_os = "linux")]
#[test]
fn the_memory_cap_leaves_a_small_file_alone() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/people.parquet");
    let status = run_child(&path, Some(CHILD_ADDRESS_SPACE_CAP_MIB));
    assert_eq!(
        status.code(),
        Some(0),
        "people.parquet must decode under a {CHILD_ADDRESS_SPACE_CAP_MIB} MiB cap"
    );
}

#[test]
fn a_page_the_reader_refuses_is_never_handed_to_the_bare_decoder() {
    let tmp = tempfile::tempdir().unwrap();
    let mut bytes =
        std::fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/people.parquet"))
            .unwrap();
    bytes[4..12].fill(0xff);
    let path = write_temp(tmp.path(), "damaged_page.parquet", &bytes);

    assert!(super::walk_accepts_bytes(&bytes));
    let refused = crate::read::parquet::open(&path).err().unwrap();

    assert_eq!(run_bare_decode(&path), Err(refused.to_string()));
}

#[test]
fn a_panic_in_page_decoding_ends_the_child_cleanly() {
    let tmp = tempfile::tempdir().unwrap();
    let bytes = seed_bytes("page_levels_bit_overrun_second_page");
    let path = write_temp(tmp.path(), "page_decode.parquet", &bytes);

    assert!(super::walk_accepts_bytes(&bytes));
    assert!(crate::read::parquet::open(&path).is_ok());

    assert_eq!(run_child(&path, None).code(), Some(0));
}

#[test]
fn a_file_the_reader_admits_after_correction_reaches_the_bare_decoder() {
    let tmp = tempfile::tempdir().unwrap();
    let values: ArrayRef = Arc::new(Int32Array::from_iter_values(1..=10));
    let batch = RecordBatch::try_from_iter([("a", values)]).unwrap();
    let properties = WriterProperties::builder()
        .set_dictionary_enabled(false)
        .build();
    let mut bytes = Vec::new();
    let mut writer = ArrowWriter::try_new(&mut bytes, batch.schema(), Some(properties)).unwrap();
    writer.write(&batch).unwrap();
    let metadata = writer.close().unwrap();
    let group = metadata.row_group(0);
    let column = group.column(0);
    let pages_end = (column.data_page_offset() + column.compressed_size()) as usize;
    let short = column
        .clone()
        .into_builder()
        .set_total_compressed_size(column.compressed_size() - 1)
        .build()
        .unwrap();
    let group = group
        .clone()
        .into_builder()
        .set_column_metadata(vec![short])
        .build()
        .unwrap();
    let metadata = ParquetMetaData::new(metadata.file_metadata().clone(), vec![group]);
    bytes.truncate(pages_end);
    ParquetMetaDataWriter::new(&mut bytes, &metadata)
        .finish()
        .unwrap();
    let path = write_temp(tmp.path(), "corrected.parquet", &bytes);

    assert!(crate::read::parquet::open(&path).is_ok());

    assert_eq!(run_bare_decode(&path), Ok(()));
}
