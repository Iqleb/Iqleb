use super::support::*;

#[test]
fn the_package_follows_the_opendocument_layout() {
    let report = written(&document(vec![block("x")]));
    let mut package = Package::open(&report.bytes);
    assert_eq!(package.names[0], "mimetype");
    assert_eq!(package.method("mimetype"), zip::CompressionMethod::Stored);
    assert_eq!(
        package.text("mimetype"),
        "application/vnd.oasis.opendocument.text"
    );
    for part in [
        "content.xml",
        "styles.xml",
        "meta.xml",
        "META-INF/manifest.xml",
    ] {
        assert!(package.names.iter().any(|name| name == part), "{part}");
        let xml = package.text(part);
        assert!(xml.starts_with("<?xml"), "{part}");
    }
    let manifest = package.text("META-INF/manifest.xml");
    assert!(manifest.contains("manifest:full-path=\"content.xml\""));
    assert!(manifest.contains("application/vnd.oasis.opendocument.text"));
}

#[test]
fn the_package_holds_no_scripts_macros_or_external_references() {
    let report = written(&document(vec![block("x")]));
    let mut package = Package::open(&report.bytes);
    assert!(package
        .names
        .iter()
        .all(|name| !name.starts_with("Basic/") && !name.starts_with("Scripts/")));
    assert!(!package.text("content.xml").contains("script:"));
}

#[test]
fn the_same_document_writes_the_same_bytes() {
    let mut first = document(vec![block("same")]);
    first.metadata.title = Some("T".to_owned());
    assert_eq!(written(&first).bytes, written(&first).bytes);
}

#[test]
fn every_part_is_well_formed_xml() {
    let report = written(&document(vec![block("a < b & c")]));
    let mut package = Package::open(&report.bytes);
    for part in [
        "content.xml",
        "styles.xml",
        "meta.xml",
        "META-INF/manifest.xml",
    ] {
        let xml = package.text(part);
        let mut reader = quick_xml::Reader::from_str(&xml);
        loop {
            if matches!(
                reader.read_event().expect("well-formed XML"),
                quick_xml::events::Event::Eof
            ) {
                break;
            }
        }
    }
}
