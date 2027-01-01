use super::*;
use crate::write::ods::tests::{assert_iqlebs_sentence_alone, FullAfterSeeks};
use arrow::datatypes::{DataType, Field};
use std::fs::File;
use std::io::{self, Write};

mod unix_host;

#[test]
fn a_cancelled_token_refuses_every_size_of_write_and_leaves_the_file_untouched() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("out.xlsx");
    let cancellation = ConversionCancellation::new();
    let mut writer = CancellableFile::new(File::create(&path).unwrap(), &cancellation);
    writer.write_all(&[0; 4096]).unwrap();

    cancellation.cancel();

    for size in [1, 4096, 1 << 20] {
        let mut refused = CancellableFile::new(
            File::options().append(true).open(&path).unwrap(),
            &cancellation,
        );
        let error = refused.write(&vec![0; size]).unwrap_err();
        assert_ne!(error.kind(), io::ErrorKind::Interrupted);
    }
    assert_eq!(std::fs::metadata(&path).unwrap().len(), 4096);
}

struct FullAfter {
    inner: io::Cursor<Vec<u8>>,
    room: usize,
    written: usize,
}

impl FullAfter {
    fn new(room: usize) -> Self {
        Self {
            inner: io::Cursor::new(Vec::new()),
            room,
            written: 0,
        }
    }
}

