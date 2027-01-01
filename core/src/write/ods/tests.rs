use super::*;
use arrow::array::{ArrayRef, RecordBatch, StringArray};
use arrow::datatypes::{DataType, Field, Schema};
use std::fs::File;
use std::io::{Cursor, Read, SeekFrom};
use std::process::Command;
use std::sync::Arc;

const CHILD: &str = "IQLEB_ODS_FULL_DISK_CHILD";

fn package_with_ceiling(dir: &Path, ceiling: u64) -> Package<'_, File> {
    Package {
        zip: ZipWriter::new(File::create(dir.join("out.ods")).unwrap()),
        written: 0,
        ceiling,
        dest: dir,
    }
}

fn table_of(rows: usize) -> BatchSource {
    table_with(rows, |n| format!("row {n}"))
}

fn noisy_table_of(rows: usize) -> BatchSource {
    table_with(rows, |n| {
        format!(
            "{:016x}",
            (n as u64 + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15)
        )
    })
}

fn table_with(rows: usize, value: impl Fn(usize) -> String) -> BatchSource {
    let schema = Arc::new(Schema::new(vec![Field::new("s", DataType::Utf8, false)]));
    let values: Vec<String> = (0..rows).map(value).collect();
    let column: ArrayRef = Arc::new(StringArray::from(values));
    let batch = RecordBatch::try_new(schema.clone(), vec![column]).unwrap();
    BatchSource {
        schema,
        total_rows: Some(rows as u64),
        bytes_read: None,
        batches: Box::new(std::iter::once(Ok(batch))),
        note: None,
        metadata_stats: None,
    }
}

fn write_rows(dir: &Path, rows: usize, ceiling: u64) -> Result<(), IqlebError> {
    let output = dir.join("table.ods");
    let mut progress = ProgressThrottle::new(|_| {}, None, 0, None);
    write_within(
        table_of(rows),
        Input {
            path: Path::new("table.csv"),
            line_of_row: &|_| None,
        },
        Destination {
            path: &output,
            display: &output,
        },
        &mut progress,
        &ConversionCancellation::new(),
        ceiling,
    )
    .map(drop)
}

fn content_len(dir: &Path) -> u64 {
    let file = File::open(dir.join("table.ods")).unwrap();
    let mut archive = zip::ZipArchive::new(file).unwrap();
    let mut content = Vec::new();
    archive
        .by_name("content.xml")
        .unwrap()
        .read_to_end(&mut content)
        .unwrap();
    content.len() as u64
}

#[test]
fn content_up_to_the_ceiling_is_written_and_one_byte_more_is_refused_naming_the_limit() {
    let dir = tempfile::tempdir().unwrap();
    let mut package = package_with_ceiling(dir.path(), 1024 * 1024);
    package
        .start("content.xml", CompressionMethod::Stored)
        .unwrap();
    package.put(&"x".repeat(1024 * 1024)).unwrap();
    assert_eq!(package.written, 1024 * 1024);

    let error = package.put("x").unwrap_err();
    assert_eq!(error.kind(), "write-failed", "{error}");
    assert!(error.to_string().contains("1.0 MiB"), "{error}");
    assert!(error
        .fields()
        .contains(&("detailTag", "ods-output-too-large".to_string())));
}

#[test]
fn a_whole_table_is_written_at_exactly_its_content_size_and_refused_one_byte_below() {
    let dir = tempfile::tempdir().unwrap();
    write_rows(dir.path(), 500, u64::from(u32::MAX)).unwrap();
    let exact = content_len(dir.path());
    std::fs::remove_file(dir.path().join("table.ods")).unwrap();

    write_rows(dir.path(), 500, exact).unwrap();
    assert_eq!(content_len(dir.path()), exact);

    let error = write_rows(dir.path(), 500, exact - 1).unwrap_err();
    assert_eq!(error.kind(), "write-failed", "{error}");
    assert!(
        error.to_string().contains(&human_bytes(exact - 1)),
        "{error}"
    );
}

#[test]
fn the_ceiling_is_half_the_budget_with_a_64_mib_floor_and_a_4_gib_cap() {
    assert_eq!(ods_content_ceiling(0), 64 * 1024 * 1024);
    assert_eq!(ods_content_ceiling(1024 * 1024 * 1024), 512 * 1024 * 1024);
    assert_eq!(ods_content_ceiling(u64::MAX), u64::from(u32::MAX));
}

fn ceiling_and_budget_under(memory: usize) -> (u64, u64) {
    crate::convert::resources::ResourceArbiter::new(1, memory)
        .map(&[()], 1, |_| (content_ceiling(), memory_budget()))[0]
}

