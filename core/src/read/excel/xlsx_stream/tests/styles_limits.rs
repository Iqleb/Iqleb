use super::*;

#[test]
fn oversized_styles_xml_fails_without_being_inflated() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("oversized-styles.xlsx");
    let file = File::create(&path).unwrap();
    let mut zip = zip::ZipWriter::new(file);
    let opts = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    zip.start_file("xl/styles.xml", opts).unwrap();
    zip.write_all(b"<styleSheet>").unwrap();
    let chunk = [b' '; 8 * 1024];
    for _ in 0..=(MAX_STYLES_XML_BYTES / chunk.len() as u64) {
        zip.write_all(&chunk).unwrap();
    }
    zip.write_all(b"<cellXfs count=\"1\"><xf numFmtId=\"14\"/></cellXfs></styleSheet>")
        .unwrap();
    zip.finish().unwrap();

    assert!(
        read_styles(&path, "xl/styles.xml").is_err(),
        "an oversized styles table must return an error"
    );
}

#[test]
fn styles_under_the_limit_still_classify_dates() {
    let xml = br#"<styleSheet><cellXfs count="1"><xf numFmtId="14"/></cellXfs></styleSheet>"#;
    assert_eq!(
        read_styles_bounded(&xml[..], xml.len() as u64).unwrap(),
        vec![Classification::DateOnly]
    );
}