impl Write for FullAfter {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if self.room < buf.len() {
            return Err(io::Error::from_raw_os_error(28));
        }
        self.room -= buf.len();
        self.written += buf.len();
        self.inner.write(buf)
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl io::Seek for FullAfter {
    fn seek(&mut self, to: io::SeekFrom) -> io::Result<u64> {
        self.inner.seek(to)
    }
}

#[test]
fn a_failed_write_is_remembered_and_later_writes_are_swallowed() {
    let cancellation = ConversionCancellation::new();
    let mut writer = CancellableFile::new(FullAfter::new(10), &cancellation);
    writer.write_all(&[0; 10]).unwrap();
    let error = writer.write_all(&[0; 10]).unwrap_err();
    assert_eq!(error.raw_os_error(), Some(28));
    writer.write_all(&[0; 10]).unwrap();
    writer.flush().unwrap();
    assert_eq!(writer.take_failure().unwrap().raw_os_error(), Some(28));
}

fn string_source(rows: Vec<Vec<String>>, columns: usize) -> crate::read::BatchSource {
    use arrow::array::{ArrayRef, RecordBatch, StringArray};
    use arrow::datatypes::Schema;
    use std::sync::Arc;
    let fields: Vec<Field> = (0..columns)
        .map(|c| Field::new(format!("c{c}"), DataType::Utf8, true))
        .collect();
    let arrays: Vec<ArrayRef> = (0..columns)
        .map(|c| {
            Arc::new(StringArray::from(
                rows.iter().map(|r| r[c].as_str()).collect::<Vec<_>>(),
            )) as ArrayRef
        })
        .collect();
    let schema = Arc::new(Schema::new(fields));
    let batch = RecordBatch::try_new(schema.clone(), arrays).unwrap();
    crate::read::BatchSource {
        schema,
        total_rows: Some(rows.len() as u64),
        bytes_read: None,
        batches: Box::new(std::iter::once(Ok(batch))),
        note: None,
        metadata_stats: None,
    }
}

fn write_rows(
    rows: Vec<Vec<String>>,
    columns: usize,
    path: &Path,
    zip64_at: u64,
) -> Result<Outcome, IqlebError> {
    let mut progress = ProgressThrottle::new(|_| {}, None, 0, None);
    write_workbook(
        string_source(rows, columns),
        Path::new("in.csv"),
        Destination {
            path,
            display: path,
        },
        &mut progress,
        &ConversionCancellation::new(),
        None,
        &Cell::new(0),
        zip64_at,
    )
}

fn write_to_bytes(rows: Vec<Vec<String>>, columns: usize, zip64_at: u64) -> Vec<u8> {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("out.xlsx");
    write_rows(rows, columns, &path, zip64_at).unwrap();
    std::fs::read(&path).unwrap()
}

fn part_text(bytes: &[u8], name: &str) -> String {
    use std::io::Read;
    let mut zip = zip::ZipArchive::new(io::Cursor::new(bytes)).unwrap();
    let mut xml = String::new();
    zip.by_name(name).unwrap().read_to_string(&mut xml).unwrap();
    xml
}

fn version_needed(bytes: &[u8], entry: &str) -> u16 {
    let at = bytes
        .windows(entry.len())
        .position(|w| w == entry.as_bytes())
        .unwrap()
        - 30;
    assert_eq!(&bytes[at..at + 4], b"PK\x03\x04");
    u16::from_le_bytes([bytes[at + 4], bytes[at + 5]])
}

fn sample_rows() -> Vec<Vec<String>> {
    (0..50)
        .map(|r| vec![format!("a{r}"), format!("{r}.5"), "x & <y>".to_string()])
        .collect()
}

#[test]
fn a_sheet_whose_bound_reaches_the_limit_reads_back() {
    let bytes = write_to_bytes(sample_rows(), 3, 1);
    assert_eq!(version_needed(&bytes, "xl/worksheets/sheet1.xml"), 20);
    let xml = part_text(&bytes, "xl/worksheets/sheet1.xml");
    assert!(xml.contains("x &amp; &lt;y&gt;"));
    assert!(xml.contains(">49.5<"));
}

#[test]
fn a_small_sheet_is_written_without_zip64_and_byte_for_byte_as_before() {
    let bytes = write_to_bytes(sample_rows(), 3, ZIP_ENTRY_LIMIT);
    assert_eq!(version_needed(&bytes, "xl/worksheets/sheet1.xml"), 20);
    assert_eq!(bytes, write_to_bytes(sample_rows(), 3, u64::MAX));
}

#[test]
fn the_bound_covers_the_largest_cells_the_writer_emits() {
    let long = "&\"<>\u{1}".repeat(40);
    let shapes: [(Vec<Vec<String>>, usize); 3] = [
        (vec![vec!["1".to_string()]; 20], 1),
        (
            (0..20)
                .map(|r| vec![format!("-1.7976931348623157e308{r}"), long.clone()])
                .collect(),
            2,
        ),
        (vec![vec![" padded ".to_string(); 16]; 20], 16),
    ];
    for (rows, columns) in shapes {
        let text: u64 = rows.iter().flatten().map(|t| t.len() as u64).sum::<u64>()
            + (0..columns)
                .map(|c| format!("c{c}").len() as u64)
                .sum::<u64>();
        let bound = sheet_xml_bound(rows.len() as u64 + 1, columns as u64, text);
        let bytes = write_to_bytes(rows, columns, u64::MAX);
        let xml = part_text(&bytes, "xl/worksheets/sheet1.xml");
        assert!(xml.len() as u64 <= bound, "{} > {bound}", xml.len());
    }
}

#[test]
fn zip64_starts_exactly_where_the_sheet_bound_reaches_the_limit() {
    let long_header_rows: Vec<Vec<String>> = (0..7)
        .map(|r| vec![format!("v{r}"), "z".repeat(900 + r)])
        .collect();
    for (rows, columns) in [(sample_rows(), 3), (long_header_rows, 2)] {
        let text: u64 = rows.iter().flatten().map(|t| t.len() as u64).sum::<u64>()
            + (0..columns)
                .map(|c| format!("c{c}").len() as u64)
                .sum::<u64>();
        let bound = sheet_xml_bound(rows.len() as u64 + 1, columns as u64, text);
        let (rows, columns, text) = (rows.len() as u64 + 1, columns as u64, text);
        assert!(zip64_needed(rows, columns, text, bound));
        assert!(!zip64_needed(rows, columns, text, bound + 1));
    }
}

#[test]
fn the_production_limit_is_the_largest_size_a_plain_zip_entry_holds() {
    assert_eq!(ZIP_ENTRY_LIMIT, 4_294_967_295);
}

#[test]
fn the_producer_is_renamed_in_small_and_zip64_workbooks_alike() {
    for zip64_at in [ZIP_ENTRY_LIMIT, 1] {
        let app = part_text(&write_to_bytes(sample_rows(), 3, zip64_at), APP_PART);
        assert!(app.contains("<Application>Iqleb</Application>"), "{app}");
        assert!(
            !app.contains("Excel") && !app.contains("AppVersion"),
            "{app}"
        );
    }
}

#[test]
fn the_renamed_part_keeps_the_options_of_the_part_beside_it() {
    let bytes = write_to_bytes(sample_rows(), 3, ZIP_ENTRY_LIMIT);
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(&bytes)).unwrap();
    let options = |zip: &mut zip::ZipArchive<_>, name: &str| {
        let part = zip.by_name(name).unwrap();
        (part.compression(), part.last_modified(), part.unix_mode())
    };
    let app = options(&mut zip, "docProps/app.xml");
    assert_eq!(app, options(&mut zip, "docProps/core.xml"));
    assert_eq!(app.0, zip::CompressionMethod::Deflated);
}