#[test]
fn the_writer_ceiling_follows_the_memory_budget_of_its_batch() {
    const MIB: usize = 1024 * 1024;
    let (small, small_budget) = ceiling_and_budget_under(256 * MIB);
    let (large, large_budget) = ceiling_and_budget_under(1024 * MIB);
    assert_eq!(small, ods_content_ceiling(small_budget));
    assert_eq!(large, ods_content_ceiling(large_budget));
    assert!(large_budget > small_budget, "{small_budget} {large_budget}");
    assert!(large > small, "{small} {large}");
}

struct FullAfter {
    inner: Cursor<Vec<u8>>,
    room: usize,
}

impl Write for FullAfter {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if self.room < buf.len() {
            self.room = 0;
            return Err(io::Error::from_raw_os_error(28));
        }
        self.room -= buf.len();
        self.inner.write(buf)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.inner.flush()
    }
}

impl Seek for FullAfter {
    fn seek(&mut self, position: SeekFrom) -> io::Result<u64> {
        self.inner.seek(position)
    }
}

pub(crate) struct FullAfterSeeks {
    inner: Cursor<Vec<u8>>,
    seeks_left: usize,
    seeks_seen: usize,
}

impl FullAfterSeeks {
    pub(crate) fn new(seeks_left: usize) -> Self {
        Self {
            inner: Cursor::new(Vec::new()),
            seeks_left,
            seeks_seen: 0,
        }
    }
}

impl Write for FullAfterSeeks {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if self.seeks_seen > self.seeks_left {
            return Err(io::Error::from_raw_os_error(28));
        }
        self.inner.write(buf)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.inner.flush()
    }
}

impl Seek for FullAfterSeeks {
    fn seek(&mut self, position: SeekFrom) -> io::Result<u64> {
        self.seeks_seen += 1;
        self.inner.seek(position)
    }
}

fn write_table_to<W: Write + Seek>(dir: &Path, rows: usize, sink: W) -> IqlebError {
    let output = dir.join("table.ods");
    let mut progress = ProgressThrottle::new(|_| {}, None, 0, None);
    write_to(
        noisy_table_of(rows),
        Input {
            path: Path::new("table.csv"),
            line_of_row: &|_| None,
        },
        Destination {
            path: &output,
            display: &output,
        },
        &mut progress,
        u64::from(u32::MAX),
        sink,
    )
    .unwrap_err()
}

fn write_to_full_disk(dir: &Path) -> IqlebError {
    write_table_to(
        dir,
        20_000,
        FullAfter {
            inner: Cursor::new(Vec::new()),
            room: 2000,
        },
    )
}

pub(crate) fn assert_iqlebs_sentence_alone(error: &IqlebError) {
    let message = error.to_string();
    assert_eq!(error.kind(), "write-failed", "{message}");
    assert!(message.starts_with("Failed while writing '"), "{message}");
    assert!(
        message.contains(&std::io::Error::from_raw_os_error(28).to_string()),
        "{message}"
    );
    assert_eq!(message.matches("(os error").count(), 1, "{message}");
    assert!(!message.contains("i/o error"), "{message}");
    assert!(!message.contains("ZipWriter"), "{message}");
}

#[test]
fn a_sink_that_is_full_before_the_first_byte_reports_iqlebs_sentence_alone() {
    let dir = tempfile::tempdir().unwrap();
    let error = write_table_to(
        dir.path(),
        10,
        FullAfter {
            inner: Cursor::new(Vec::new()),
            room: 0,
        },
    );
    assert_iqlebs_sentence_alone(&error);
}

#[test]
fn a_sink_that_fills_at_the_first_seek_back_reports_iqlebs_sentence_alone() {
    let dir = tempfile::tempdir().unwrap();
    let error = write_table_to(dir.path(), 10, FullAfterSeeks::new(0));
    assert_iqlebs_sentence_alone(&error);
}

#[test]
fn a_sink_that_fills_while_the_package_is_finished_reports_iqlebs_sentence_alone() {
    let dir = tempfile::tempdir().unwrap();
    let error = write_table_to(dir.path(), 10, FullAfterSeeks::new(1));
    assert_iqlebs_sentence_alone(&error);
}

#[test]
fn a_full_disk_reports_iqlebs_sentence_alone_and_the_zip_library_prints_nothing() {
    if std::env::var(CHILD).is_ok() {
        let dir = tempfile::tempdir().unwrap();
        let error = write_to_full_disk(dir.path());
        assert_iqlebs_sentence_alone(&error);
        return;
    }
    let name = std::thread::current().name().unwrap().to_string();
    let output = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", &name, "--nocapture"])
        .env(CHILD, "1")
        .stdin(std::process::Stdio::null())
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{stderr}");
    assert!(!stderr.contains("ZipWriter"), "{stderr}");
}
