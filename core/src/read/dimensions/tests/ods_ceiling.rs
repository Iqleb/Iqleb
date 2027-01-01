use super::ods_scanning::write_ods;
use super::*;
use crate::read::excel::ods_stream::{stopped, Bounded, Status, Stop};
use std::io::{Read, Write};

const MIB: u64 = 1024 * 1024;
const TABLE: &str = "<table:table table:name=\"s\"><table:table-row><table:table-cell office:value-type=\"float\" office:value=\"1\"/></table:table-row></table:table>";

fn write_ods_of(path: &Path, content_bytes: u64) {
    let (prefix, suffix) = (format!("<root>{TABLE}"), "</root>");
    let padding = content_bytes - (prefix.len() + suffix.len()) as u64;
    write_ods(path, &prefix, padding as usize, suffix);
}

#[test]
fn the_ceiling_is_half_the_budget_and_never_below_64_mib() {
    assert_eq!(ods_content_ceiling(0), 64 * MIB);
    assert_eq!(ods_content_ceiling(64 * MIB), 64 * MIB);
    assert_eq!(ods_content_ceiling(128 * MIB + 3), 64 * MIB + 1);
    assert_eq!(ods_content_ceiling(129 * MIB), 64 * MIB + MIB / 2);
    assert_eq!(ods_content_ceiling(4096 * MIB), 2048 * MIB);
    assert_eq!(ods_content_ceiling(8192 * MIB), u64::from(u32::MAX));
    assert_eq!(ods_content_ceiling(u64::MAX), u64::from(u32::MAX));
}

#[test]
fn a_content_xml_above_the_old_fixed_cap_passes_when_the_budget_holds_it() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("book.ods");
    write_ods_of(&path, 96 * MIB);
    check_ods_document(&path, 1024 * MIB).unwrap();
}

#[test]
fn content_of_exactly_the_ceiling_passes_and_one_byte_more_is_refused_naming_the_limit() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("book.ods");
    write_ods_of(&path, 128 * MIB);
    check_ods_document(&path, 256 * MIB).unwrap();

    write_ods_of(&path, 128 * MIB + 1);
    let error = check_ods_document(&path, 256 * MIB).unwrap_err();
    assert_eq!(error.kind(), "needs-memory", "{error}");
    assert!(error.to_string().contains("128.0 MiB"), "{error}");
}

#[test]
fn a_small_budget_keeps_the_64_mib_floor() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("book.ods");
    write_ods_of(&path, 64 * MIB);
    check_ods_document(&path, 64 * MIB).unwrap();

    write_ods_of(&path, 64 * MIB + 1);
    let error = check_ods_document(&path, 64 * MIB).unwrap_err();
    assert_eq!(error.kind(), "needs-memory", "{error}");
    assert!(error.to_string().contains("64.0 MiB"), "{error}");
}

#[test]
fn a_declared_size_no_entry_could_hold_is_damaged_past_the_ceiling_at_any_budget() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("book.ods");
    for (budget, declared) in [
        (64 * MIB, 64 * MIB + 1),
        (64 * MIB, 128 * MIB),
        (64 * MIB, 3000 * MIB),
        (4096 * MIB, 2048 * MIB + 1),
        (4096 * MIB, 3000 * MIB),
    ] {
        write_ods_of(&path, 2 * MIB);
        declare_sizes(&path, None, declared as u32);
        let error = check_ods_document(&path, budget).unwrap_err();
        assert_eq!(
            error.kind(),
            "invalid-data",
            "{declared} at {budget}: {error}"
        );
    }
}

#[test]
fn a_declaration_above_what_the_part_holds_but_under_the_ceiling_is_read_as_it_is() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("book.ods");
    write_ods_of(&path, 2 * MIB);
    declare_sizes(&path, None, (64 * MIB) as u32);
    check_ods_document(&path, 64 * MIB).unwrap();
}

#[test]
fn a_sheet_named_like_a_memory_refusal_does_not_change_a_damaged_verdict() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("book.ods");
    let named = TABLE.replace(
        "table:name=\"s\"",
        "table:name=\"needs more memory to convert than is safe to use\"",
    );
    write_ods(&path, &format!("<root>{named}</root>"), 0, "");
    check_ods_document(&path, 64 * MIB).unwrap();

    declare_sizes(&path, None, (3000 * MIB) as u32);
    let error = check_ods_document(&path, 64 * MIB).unwrap_err();
    assert_eq!(error.kind(), "invalid-data", "{error}");
}

fn write_stored_ods(path: &Path) {
    let mut zip = zip::ZipWriter::new(File::create(path).unwrap());
    let options =
        zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    zip.start_file("content.xml", options).unwrap();
    zip.write_all(format!("<root>{TABLE}</root>").as_bytes())
        .unwrap();
    zip.finish().unwrap();
}

fn declare_sizes(path: &Path, compressed: Option<u32>, uncompressed: u32) {
    let mut bytes = std::fs::read(path).unwrap();
    let central = bytes
        .windows(4)
        .rposition(|window| window == b"PK\x01\x02")
        .unwrap();
    if let Some(compressed) = compressed {
        bytes[central + 20..central + 24].copy_from_slice(&compressed.to_le_bytes());
    }
    bytes[central + 24..central + 28].copy_from_slice(&uncompressed.to_le_bytes());
    std::fs::write(path, bytes).unwrap();
}

