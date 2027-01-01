use std::path::{Path, PathBuf};

pub(super) fn stage_fixture(dir: &Path, name: &str) -> PathBuf {
    let source = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name);
    let staged = dir.join(name);
    std::fs::copy(&source, &staged).expect("copy fixture");
    staged
}

pub(super) fn ods_with_content(
    dir: &Path,
    name: &str,
    replacements: &[(impl AsRef<str>, impl AsRef<str>)],
) -> PathBuf {
    use std::io::{Read, Write};
    use zip::write::SimpleFileOptions;

    let source = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/people.ods");
    let bytes = std::fs::read(&source).expect("read people.ods");
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes)).expect("open people.ods");

    let mut content = String::new();
    archive
        .by_name("content.xml")
        .expect("people.ods has content.xml")
        .read_to_string(&mut content)
        .expect("content.xml is utf8");
    for (from, to) in replacements {
        let (needle, replacement) = (from.as_ref(), to.as_ref());
        assert!(
            content.contains(needle),
            "people.ods no longer contains {needle}"
        );
        content = content.replacen(needle, replacement, 1);
    }

    let path = dir.join(name);
    let mut zip = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).unwrap();
        let entry_name = entry.name().unwrap().to_string();
        let options = SimpleFileOptions::default().compression_method(entry.compression());
        let mut data = Vec::new();
        entry.read_to_end(&mut data).unwrap();
        zip.start_file(&entry_name, options).unwrap();
        zip.write_all(if entry_name == "content.xml" {
            content.as_bytes()
        } else {
            &data
        })
        .unwrap();
    }
    zip.finish().unwrap();
    path
}
