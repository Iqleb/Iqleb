use super::ods::{needs_zip64, rewrite_cap, staged, staging_refused, Refusal};
use super::ods_stream::{stopped, Mode, Rewriter, Status, Stop};
use super::{load, ods_staged, sheets_within, Budget, Kind, Sniffed};
use std::io::{BufRead, Cursor, Read, Write};
use std::path::Path;

pub(super) struct Rewritten {
    pub(super) bytes: Vec<u8>,
    pub(super) renamed: bool,
}

pub(super) fn rewrite(bytes: &[u8], mode: Mode, cap: u64) -> Result<Rewritten, Refusal> {
    let status = Status::default();
    let mut rewriter = Rewriter::new(
        Cursor::new(bytes.to_vec()),
        mode,
        bytes.len() as u64,
        cap,
        status.clone(),
    );
    let mut out = Vec::new();
    match rewriter.read_to_end(&mut out) {
        Ok(_) => Ok(Rewritten {
            bytes: out,
            renamed: rewriter.renamed,
        }),
        Err(_) => match stopped(&status) {
            Some(Stop::Growth { input, cap }) => Err(Refusal::Growth { input, cap }),
            _ => panic!("the rewrite stopped without a growth refusal"),
        },
    }
}

const ROW: &str = "<table:table-row>\n  <table:table-cell office:value-type=\"float\" office:value=\"1\"><text:p>1</text:p></table:table-cell>\n</table:table-row>\n";

fn write_indented_ods(path: &Path, rows: usize) -> usize {
    let content = format!(
        "<office:document-content><table:table table:name=\"s\">\n{}</table:table></office:document-content>",
        ROW.repeat(rows)
    );
    let mut zip = zip::ZipWriter::new(std::fs::File::create(path).unwrap());
    let options = zip::write::SimpleFileOptions::default();
    zip.start_file("content.xml", options).unwrap();
    zip.write_all(content.as_bytes()).unwrap();
    zip.finish().unwrap();
    content.len()
}

fn staged_content_len(path: &Path, limit: u64) -> Option<usize> {
    staged_content(path, limit).map(|(content, _)| content.len())
}

#[test]
fn the_staged_copy_reads_content_up_to_the_limit_it_is_given() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("book.ods");
    let full = write_indented_ods(&path, 200);

    let whole = staged_content_len(&path, full as u64).unwrap();
    assert!(whole < full);
    assert_eq!(staged_content_len(&path, 1 << 30), Some(whole));
    assert_ne!(staged_content_len(&path, full as u64 / 2), Some(whole));
}

#[test]
fn the_staged_limit_follows_the_memory_budget_of_the_read() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("book.ods");
    let full = write_indented_ods(&path, 490_000);
    assert!(full as u64 > 64 * 1024 * 1024);
    let sniffed = Sniffed {
        kind: Some(Kind::Ods),
        head: Vec::new(),
    };
    let measure = |budget| {
        let (temp, _) = ods_staged(&path, &sniffed, budget).ok().flatten()?;
        let mut archive = zip::ZipArchive::new(std::fs::File::open(temp.path()).unwrap()).unwrap();
        let size = archive.by_name("content.xml").unwrap().size();
        Some(size)
    };
    let whole = staged_content_len(&path, 1 << 30).unwrap() as u64;

    assert_eq!(measure(1 << 30), Some(whole));
    assert_ne!(measure(0), Some(whole));
}

const NAMESPACES: &str = "xmlns:o=\"urn:oasis:names:tc:opendocument:xmlns:office:1.0\" xmlns:t=\"urn:oasis:names:tc:opendocument:xmlns:table:1.0\"";

fn foreign_prefixed(body: &str) -> Vec<u8> {
    format!("<o:document-content {NAMESPACES}>{body}</o:document-content>").into_bytes()
}

#[test]
fn a_rewrite_past_its_cap_is_not_made() {
    let row = format!("<t:table-row a='{}'/>", "\"".repeat(2000));
    let hostile = foreign_prefixed(&row.repeat(50));

    assert!(matches!(
        rewrite(&hostile, Mode::Rename, hostile.len() as u64 * 2),
        Err(Refusal::Growth { .. })
    ));
}

const OFFICE: &str = "urn:oasis:names:tc:opendocument:xmlns:office:1.0";
const TABLE: &str = "urn:oasis:names:tc:opendocument:xmlns:table:1.0";