#[test]
fn a_failed_write_is_reported_even_when_the_library_reports_success() {
    let path = Path::new("out.xlsx");
    let destination = Destination {
        path,
        display: path,
    };
    let cancellation = ConversionCancellation::new();
    let failure = std::io::Error::from_raw_os_error(28);
    let error = saved_or_failed(
        Ok(()),
        Some(failure),
        Path::new("in.csv"),
        destination,
        &cancellation,
    )
    .unwrap_err();
    assert!(matches!(error, IqlebError::WriteFailed { .. }));
    assert!(saved_or_failed(
        Ok(()),
        None,
        Path::new("in.csv"),
        destination,
        &cancellation
    )
    .is_ok());
}

#[test]
fn the_scratch_package_is_staged_beside_the_destination() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(".1-0-0.iqleb-tmp");
    std::fs::create_dir(dir.path().join(".1-0-0e.iqleb-tmp")).unwrap();
    let result = write_rows(sample_rows(), 3, &path, ZIP_ENTRY_LIMIT);
    assert!(matches!(result, Err(IqlebError::WriteFailed { .. })));
}

fn sample_destination() -> Destination<'static> {
    let path = Path::new("out.xlsx");
    Destination {
        path,
        display: path,
    }
}

fn sample_workbook() -> Workbook {
    let mut workbook = Workbook::new();
    let created = ExcelDateTime::from_ymd(1980, 1, 1).unwrap();
    workbook.set_properties(&DocProperties::new().set_creation_datetime(&created));
    workbook
        .add_worksheet()
        .write_string(0, 0, "a & b")
        .unwrap();
    workbook
}

#[test]
fn the_sample_workbook_does_not_depend_on_the_clock() {
    let package = sample_workbook().save_to_buffer().unwrap();
    let mut zip = zip::ZipArchive::new(io::Cursor::new(package)).unwrap();
    let mut xml = String::new();
    let mut part = zip.by_name("docProps/core.xml").unwrap();
    part.read_to_string(&mut xml).unwrap();
    assert_eq!(xml.matches("1980-01-01T00:00:00Z").count(), 2, "{xml}");
}

fn sample_scratch(zip64_at: u64) -> File {
    use std::io::{Seek, SeekFrom};
    let mut file = tempfile::tempfile().unwrap();
    save_scratch(
        &mut sample_workbook(),
        (1, 1, 5),
        zip64_at,
        &mut file,
        Path::new("in.csv"),
        sample_destination(),
        &ConversionCancellation::new(),
    )
    .unwrap();
    file.seek(SeekFrom::Start(0)).unwrap();
    file
}

fn read_all(mut file: File) -> Vec<u8> {
    use std::io::Read;
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes).unwrap();
    bytes
}

#[test]
fn the_zip64_decision_reaches_the_library_option_of_the_scratch_package() {
    let sheet = "xl/worksheets/sheet1.xml";
    assert_eq!(version_needed(&read_all(sample_scratch(1)), sheet), 45);
    assert_eq!(
        version_needed(&read_all(sample_scratch(ZIP_ENTRY_LIMIT)), sheet),
        20
    );
}

#[test]
fn a_library_failure_with_no_io_error_is_reported() {
    let mut workbook = Workbook::new();
    workbook.add_worksheet().set_name("A").unwrap();
    workbook.add_worksheet().set_name("A").unwrap();
    let error = save_scratch(
        &mut workbook,
        (1, 1, 1),
        ZIP_ENTRY_LIMIT,
        io::Cursor::new(Vec::new()),
        Path::new("in.csv"),
        sample_destination(),
        &ConversionCancellation::new(),
    )
    .unwrap_err();
    assert!(matches!(error, IqlebError::WriteFailed { .. }));
}

