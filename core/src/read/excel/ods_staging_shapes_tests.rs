use super::ods::staged;
use super::ods_staging_tests::rewrite;
use super::ods_stream::Mode;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::Path;

const OFFICE: &str = "urn:oasis:names:tc:opendocument:xmlns:office:1.0";
const TABLE: &str = "urn:oasis:names:tc:opendocument:xmlns:table:1.0";
const TEXT: &str = "urn:oasis:names:tc:opendocument:xmlns:text:1.0";

fn root(body: &str) -> Vec<u8> {
    format!(
        "<o:document-content xmlns:o=\"{OFFICE}\" xmlns:t=\"{TABLE}\" xmlns:x=\"{TEXT}\" xmlns:f=\"urn:foreign\">{body}</o:document-content>"
    )
    .into_bytes()
}

fn one_pass(content: &[u8]) -> String {
    let kept = rewrite(content, Mode::RenameAndStrip, u64::MAX).unwrap();
    assert!(kept.renamed);
    let renamed = rewrite(content, Mode::Rename, u64::MAX).unwrap();
    let two_steps = rewrite(&renamed.bytes, Mode::StripOnly, u64::MAX).unwrap();
    let kept = String::from_utf8(kept.bytes).unwrap();
    assert_eq!(kept, String::from_utf8(two_steps.bytes).unwrap());
    kept
}

fn expected(body: &str) -> String {
    format!(
        "<office:document-content xmlns:o=\"{OFFICE}\" xmlns:t=\"{TABLE}\" xmlns:x=\"{TEXT}\" xmlns:f=\"urn:foreign\">{body}</office:document-content>"
    )
}

#[test]
fn an_empty_foreign_element_inside_a_paragraph_is_dropped_without_its_parent() {
    let content = root(
        "\n  <t:table t:name=\"s\">\n    <x:p>a<text:e xmlns:text=\"urn:foreign\"/>b</x:p>\n    <x:p>c<text:e xmlns:text=\"urn:foreign\"></text:e>d</x:p>\n    <x:p>e<text:e xmlns:text=\"urn:foreign\"/></x:p>\n  </t:table>\n",
    );

    assert_eq!(
        one_pass(&content),
        expected(
            "<table:table table:name=\"s\"><text:p>ab</text:p><text:p>cd</text:p><text:p>e</text:p></table:table>"
        )
    );
}

#[test]
fn a_paragraph_nested_in_a_paragraph_keeps_the_text_after_the_inner_one() {
    let content = root(
        "<t:table t:name=\"s\">\n  <x:p>a<x:p>b</x:p>\n  </x:p>\n  <x:p>\n  d\n  </x:p>\n</t:table>",
    );

    assert_eq!(
        one_pass(&content),
        expected(
            "<table:table table:name=\"s\"><text:p>a<text:p>b</text:p>\n  </text:p><text:p>\n  d\n  </text:p></table:table>"
        )
    );
}

fn renamed_ods(path: &Path) {
    let mut zip = zip::ZipWriter::new(std::fs::File::create(path).unwrap());
    let stored =
        zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    zip.start_file("mimetype", stored).unwrap();
    zip.write_all(b"application/vnd.oasis.opendocument.spreadsheet")
        .unwrap();
    zip.start_file("content.xml", stored).unwrap();
    zip.write_all(&root("<t:table t:name=\"s\"/>")).unwrap();
    zip.finish().unwrap();
}

fn version_needed(archive_path: &Path, name: &str) -> u16 {
    let mut archive = zip::ZipArchive::new(std::fs::File::open(archive_path).unwrap()).unwrap();
    let start = archive.by_name(name).unwrap().header_start();
    let mut file = std::fs::File::open(archive_path).unwrap();
    file.seek(SeekFrom::Start(start + 4)).unwrap();
    let mut version = [0u8; 2];
    file.read_exact(&mut version).unwrap();
    u16::from_le_bytes(version)
}

fn staged_content_version(path: &Path, limit: u64) -> u16 {
    let (temp, renamed) = staged(path, limit).unwrap().unwrap();
    assert!(renamed);
    version_needed(temp.path(), "content.xml")
}

#[test]
fn the_staged_content_entry_is_zip64_exactly_when_its_largest_rewrite_passes_4_gib() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("in.ods");
    renamed_ods(&path);

    assert_eq!(staged_content_version(&path, 1 << 30), 10);
    assert_eq!(staged_content_version(&path, 2 << 30), 45);
}

#[test]
fn a_cell_nested_in_a_shape_gives_the_outer_untyped_cell_no_type() {
    let nested = "<table:table-cell><draw:frame><table:table-cell><text:p>in</text:p></table:table-cell></draw:frame></table:table-cell>";
    let with_text = nested.replace("</draw:frame>", "</draw:frame><text:p>out</text:p>");
    let namespaces = "xmlns:office=\"urn:oasis:names:tc:opendocument:xmlns:office:1.0\" xmlns:table=\"urn:oasis:names:tc:opendocument:xmlns:table:1.0\" xmlns:text=\"urn:oasis:names:tc:opendocument:xmlns:text:1.0\" xmlns:draw=\"urn:oasis:names:tc:opendocument:xmlns:drawing:1.0\"";
    let wrap = |body: &str| format!("<office:body {namespaces}>{body}</office:body>");
    let read = |body: &str| {
        let bytes = rewrite(wrap(body).as_bytes(), Mode::Rename, u64::MAX)
            .unwrap()
            .bytes;
        String::from_utf8(bytes).unwrap()
    };

    assert_eq!(read(nested), wrap(nested));
    assert_eq!(
        read(&with_text),
        wrap(&with_text.replacen(
            "<table:table-cell>",
            "<table:table-cell office:value-type=\"string\">",
            1
        ))
    );
}