fn default_namespaced(unit: &str, count: usize) -> Vec<u8> {
    format!(
        "<document-content xmlns=\"{OFFICE}\" xmlns:t=\"{TABLE}\"><t:table t:name=\"s\"/>{}</document-content>",
        unit.repeat(count)
    )
    .into_bytes()
}

#[test]
fn a_rewrite_is_charged_input_plus_output_and_refused_one_byte_past_the_cap() {
    for unit in [
        "<a/>",
        "<a></a>",
        "<ab/>",
        "<abc/>",
        "<a><b/></a>",
        "<x:a xmlns:x=\"urn:x\"/>",
    ] {
        let content = default_namespaced(unit, 2_000);
        let exact = rewrite(&content, Mode::Rename, u64::MAX)
            .unwrap()
            .bytes
            .len();
        assert!(
            exact > content.len() * 2 || unit.starts_with("<x:"),
            "{unit}"
        );

        let charge = (content.len() + exact) as u64;
        let at_the_cap = rewrite(&content, Mode::Rename, charge).unwrap();
        assert_eq!(at_the_cap.bytes.len(), exact, "{unit}");
        match rewrite(&content, Mode::Rename, charge - 1) {
            Err(Refusal::Growth { input, cap }) => {
                assert_eq!(input, content.len() as u64, "{unit}");
                assert_eq!(cap, charge - 1, "{unit}");
            }
            _ => panic!("{unit}: not refused one byte past the cap"),
        }
    }
}

#[test]
fn a_valid_default_namespace_part_that_more_than_doubles_is_staged_below_the_budget() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("book.ods");
    for unit in ["<a/>", "<a></a>", "<ab/>", "<abc/>", "<a><b/></a>"] {
        write_content_ods(&path, &default_namespaced(unit, 200_000));

        let (_, renamed_flag) = staged(&path, 64 * 1024 * 1024).unwrap().unwrap();

        assert!(renamed_flag, "{unit}");
        assert_eq!(
            sheets_within(&path, 256 * 1024 * 1024).unwrap()[0].name,
            "s"
        );
    }
}

#[test]
fn an_indentation_strip_never_grows_the_part() {
    let indented = format!(
        "<office:document-content><table:table table:name=\"s\">\n{}</table:table></office:document-content>",
        ROW.repeat(50)
    );

    let stripped = rewrite(indented.as_bytes(), Mode::StripOnly, u64::MAX).unwrap();

    assert!(stripped.bytes.len() < indented.len());
}

fn write_workbook(path: &Path, manifest_bytes: usize, rows: usize, text: usize) -> u64 {
    let body = format!(
        "<table:table-row>\n  <table:table-cell office:value-type=\"string\"><text:p>{}</text:p></table:table-cell>\n</table:table-row>\n",
        "x".repeat(text)
    )
    .repeat(rows);
    let content = format!(
        "<office:document-content xmlns:office=\"urn:oasis:names:tc:opendocument:xmlns:office:1.0\" xmlns:table=\"urn:oasis:names:tc:opendocument:xmlns:table:1.0\" xmlns:text=\"urn:oasis:names:tc:opendocument:xmlns:text:1.0\">\n<office:body>\n<office:spreadsheet>\n<table:table table:name=\"s\">\n{body}</table:table>\n</office:spreadsheet>\n</office:body>\n</office:document-content>"
    );
    let mut zip = zip::ZipWriter::new(std::fs::File::create(path).unwrap());
    let stored =
        zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    let deflated = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    zip.start_file("mimetype", stored).unwrap();
    zip.write_all(b"application/vnd.oasis.opendocument.spreadsheet")
        .unwrap();
    zip.start_file("META-INF/manifest.xml", deflated).unwrap();
    zip.write_all(b"<m>").unwrap();
    zip.write_all(&vec![b' '; manifest_bytes]).unwrap();
    zip.write_all(b"</m>").unwrap();
    zip.start_file("content.xml", deflated).unwrap();
    zip.write_all(content.as_bytes()).unwrap();
    zip.finish().unwrap();
    content.len() as u64
}

fn staged_manifest_len(path: &Path) -> Option<u64> {
    let (temp, _) = staged(path, 1 << 30).ok().flatten()?;
    let mut archive = zip::ZipArchive::new(std::fs::File::open(temp.path()).unwrap()).unwrap();
    let size = archive.by_name("META-INF/manifest.xml").unwrap().size();
    Some(size)
}