#[test]
fn a_scratch_that_is_not_a_package_is_reported_not_published() {
    let mut scratch = tempfile::tempfile().unwrap();
    scratch.write_all(b"this is not a zip archive").unwrap();
    let error = copy_into(&scratch, io::Cursor::new(Vec::new())).unwrap_err();
    assert!(matches!(error, IqlebError::WriteFailed { .. }));
}

fn copy_into<W: io::Write + io::Seek>(scratch: &File, sink: W) -> Result<(), IqlebError> {
    copy_package(
        scratch,
        sink,
        Path::new("in.csv"),
        sample_destination(),
        &ConversionCancellation::new(),
    )
}

#[test]
fn a_copy_that_runs_out_of_room_anywhere_including_the_directory_fails() {
    let scratch = sample_scratch(ZIP_ENTRY_LIMIT);
    let mut whole = io::Cursor::new(Vec::new());
    rename_application(&scratch, &mut whole).unwrap();
    let total = whole.into_inner().len();
    copy_into(&scratch, FullAfter::new(usize::MAX)).unwrap();
    for room in (0..total).filter(|room| room % 97 == 0 || room + 1500 >= total) {
        assert!(
            matches!(
                copy_into(&scratch, FullAfter::new(room)),
                Err(IqlebError::WriteFailed { .. })
            ),
            "room {room} of {total}"
        );
    }
}

#[test]
fn a_renamed_part_without_a_recorded_mode_gets_the_plain_file_mode() {
    use std::io::Read;
    let mut scratch = tempfile::tempfile().unwrap();
    let mut bytes = Vec::new();
    {
        let mut zip = ZipWriter::new(io::Cursor::new(&mut bytes));
        zip.start_file(
            APP_PART,
            SimpleFileOptions::default().system(zip::System::Unix),
        )
        .unwrap();
        zip.write_all(
            format!("<Properties>{EXCEL_APPLICATION}{EXCEL_APP_VERSION}</Properties>").as_bytes(),
        )
        .unwrap();
        zip.finish().unwrap();
    }
    let central = bytes.windows(4).position(|w| w == b"PK\x01\x02").unwrap();
    bytes[central + 38..central + 42].fill(0);
    scratch.write_all(&bytes).unwrap();
    let mut out = io::Cursor::new(Vec::new());
    rename_application(&scratch, &mut out).unwrap();
    let mut zip = zip::ZipArchive::new(io::Cursor::new(out.into_inner())).unwrap();
    let mut part = zip.by_name(APP_PART).unwrap();
    assert_eq!(part.unix_mode().unwrap() & 0o777, 0o644);
    let mut xml = String::new();
    part.read_to_string(&mut xml).unwrap();
    assert_eq!(
        xml,
        "<Properties><Application>Iqleb</Application></Properties>"
    );
}

#[test]
fn the_scratch_name_sits_beside_the_staged_name_and_fits_its_probe_room() {
    let staged = Path::new("/out/.1f-2-3.iqleb-tmp");
    assert_eq!(scratch_path(staged), Path::new("/out/.1f-2-3e.iqleb-tmp"));
    assert_eq!(
        scratch_path(Path::new("/out/plain.xlsx")),
        Path::new("/out/plain.xlsxe.iqleb-tmp")
    );
}

#[test]
fn nothing_but_the_output_is_left_beside_the_destination() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(".1-0-0.iqleb-tmp");
    write_rows(sample_rows(), 3, &path, ZIP_ENTRY_LIMIT).unwrap();
    let left: Vec<_> = std::fs::read_dir(dir.path())
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();
    assert_eq!(left, [std::ffi::OsString::from(".1-0-0.iqleb-tmp")]);
}

#[test]
fn a_copy_that_runs_out_of_room_in_the_directory_returns_the_error_itself() {
    let scratch = sample_scratch(ZIP_ENTRY_LIMIT);
    let mut whole = FullAfter::new(usize::MAX);
    rename_application(&scratch, &mut whole).unwrap();
    let bytes = whole.inner.into_inner();
    let directory = bytes.len() - bytes.windows(4).position(|w| w == b"PK\x01\x02").unwrap();
    for room in whole.written - directory..whole.written {
        let mut out = FullAfter::new(room);
        let result = rename_application(&scratch, &mut out);
        assert!(result.is_err(), "room {room} of {}", whole.written);
    }
}

