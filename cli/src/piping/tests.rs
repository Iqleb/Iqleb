use super::*;

fn call(inputs: Vec<PathBuf>, stdout_output: bool, verify: bool) -> Result<(), String> {
    convert_piped(
        inputs,
        None,
        None,
        None,
        stdout_output,
        None,
        Codec::default(),
        0,
        None,
        None,
        None,
        verify,
        CsvOptions::default(),
        DelimitedOutputOptions::default(),
        ImageOptions::default(),
        iqleb_core::PdfPageOptions::default(),
        IfExists::Refuse,
    )
}

#[test]
fn rejects_more_than_one_non_stdin_input() {
    let error = call(vec!["a.csv".into(), "b.csv".into()], false, false)
        .expect_err("two inputs without '-' can't be a stdout/stdin flow");
    assert!(error.contains("writing to stdout needs a single input"));
}

#[test]
fn rejects_verify_when_writing_to_stdout() {
    let error = call(vec!["in.csv".into()], true, true)
        .expect_err("stdout can't be re-read, so --verify makes no sense there");
    assert!(error.contains("--verify can't be used when writing to stdout"));
}

struct FailingWriter {
    kind: std::io::ErrorKind,
}

impl Write for FailingWriter {
    fn write(&mut self, _: &[u8]) -> std::io::Result<usize> {
        Err(std::io::Error::new(self.kind, "no space left on device"))
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

struct FailingReader;

impl Read for FailingReader {
    fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
        Err(std::io::Error::new(ErrorKind::BrokenPipe, "pipe closed"))
    }
}

fn staging_file() -> tempfile::NamedTempFile {
    tempfile::Builder::new()
        .prefix("iqleb-stdin-")
        .suffix(".csv")
        .tempfile()
        .expect("staging file")
}

#[test]
fn input_at_or_below_the_staging_budget_is_copied_and_one_byte_past_it_is_refused() {
    let source = vec![b'x'; 64];

    let mut below = Vec::new();
    copy_bounded(&mut source.as_slice(), &mut below, 65).expect("below the budget stages");
    assert_eq!(below, source);

    let mut at = Vec::new();
    copy_bounded(&mut source.as_slice(), &mut at, 64).expect("exactly at the budget stages");
    assert_eq!(at, source);

    let mut above = Vec::new();
    let error = copy_bounded(&mut source.as_slice(), &mut above, 63)
        .expect_err("one byte past the budget must be refused");
    assert!(
        error.contains("(63 bytes) staging limit"),
        "the refusal must name the limit and its units: {error}"
    );
}

#[test]
fn the_staging_refusal_names_the_limit_in_binary_units() {
    let source = vec![b'x'; 1024 * 1024 + 1];
    let error = copy_bounded(&mut source.as_slice(), &mut Vec::new(), 1024 * 1024)
        .expect_err("a byte past the budget must be refused");
    assert!(
        error.contains("the 1.0 MiB (1048576 bytes) staging limit"),
        "{error}"
    );
}

#[test]
fn the_budget_is_enforced_while_writing_not_from_a_snapshot() {
    let oversized = vec![b'x'; STAGE_CHUNK_BYTES * 4];
    let mut staged = Vec::new();
    let budget = STAGE_CHUNK_BYTES as u64;

    copy_bounded(&mut oversized.as_slice(), &mut staged, budget)
        .expect_err("an oversized stream must be refused");
    assert!(
        staged.len() as u64 <= budget,
        "staging must stop at the budget, not after copying everything: {} bytes",
        staged.len()
    );
}

#[test]
fn a_read_failure_and_a_write_failure_are_reported_as_themselves() {
    let read_error = copy_bounded(&mut FailingReader, &mut Vec::new(), 1024)
        .expect_err("a failing source must be reported");
    assert!(
        read_error.contains("could not read standard input"),
        "a read failure must name the read: {read_error}"
    );

    let mut full_disk = FailingWriter {
        kind: ErrorKind::StorageFull,
    };
    let write_error = copy_bounded(&mut [b'x'; 16].as_slice(), &mut full_disk, 1024)
        .expect_err("a failing destination must be reported");
    assert!(
        write_error.contains("standard input's temporary copy"),
        "a write failure must not be reported as a read failure: {write_error}"
    );
    assert!(
        write_error.contains("no space left on device"),
        "the original cause must be preserved: {write_error}"
    );
}

struct FlushFailingWriter;

impl Write for FlushFailingWriter {
    fn write(&mut self, buffer: &[u8]) -> std::io::Result<usize> {
        Ok(buffer.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Err(std::io::Error::new(
            ErrorKind::StorageFull,
            "no space left on device",
        ))
    }
}

#[test]
fn a_flush_failure_and_a_vanished_staging_file_are_temp_folder_failures() {
    let flush_error = copy_bounded(&mut [b'x'; 16].as_slice(), &mut FlushFailingWriter, 1024)
        .expect_err("a failing flush must be reported");
    assert!(
        flush_error.contains("standard input's temporary copy"),
        "{flush_error}"
    );
    assert!(
        flush_error.contains("no space left on device"),
        "{flush_error}"
    );

    let temp = staging_file();
    std::fs::remove_file(temp.path()).expect("remove the staging file");
    let reopen_error = stage_into(temp, &mut b"a\n".as_slice(), 1024)
        .expect_err("a vanished staging file must be reported");
    assert!(
        reopen_error.contains("standard input's temporary copy"),
        "{reopen_error}"
    );
    assert!(reopen_error.contains("TMPDIR"), "{reopen_error}");
}

#[test]
fn a_refused_staging_removes_the_staged_file() {
    let temp = staging_file();
    let staged_path = temp.path().to_path_buf();
    assert!(staged_path.exists());

    let oversized = vec![b'x'; 128];
    let error = stage_into(temp, &mut oversized.as_slice(), 8)
        .expect_err("staging past the budget must be refused");

    assert!(error.contains("staging limit"), "{error}");
    assert!(
        !staged_path.exists(),
        "a refused staging must not leave its temporary file behind"
    );
}

#[test]
fn a_completed_staging_keeps_the_file_it_wrote() {
    let temp = staging_file();
    let staged_path = temp.path().to_path_buf();

    let staged = stage_into(temp, &mut b"id,name\n1,Amina\n".as_slice(), 1024)
        .expect("input below the budget stages");

    assert_eq!(staged.path(), staged_path);
    assert_eq!(std::fs::read(&staged_path).unwrap(), b"id,name\n1,Amina\n");
}

#[test]
fn only_a_positive_numeric_override_replaces_the_default_staging_budget() {
    assert_eq!(budget_from_override(None), MAX_STAGED_STDIN_BYTES);
    assert_eq!(budget_from_override(Some("")), MAX_STAGED_STDIN_BYTES);
    assert_eq!(budget_from_override(Some("0")), MAX_STAGED_STDIN_BYTES);
    assert_eq!(budget_from_override(Some("-1")), MAX_STAGED_STDIN_BYTES);
    assert_eq!(budget_from_override(Some("plenty")), MAX_STAGED_STDIN_BYTES);
    assert_eq!(budget_from_override(Some("64")), 64);
}

fn streamed_csv_input(dir: &Path) -> PathBuf {
    let path = dir.join("people.csv");
    std::fs::write(
        &path,
        "id,name
1,a
2,b
",
    )
    .unwrap();
    path
}

fn stream_into(kind: ErrorKind, dir: &Path) -> Result<Option<ConvertReport>, String> {
    let options = ConvertOptions {
        to: OutputFormat::Jsonl,
        ..ConvertOptions::default()
    };
    stream_to_writer(
        FailingWriter { kind },
        &streamed_csv_input(dir),
        &options,
        InputFormat::Csv,
        "people.csv",
        None,
    )
}

#[test]
fn a_closed_downstream_pipe_ends_the_stream_cleanly() {
    let dir = tempfile::tempdir().unwrap();
    let outcome = stream_into(ErrorKind::BrokenPipe, dir.path());
    assert!(matches!(outcome, Ok(None)), "{outcome:?}");
}

#[test]
fn other_write_errors_still_fail_the_stream() {
    let dir = tempfile::tempdir().unwrap();
    let error = stream_into(ErrorKind::StorageFull, dir.path())
        .expect_err("a full device must keep failing the run");
    assert!(error.contains("no space left on device"), "{error}");
}

#[test]
fn a_binary_signature_refusal_on_standard_input_names_the_from_flag() {
    let staged = Path::new("/tmp/staged.csv");
    let text = "'/tmp/staged.csv' isn't valid — expected a .csv text file: it starts like a Parquet file; rename it to .parquet";
    let message = relabel_staged(text, Some(staged));
    assert!(!message.contains("rename"), "{message}");
    assert!(message.ends_with("pass --from parquet"), "{message}");
}

#[test]
fn rtf_markdown_streams_to_stdout_like_core() {
    assert!(streams_to_stdout(InputFormat::Rtf, OutputFormat::Markdown));
    assert!(!streams_to_stdout(InputFormat::Rtf, OutputFormat::Html));
    assert!(!streams_to_stdout(InputFormat::Pdf, OutputFormat::Markdown));
}

#[test]
fn a_table_streams_to_stdout_as_markdown() {
    for format in [InputFormat::Csv, InputFormat::Xlsx, InputFormat::Parquet] {
        assert!(streams_to_stdout(format, OutputFormat::Markdown));
    }
    assert!(!streams_to_stdout(InputFormat::Csv, OutputFormat::Html));
}