#[test]
fn a_manifest_of_nine_mebibytes_is_carried_whole_and_one_past_64_mib_is_not_staged() {
    const MIB: usize = 1024 * 1024;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("book.ods");

    write_workbook(&path, 9 * MIB, 3, 10);
    assert_eq!(staged_manifest_len(&path), Some((9 * MIB + 7) as u64));

    write_workbook(&path, 64 * MIB - 7, 3, 10);
    assert_eq!(staged_manifest_len(&path), Some(64 * MIB as u64));

    write_workbook(&path, 64 * MIB - 6, 3, 10);
    assert_eq!(staged_manifest_len(&path), None);
}

#[test]
fn the_budget_of_the_read_reaches_the_staging_of_a_large_indented_sheet() {
    const MIB: u64 = 1024 * 1024;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("book.ods");
    let content = write_workbook(&path, 0, 6_800, 10_000);
    assert!(content > 64 * MIB);

    let listed = sheets_within(&path, 1024 * MIB).unwrap();
    assert_eq!(listed[0].name, "s");
    assert_eq!(
        load(&path, &Budget::new(&path, 1024 * MIB)).unwrap().sheets[0].name,
        "s"
    );

    let refused = sheets_within(&path, 128 * MIB).unwrap_err();
    assert_eq!(refused.kind(), "needs-memory", "{refused}");
    assert!(load(&path, &Budget::new(&path, 128 * MIB)).is_err());
}

#[test]
fn staging_that_would_outgrow_its_cap_refuses_with_its_own_sentence() {
    let path = Path::new("book.ods");

    let growth = staging_refused(
        path,
        0,
        Refusal::Growth {
            input: 3 * 1024 * 1024,
            cap: 5 * 1024 * 1024,
        },
    );
    assert_eq!(growth.kind(), "needs-memory", "{growth}");
    let tag = |error: &crate::IqlebError| {
        error
            .fields()
            .into_iter()
            .find(|(key, _)| *key == "detailTag")
            .map(|(_, value)| value)
    };
    assert_eq!(tag(&growth).as_deref(), Some("ods-refused"));
    let text = growth.to_string();
    assert!(
        text.contains("preparing content.xml (3.0 MiB) for the spreadsheet reader would take more than 5.0 MiB"),
        "{text}"
    );

    let over = staging_refused(path, 64 * 1024 * 1024, Refusal::Over);
    assert!(
        over.to_string()
            .contains("content.xml is larger than the 64.0 MiB ODS pre-flight limit"),
        "{over}"
    );
    assert_eq!(tag(&over).as_deref(), Some("ods-refused"));
}

#[test]
fn a_part_whose_rewrite_would_outgrow_its_cap_is_refused_not_read_raw() {
    const MIB: u64 = 1024 * 1024;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("book.ods");
    let row = format!("<t:table-row a='{}'/>", "\"".repeat(2000));
    let body = format!("<t:table t:name=\"s\">{}</t:table>", row.repeat(20_000));
    let content = foreign_prefixed(&body);
    let mut zip = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
    let stored =
        zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    zip.start_file("mimetype", stored).unwrap();
    zip.write_all(b"application/vnd.oasis.opendocument.spreadsheet")
        .unwrap();
    zip.start_file("content.xml", stored).unwrap();
    zip.write_all(&content).unwrap();
    zip.finish().unwrap();

    let error = sheets_within(&path, 128 * MIB).unwrap_err();

    assert_eq!(error.kind(), "needs-memory", "{error}");
    assert!(
        error.to_string().contains("would take more than 256.0 MiB"),
        "{error}"
    );
    assert!(load(&path, &Budget::new(&path, 128 * MIB)).is_err());
}

#[test]
fn the_cap_is_four_ceilings_and_saturates() {
    assert_eq!(rewrite_cap(64 * 1024 * 1024), 256 * 1024 * 1024);
    assert_eq!(rewrite_cap(0), 0);
    assert_eq!(rewrite_cap(u64::MAX), usize::MAX);
}

#[test]
fn a_staged_entry_past_4_gib_is_written_as_zip64() {
    assert!(!needs_zip64(u64::from(u32::MAX), u64::from(u32::MAX)));
    assert!(needs_zip64(u64::from(u32::MAX) + 1, u64::from(u32::MAX)));
}

