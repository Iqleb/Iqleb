use iqleb_core::inspect;
use std::path::{Path, PathBuf};

pub(super) fn corpus_dir(target: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("fuzz/corpus")
        .join(target)
}

pub(super) struct Case {
    pub(super) _dir: tempfile::TempDir,
    pub(super) path: PathBuf,
}

pub(super) fn place(bytes: &[u8], ext: &str) -> Case {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join(format!("seed.{ext}"));
    std::fs::write(&path, bytes).expect("write seed");
    Case { _dir: dir, path }
}

pub(super) fn outcome(bytes: &[u8], ext: &str, seed: &str) -> Option<&'static str> {
    let case = place(bytes, ext);
    match inspect(&case.path, None) {
        Ok(info) => {
            for row in &info.sample {
                assert_eq!(
                    row.len(),
                    info.columns.len(),
                    "{seed} as .{ext}: sample row width disagrees with the schema"
                );
            }
            None
        }
        Err(e) => {
            let kind = e.kind();
            assert!(!kind.is_empty(), "{seed} as .{ext}: error has no kind");
            assert!(
                !e.to_string().trim().is_empty(),
                "{seed} as .{ext}: error {kind} renders as nothing"
            );
            Some(kind)
        }
    }
}

pub(super) fn seed(target: &str, name: &str) -> Vec<u8> {
    let path = corpus_dir(target).join(name);
    std::fs::read(&path).unwrap_or_else(|e| panic!("missing seed {}: {e}", path.display()))
}

pub(super) fn workbook(sheet_xml: &str) -> Vec<u8> {
    use std::io::Write;
    use zip::write::SimpleFileOptions;

    let opts = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let parts = [
        ("_rels/.rels", r#"<Relationships><Relationship Id="rId1" Target="xl/workbook.xml"/></Relationships>"#.to_string()),
        ("xl/workbook.xml", r#"<workbook><sheets><sheet name="Sales" sheetId="1" r:id="rId1"/></sheets></workbook>"#.to_string()),
        ("xl/_rels/workbook.xml.rels", r#"<Relationships><Relationship Id="rId1" Target="worksheets/sheet1.xml"/></Relationships>"#.to_string()),
        ("xl/worksheets/sheet1.xml", sheet_xml.to_string()),
    ];
    for (name, body) in parts {
        zip.start_file(name, opts).expect("start zip entry");
        zip.write_all(body.as_bytes()).expect("write zip entry");
    }
    zip.finish().expect("finish zip").into_inner()
}
