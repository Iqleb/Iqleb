use super::support::*;
use super::*;

#[test]
fn oversized_shared_strings_xml_fails_without_being_inflated() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("oversized-shared-strings.xlsx");
    let file = File::create(&path).unwrap();
    let mut zip = zip::ZipWriter::new(file);
    let opts = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    zip.start_file("xl/sharedStrings.xml", opts).unwrap();
    zip.write_all(b"<sst>").unwrap();
    let chunk = [b' '; 8 * 1024];
    for _ in 0..=(TEST_SHARED_STRINGS_LIMIT / chunk.len() as u64) {
        zip.write_all(&chunk).unwrap();
    }
    zip.write_all(b"<si><t>first</t></si></sst>").unwrap();
    zip.finish().unwrap();

    assert!(
        read_shared_strings(&path, "xl/sharedStrings.xml").is_err(),
        "an oversized shared strings table must return an error"
    );
}

#[test]
fn a_declared_size_above_the_limit_is_refused_before_any_byte_is_read() {
    struct Unreadable;
    impl Read for Unreadable {
        fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
            panic!("the part must not be read");
        }
    }
    assert!(read_shared_strings_bounded(Unreadable, 2048, 1024).is_err());
}