fn write_content_ods(path: &Path, content: &[u8]) {
    let mut zip = zip::ZipWriter::new(std::fs::File::create(path).unwrap());
    let stored =
        zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    zip.start_file("mimetype", stored).unwrap();
    zip.write_all(b"application/vnd.oasis.opendocument.spreadsheet")
        .unwrap();
    zip.start_file("META-INF/manifest.xml", stored).unwrap();
    zip.write_all(b"<manifest:manifest xmlns:manifest=\"urn:oasis:names:tc:opendocument:xmlns:manifest:1.0\"/>")
        .unwrap();
    zip.start_file("content.xml", zip::write::SimpleFileOptions::default())
        .unwrap();
    zip.write_all(content).unwrap();
    zip.finish().unwrap();
}

#[test]
fn a_rename_keeps_the_text_before_between_and_after_the_renamed_tags() {
    let mut content = foreign_prefixed("lead<t:table/>mid<t:table/>tail");
    content.extend_from_slice(b"\n<!--after-->");

    let renamed =
        String::from_utf8(rewrite(&content, Mode::Rename, u64::MAX).unwrap().bytes).unwrap();

    assert!(
        renamed.contains(
            "lead<table:table/>mid<table:table/>tail</office:document-content>\n<!--after-->"
        ),
        "{renamed}"
    );
}

#[test]
fn the_staged_flag_says_whether_prefixes_were_renamed() {
    let dir = tempfile::tempdir().unwrap();
    let renamed_path = dir.path().join("renamed.ods");
    write_content_ods(&renamed_path, &foreign_prefixed("<t:table t:name=\"s\"/>"));
    let indented_path = dir.path().join("indented.ods");
    write_indented_ods(&indented_path, 3);

    let (_, renamed_flag) = staged(&renamed_path, 1 << 20).unwrap().unwrap();
    let (_, indented_flag) = staged(&indented_path, 1 << 20).unwrap().unwrap();

    assert!(renamed_flag);
    assert!(!indented_flag);
}

fn write_padded_ods(path: &Path, total: usize) {
    let head = "<office:document-content><table:table table:name=\"s\">\n";
    let tail = "</table:table></office:document-content>";
    let padding = " ".repeat(total - head.len() - tail.len());
    write_content_ods(path, format!("{head}{padding}{tail}").as_bytes());
}

#[test]
fn the_staging_ceiling_is_the_preflight_ceiling_to_the_byte() {
    const MIB: usize = 1024 * 1024;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("book.ods");
    let sniffed = Sniffed {
        kind: Some(Kind::Ods),
        head: Vec::new(),
    };
    let budget = 130 * MIB as u64;

    write_padded_ods(&path, 65 * MIB);
    assert!(matches!(ods_staged(&path, &sniffed, budget), Ok(Some(_))));

    write_padded_ods(&path, 65 * MIB + 1);
    let Err(error) = ods_staged(&path, &sniffed, budget) else {
        panic!("one byte over the ceiling is refused");
    };
    assert_eq!(error.kind(), "needs-memory", "{error}");
    assert!(error.to_string().contains("65.0 MiB"), "{error}");
}

#[test]
fn a_part_whose_renamed_copy_is_more_than_twice_its_size_is_staged_within_the_allowance() {
    const MIB: usize = 1024 * 1024;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("book.ods");
    let content = default_namespaced("<a></a>", 8 * MIB / 7 - 64);
    assert!(content.len() < 8 * MIB);
    write_content_ods(&path, &content);

    let (rewritten, renamed_flag) = staged_content(&path, 8 * MIB as u64).unwrap();

    assert!(renamed_flag);
    assert!(rewritten.len() > content.len() * 2);
    assert!(content.len() + rewritten.len() <= 4 * 8 * MIB);
}

#[test]
fn staging_refuses_a_rename_whose_part_and_copy_together_pass_four_ceilings() {
    const MIB: usize = 1024 * 1024;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("book.ods");
    let row = format!("<t:table-row a='{}'/>", "\"".repeat(2000));
    let content = foreign_prefixed(&format!(
        "<t:table t:name=\"s\">{}</t:table>",
        row.repeat(MIB / 2200)
    ));
    assert!(content.len() < MIB);
    write_content_ods(&path, &content);

    assert!(matches!(
        staged(&path, MIB as u64),
        Err(Refusal::Growth { input, cap })
            if input == content.len() as u64 && cap == 4 * MIB as u64
    ));
    assert!(matches!(staged(&path, 2 * MIB as u64), Ok(Some(_))));
}