#[test]
fn a_stored_entry_with_differing_sizes_is_damaged_only_past_the_ceiling() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("book.ods");
    write_stored_ods(&path);
    declare_sizes(&path, None, (64 * MIB) as u32);
    let at_the_ceiling = check_ods_document(&path, 64 * MIB);
    assert_ne!(
        at_the_ceiling.map_err(|e| e.kind()).err(),
        Some("needs-memory")
    );

    declare_sizes(&path, None, (64 * MIB + 1) as u32);
    let error = check_ods_document(&path, 64 * MIB).unwrap_err();
    assert_eq!(error.kind(), "invalid-data", "{error}");

    declare_sizes(&path, Some((64 * MIB + 1) as u32), (64 * MIB + 1) as u32);
    for budget in [0, 64 * MIB] {
        let error = check_ods_document(&path, budget).unwrap_err();
        assert_eq!(error.kind(), "needs-memory", "{error}");
        assert!(error.to_string().contains("pre-flight limit"), "{error}");
        assert!(error
            .fields()
            .contains(&("detailTag", "ods-refused".to_string())));
    }
}

#[test]
fn a_part_that_declares_less_than_it_holds_is_refused_as_unreadable_never_truncated() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("book.ods");
    write_ods_of(&path, 70 * MIB);
    declare_sizes(&path, None, MIB as u32);
    let error = check_ods_document(&path, 64 * MIB).unwrap_err();
    assert_eq!(error.kind(), "read-failed", "{error}");
    assert!(
        error.to_string().contains("declared uncompressed size"),
        "{error}"
    );
}

#[test]
fn a_part_whose_prefix_rewrite_would_outgrow_its_cap_is_refused_by_the_preflight() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("book.ods");
    let row = format!("<t:table-row a='{}'/>", "\"".repeat(2000));
    let content = format!(
        "<o:document-content xmlns:o=\"urn:oasis:names:tc:opendocument:xmlns:office:1.0\" xmlns:t=\"urn:oasis:names:tc:opendocument:xmlns:table:1.0\"><t:table t:name=\"s\">{}</t:table></o:document-content>",
        row.repeat(20_000)
    );
    write_ods(&path, &content, 0, "");

    let error = check_ods_document(&path, 128 * MIB).unwrap_err();

    assert_eq!(error.kind(), "needs-memory", "{error}");
    assert!(
        error.to_string().contains("would take more than 256.0 MiB"),
        "{error}"
    );
}

#[test]
fn stored_content_is_damaged_when_its_sizes_differ_by_one_either_way_past_the_ceiling() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("book.ods");
    write_stored_ods(&path);
    let size = (64 * MIB + 2) as u32;
    for (declared, expected) in [
        (size - 1, "invalid-data"),
        (size, "needs-memory"),
        (size + 1, "invalid-data"),
    ] {
        write_stored_ods(&path);
        declare_sizes(&path, Some(size), declared);
        let error = check_ods_document(&path, 64 * MIB).unwrap_err();
        assert_eq!(error.kind(), expected, "{declared}: {error}");
    }
}

fn bounded(reader: impl Read, ceiling: u64) -> (Result<Vec<u8>, ()>, Option<Stop>) {
    let status = Status::default();
    let mut part = Vec::new();
    let result = Bounded::new(reader, ceiling, status.clone())
        .read_to_end(&mut part)
        .map(|_| part)
        .map_err(drop);
    (result, stopped(&status))
}

#[test]
fn the_content_read_stops_one_byte_past_the_ceiling_and_never_truncates() {
    let (exact, stop) = bounded(std::io::repeat(b'x').take(100), 100);
    assert_eq!(exact.ok().map(|bytes| bytes.len()), Some(100));
    assert!(stop.is_none());

    let (over, stop) = bounded(std::io::repeat(b'x').take(101), 100);
    assert!(over.is_err());
    assert!(matches!(stop, Some(Stop::Over)));

    let (lying, stop) = bounded(std::io::repeat(b'x'), 100);
    assert!(lying.is_err());
    assert!(matches!(stop, Some(Stop::Over)));
}

struct Counted<'a>(&'a std::cell::Cell<u64>);

impl Read for Counted<'_> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        buf.fill(b'x');
        self.0.set(self.0.get() + buf.len() as u64);
        Ok(buf.len())
    }
}

#[test]
fn a_part_that_never_ends_is_read_exactly_one_byte_past_the_ceiling() {
    let consumed = std::cell::Cell::new(0);

    let (result, stop) = bounded(Counted(&consumed), 100);

    assert!(result.is_err());
    assert!(matches!(stop, Some(Stop::Over)));
    assert_eq!(consumed.get(), 101);
}

#[test]
fn a_ceiling_of_u64_max_reads_the_whole_part() {
    let (part, stop) = bounded(std::io::Cursor::new(b"abc".to_vec()), u64::MAX);

    assert_eq!(part.ok(), Some(b"abc".to_vec()));
    assert!(stop.is_none());
}

#[test]
fn a_failing_part_reports_the_read_error_and_not_an_overrun() {
    struct Broken;
    impl Read for Broken {
        fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
            Err(std::io::Error::other("flate stream broke"))
        }
    }

    let (result, stop) = bounded(Broken, 100);

    assert!(result.is_err());
    assert!(matches!(stop, Some(Stop::Input(message)) if message.contains("flate stream broke")));
}
