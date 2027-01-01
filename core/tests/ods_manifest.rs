use crate::common::options::options_for;
use crate::common::packages::zip_part as part;
use crate::common::write_file;
use iqleb_core::{convert, OutputFormat};

const MEDIA: &str = "application/vnd.oasis.opendocument.spreadsheet";

fn written(name: &str) -> (tempfile::TempDir, std::path::PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "s.csv", "a,b\n1,2\n");
    let output = dir.path().join(name);
    let options = options_for(OutputFormat::Ods);
    convert(&input, &output, &options, |_| {}).unwrap();
    (dir, output)
}

fn start_tag<'a>(xml: &'a str, tag: &str) -> &'a str {
    let from = xml.find(&format!("<{tag} ")).unwrap();
    &xml[from..from + xml[from..].find('>').unwrap()]
}

#[test]
fn the_manifest_root_and_package_entry_carry_the_manifest_version() {
    let (_dir, ods) = written("out.ods");
    let manifest = part(&ods, "META-INF/manifest.xml");
    let root = start_tag(&manifest, "manifest:manifest");
    assert!(root.contains(" manifest:version=\"1.3\""), "{root}");
    assert!(!root.contains("office:version"), "{root}");
    let entry = start_tag(&manifest, "manifest:file-entry manifest:full-path=\"/\"");
    assert!(entry.contains(" manifest:version=\"1.3\""), "{entry}");
    assert!(
        entry.contains(&format!(" manifest:media-type=\"{MEDIA}\"")),
        "{entry}"
    );
    assert_eq!(manifest.matches("manifest:version").count(), 2);
}

#[test]
fn the_other_parts_keep_their_office_version() {
    let (_dir, ods) = written("out.ods");
    for name in ["content.xml", "styles.xml", "meta.xml"] {
        let xml = part(&ods, name);
        assert!(xml.contains(" office:version=\"1.3\""), "{name}");
        assert!(!xml.contains("manifest:version"), "{name}");
    }
}