#[test]
fn an_indented_default_namespace_part_near_the_ceiling_is_staged_in_one_pass() {
    const MIB: usize = 1024 * 1024;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("book.ods");
    let content = default_namespaced("<a></a>\n  ", 95 * MIB / 100 / 10);
    assert!(content.len() < MIB);
    write_content_ods(&path, &content);

    let (kept, renamed_flag) = staged_content(&path, MIB as u64).unwrap();

    assert!(renamed_flag);
    assert!(kept.len() > content.len() * 2);
    assert!(content.len() + kept.len() <= 4 * MIB);
}

#[test]
fn renaming_and_stripping_in_one_pass_gives_the_bytes_of_the_two_steps() {
    let documents = [
        format!(
            "<o:document-content xmlns:o=\"{OFFICE}\" xmlns:t=\"{TABLE}\" xmlns:x=\"urn:oasis:names:tc:opendocument:xmlns:text:1.0\">\n  <o:body>\n    <t:table t:name=\"s\">\n      <t:table-row>\n        <t:table-cell o:value-type=\"string\">\n          <x:p>  keep this  </x:p>\n          <x:p> <x:span> nested </x:span> </x:p>\n        </t:table-cell>\n      </t:table-row>\n    </t:table>\n  </o:body>\n</o:document-content>\n"
        ),
        format!(
            "<document-content xmlns=\"{OFFICE}\" xmlns:t=\"{TABLE}\">\n  <t:table t:name=\"s\">\n    <a></a>\n    <b/>\n  </t:table>\n</document-content>"
        ),
        format!(
            "<o:document-content xmlns:o=\"{OFFICE}\" xmlns:t=\"{TABLE}\" xmlns:x=\"urn:oasis:names:tc:opendocument:xmlns:text:1.0\">\n  <t:table t:name=\"s\">\n  <table:bogus xmlns:table=\"urn:not-odf\">\n  <x:p> a </x:p>\n  </table:bogus>\n  <x:p>\n   text\n  </x:p>\n  </t:table>\n</o:document-content>"
        ),
        format!(
            "<o:document-content xmlns:o=\"{OFFICE}\" xmlns:t=\"{TABLE}\"><t:table t:name=\"s\"><t:table-row/></t:table></o:document-content>"
        ),
        format!(
            "<o:document-content xmlns:o=\"{OFFICE}\" xmlns:table=\"{TABLE}\">\n  <table:table table:name=\"s\">\n  </table:table>\n</o:document-content>"
        ),
        format!(
            "<o:document-content xmlns:o=\"{OFFICE}\" xmlns:t=\"{TABLE}\" xmlns:x=\"urn:oasis:names:tc:opendocument:xmlns:text:1.0\"><t:table t:name=\"s\"><x:p x:style-name=\"P1\">   </x:p>\n</t:table></o:document-content>"
        ),
    ];
    for document in documents {
        let bytes = document.into_bytes();
        let renamed = rewrite(&bytes, Mode::Rename, u64::MAX).unwrap();
        let two_steps = rewrite(&renamed.bytes, Mode::StripOnly, u64::MAX).unwrap();

        let one_pass = rewrite(&bytes, Mode::RenameAndStrip, u64::MAX).unwrap();

        assert!(one_pass.renamed);
        assert_eq!(
            String::from_utf8(one_pass.bytes).unwrap(),
            String::from_utf8(two_steps.bytes).unwrap()
        );
    }
}

fn staged_content(path: &Path, limit: u64) -> Option<(Vec<u8>, bool)> {
    let (temp, renamed) = staged(path, limit).ok().flatten()?;
    let mut archive = zip::ZipArchive::new(std::fs::File::open(temp.path()).unwrap()).unwrap();
    let mut content = Vec::new();
    archive
        .by_name("content.xml")
        .unwrap()
        .read_to_end(&mut content)
        .unwrap();
    Some((content, renamed))
}

#[test]
fn a_document_that_declares_a_prefix_but_renames_nothing_is_only_stripped() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("book.ods");
    let document = format!(
        "<office:document-content xmlns:office=\"{OFFICE}\" xmlns:table=\"{TABLE}\">\n  <table:table table:name=\"s\" xmlns:other=\"urn:other\">\n  </table:table>\n</office:document-content>"
    )
    .into_bytes();
    assert!(!rewrite(&document, Mode::Rename, u64::MAX).unwrap().renamed);
    write_content_ods(&path, &document);

    let (kept, renamed_flag) = staged_content(&path, 1 << 20).unwrap();

    assert!(!renamed_flag);
    assert_eq!(
        kept,
        rewrite(&document, Mode::StripOnly, u64::MAX).unwrap().bytes
    );
}

