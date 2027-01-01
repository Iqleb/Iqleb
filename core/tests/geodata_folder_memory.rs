use std::io::Write;

fn seeded_document() -> String {
    let name = "a".repeat(100_000);
    let marks = "<Placemark/>".repeat(1_000);
    format!(
        "<kml xmlns=\"http://www.opengis.net/kml/2.2\"><Folder><name>{name}</name>{marks}</Folder></kml>"
    )
}

fn assert_needs_memory(file_name: &str, bytes: &[u8]) {
    std::env::set_var("IQLEB_MEMORY_BUDGET_MB", "200");
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join(file_name);
    std::fs::write(&input, bytes).unwrap();
    let error = iqleb_core::inspect(&input, None).expect_err("over the budget");
    assert_eq!(error.kind(), "needs-memory", "{error}");
}

#[test]
fn kml_reader_charges_repeated_folder_names() {
    assert_needs_memory("seeded.kml", seeded_document().as_bytes());
}

#[test]
fn kmz_reader_charges_repeated_folder_names() {
    let mut bytes = std::io::Cursor::new(Vec::new());
    let mut zip = zip::ZipWriter::new(&mut bytes);
    zip.start_file("doc.kml", zip::write::SimpleFileOptions::default())
        .unwrap();
    zip.write_all(seeded_document().as_bytes()).unwrap();
    zip.finish().unwrap();
    assert_needs_memory("seeded.kmz", &bytes.into_inner());
}