fn has_the_shape_the_desktop_sweep_reclaims(name: &str) -> bool {
    let Some(nonce) = name
        .strip_prefix('.')
        .and_then(|stem| stem.strip_suffix(".iqleb-tmp"))
    else {
        return false;
    };
    let parts: Vec<&str> = nonce.split('-').collect();
    parts.len() == 3
        && parts.iter().all(|part| {
            !part.is_empty() && part.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
        })
}

#[test]
fn the_scratch_name_has_the_shape_the_desktop_sweep_reclaims() {
    let dir = tempfile::tempdir().unwrap();
    let staged = crate::convert::TempOutput::reserve(&dir.path().join("out.xlsx")).unwrap();
    let staged_name = staged
        .path()
        .file_name()
        .unwrap()
        .to_str()
        .unwrap()
        .to_string();
    assert!(has_the_shape_the_desktop_sweep_reclaims(&staged_name));
    for staged_path in [staged.path(), Path::new("/out/.5-0-0.iqleb-tmp")] {
        let scratch = scratch_path(staged_path);
        let name = scratch.file_name().unwrap().to_str().unwrap();
        let own = staged_path.file_name().unwrap().to_str().unwrap();
        assert!(has_the_shape_the_desktop_sweep_reclaims(name), "{name}");
        assert_eq!(name.len(), own.len() + 1);
        assert_ne!(name, own);
        assert_ne!(
            name,
            format!("{}f.iqleb-tmp", own.strip_suffix(".iqleb-tmp").unwrap())
        );
    }
}

fn save_into<W: io::Write + io::Seek + Send>(sink: W) -> IqlebError {
    save_scratch(
        &mut sample_workbook(),
        (1, 1, 5),
        ZIP_ENTRY_LIMIT,
        sink,
        Path::new("in.csv"),
        sample_destination(),
        &ConversionCancellation::new(),
    )
    .unwrap_err()
}

#[test]
fn a_scratch_that_is_full_before_the_first_byte_reports_iqlebs_sentence_alone() {
    assert_iqlebs_sentence_alone(&save_into(FullAfter::new(0)));
}

#[test]
fn a_scratch_that_fills_in_the_final_directory_reports_iqlebs_sentence_alone() {
    let mut whole = io::Cursor::new(Vec::new());
    sample_workbook().save_to_writer(&mut whole).unwrap();
    assert_iqlebs_sentence_alone(&save_into(FullAfter::new(whole.into_inner().len() - 1)));
}

#[test]
fn a_copy_that_is_full_before_the_first_byte_reports_iqlebs_sentence_alone() {
    let scratch = sample_scratch(ZIP_ENTRY_LIMIT);
    assert_iqlebs_sentence_alone(&copy_into(&scratch, FullAfter::new(0)).unwrap_err());
}

#[test]
fn a_copy_that_fills_at_the_first_seek_back_reports_iqlebs_sentence_alone() {
    let scratch = sample_scratch(ZIP_ENTRY_LIMIT);
    let error = copy_into(&scratch, FullAfterSeeks::new(0)).unwrap_err();
    assert_iqlebs_sentence_alone(&error);
}

#[test]
fn a_copy_that_fills_while_the_package_is_finished_reports_iqlebs_sentence_alone() {
    let scratch = sample_scratch(ZIP_ENTRY_LIMIT);
    let error = copy_into(&scratch, FullAfterSeeks::new(1)).unwrap_err();
    assert_iqlebs_sentence_alone(&error);
}

#[test]
fn only_a_scratch_name_refused_as_access_denied_earns_another_worksheet_attempt() {
    let staging = |kind| XlsxError::TempFileError("tmp".into(), io::Error::from(kind));
    assert!(scratch_refused(&staging(io::ErrorKind::PermissionDenied)));
    assert!(!scratch_refused(&staging(io::ErrorKind::StorageFull)));
    assert!(!scratch_refused(&XlsxError::IoError(io::Error::from(
        io::ErrorKind::PermissionDenied
    ))));
}