#[test]
fn a_part_with_nothing_to_rename_or_strip_is_not_staged() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("book.ods");
    let document = format!(
        "<office:document-content xmlns:office=\"{OFFICE}\" xmlns:table=\"{TABLE}\"><table:table table:name=\"s\"><table:table-row/></table:table></office:document-content>"
    );
    write_content_ods(&path, document.as_bytes());

    assert!(matches!(staged(&path, 1 << 20), Ok(None)));
}

#[test]
fn a_byte_order_mark_is_dropped_from_the_staged_part() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("book.ods");
    let mut content = b"\xEF\xBB\xBF".to_vec();
    content.extend_from_slice(&foreign_prefixed("<t:table t:name=\"s\"/>"));
    write_content_ods(&path, &content);

    let (kept, renamed_flag) = staged_content(&path, 1 << 20).unwrap();

    assert!(renamed_flag);
    assert!(kept.starts_with(b"<office:document-content"), "{kept:?}");
}

#[test]
fn a_part_the_namespace_reader_cannot_follow_is_still_stripped() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("book.ods");
    let declarations: String = (0..300)
        .map(|n| format!(" xmlns:p{n}=\"urn:p{n}\""))
        .collect();
    let document = format!(
        "<office:document-content xmlns:office=\"{OFFICE}\"{declarations}>\n  <office:body>\n  </office:body>\n</office:document-content>"
    );
    write_content_ods(&path, document.as_bytes());

    let (kept, renamed_flag) = staged_content(&path, 1 << 20).unwrap();

    assert!(!renamed_flag);
    assert!(kept.len() < document.len());
    assert!(!kept.windows(2).any(|pair| pair == b">\n"), "{kept:?}");
}

#[test]
fn reading_the_rewrite_one_byte_at_a_time_gives_the_bytes_of_a_bulk_read() {
    let content = foreign_prefixed(&format!(
        "<t:table t:name=\"s\">\n  {}</t:table>",
        "<t:table-row>\n <o:a/> </t:table-row>\n".repeat(500)
    ));
    let bulk = rewrite(&content, Mode::RenameAndStrip, u64::MAX)
        .unwrap()
        .bytes;
    let status = Status::default();
    let mut rewriter = Rewriter::new(
        Cursor::new(content.clone()),
        Mode::RenameAndStrip,
        content.len() as u64,
        u64::MAX,
        status,
    );
    let (mut slow, mut byte) = (Vec::new(), [0u8; 1]);

    while rewriter.read(&mut byte).unwrap() == 1 {
        slow.push(byte[0]);
    }

    assert_eq!(slow, bulk);
}

#[test]
fn a_reader_that_takes_a_few_bytes_at_a_time_never_makes_the_rewriter_hold_the_part() {
    let content = foreign_prefixed(&"<o:a/>".repeat(1_000_000));
    let mut rewriter = Rewriter::new(
        Cursor::new(content.clone()),
        Mode::Rename,
        content.len() as u64,
        u64::MAX,
        Status::default(),
    );
    let (mut most, mut total) = (0, 0);

    loop {
        let length = {
            let chunk = rewriter.fill_buf().unwrap();
            chunk.len().min(7)
        };
        if length == 0 {
            break;
        }
        rewriter.consume(length);
        total += length;
        most = most.max(rewriter.out.capacity());
    }

    assert!(total > 10_000_000, "{total}");
    assert!(most < 1 << 20, "{most}");
}

#[test]
fn a_part_with_two_byte_order_marks_is_refused_before_staging() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("book.ods");
    let mut content = b"\xEF\xBB\xBF\xEF\xBB\xBF".to_vec();
    content.extend_from_slice(&foreign_prefixed("<t:table t:name=\"s\"/>"));
    write_content_ods(&path, &content);

    assert!(matches!(
        staged(&path, 1 << 20),
        Err(Refusal::TwoByteOrderMarks)
    ));
}

#[test]
fn a_part_that_fails_while_its_copy_is_written_is_left_to_the_reader() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("book.ods");
    let mut content = foreign_prefixed("<t:table t:name=\"s\"/>");
    let end = content.len() - 1;
    content.splice(end..end, *b"x");
    write_content_ods(&path, &content);

    assert!(matches!(staged(&path, 1 << 20), Ok(None)));
}
