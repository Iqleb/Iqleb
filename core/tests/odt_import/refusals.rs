use super::support::*;
use iqleb_core::rich_content::{read_odt, OdtReadError};
use std::io::Write;

fn plain() -> Package {
    Package::body("", "<text:p>x</text:p>")
}

#[test]
fn an_encrypted_document_is_refused() {
    let mut package = plain();
    package.manifest = Some(manifest(
        "<manifest:file-entry manifest:full-path=\"content.xml\" manifest:media-type=\"text/xml\"><manifest:encryption-data manifest:checksum-type=\"SHA1/1K\" manifest:checksum=\"AA==\"><manifest:algorithm manifest:algorithm-name=\"http://www.w3.org/2001/04/xmlenc#aes256-cbc\" manifest:initialisation-vector=\"AA==\"/></manifest:encryption-data></manifest:file-entry>",
    ));
    let (code, message) = refusal(&package);
    assert_eq!(code, "encrypted");
    assert!(message.contains("password"), "{message}");
}

#[test]
fn macros_and_scripts_are_refused_and_never_run() {
    let package = plain().with_extra("Basic/Standard/Module1.xml", "<x/>");
    assert_eq!(refusal(&package).0, "active-content");
    let package = plain().with_extra("Scripts/python/run.py", "print(1)");
    assert_eq!(refusal(&package).0, "active-content");
}

#[test]
fn event_listeners_are_refused() {
    let package = Package::body(
        "",
        "<text:p><text:a xlink:href=\"#x\"><office:event-listeners><script:event-listener script:language=\"ooo:script\" script:event-name=\"dom:click\" xlink:href=\"vnd.sun.star.script:Standard.Module1.Run?language=Basic\"/></office:event-listeners>x</text:a></text:p>",
    );
    assert_eq!(refusal(&package).0, "active-content");
}

#[test]
fn another_opendocument_type_is_refused() {
    let mut package = plain();
    package.mimetype = "application/vnd.oasis.opendocument.spreadsheet".to_owned();
    let (code, message) = refusal(&package);
    assert_eq!(code, "unsupported-content");
    assert!(message.contains("spreadsheet"), "{message}");
}

#[test]
fn a_package_that_is_not_opendocument_is_refused() {
    let mut package = plain();
    package.mimetype = "text/plain".to_owned();
    assert_eq!(refusal(&package).0, "unsupported-content");
}

#[test]
fn external_entities_and_doctypes_are_refused() {
    let mut package = plain();
    package.content = package.content.replacen(
        "<office:document-content",
        "<!DOCTYPE office:document-content [<!ENTITY xxe SYSTEM \"file:///etc/passwd\">]>\n<office:document-content",
        1,
    ).replace("<text:p>x</text:p>", "<text:p>&xxe;</text:p>");
    let (code, message) = refusal(&package);
    assert_eq!(code, "unsupported-feature");
    assert!(message.contains("DOCTYPE"), "{message}");
}

#[test]
fn deep_nesting_is_refused_within_the_xml_limit() {
    let open = "<text:span>".repeat(64);
    let close = "</text:span>".repeat(64);
    let package = Package::body("", &format!("<text:p>{open}deep{close}</text:p>"));
    assert_eq!(refusal(&package).0, "limit-exceeded");
}

#[test]
fn a_compression_bomb_is_refused_before_it_is_expanded() {
    let dir = tempfile::TempDir::new().expect("tempdir");
    let path = dir.path().join("bomb.odt");
    let mut writer = zip::ZipWriter::new(std::fs::File::create(&path).expect("create"));
    writer
        .start_file(
            "mimetype",
            zip::write::SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Stored),
        )
        .expect("mimetype");
    writer
        .write_all(b"application/vnd.oasis.opendocument.text")
        .expect("write");
    writer
        .start_file("content.xml", zip::write::SimpleFileOptions::default())
        .expect("content");
    let chunk = vec![b' '; 1024 * 1024];
    for _ in 0..80 {
        writer.write_all(&chunk).expect("write chunk");
    }
    writer.finish().expect("finish");
    match read_odt(&path).expect_err("refused") {
        OdtReadError::Refused { code, .. } => assert_eq!(code, "limit-exceeded"),
        other => panic!("unexpected error {other}"),
    }
}

#[test]
fn unsafe_entry_names_and_nested_packages_are_refused() {
    let package = plain().with_extra("../escape.txt", "x");
    assert_eq!(refusal(&package).0, "unsafe-path");
    let package = plain().with_extra("Objects/inner.zip", "PK");
    assert_eq!(refusal(&package).0, "unsupported-feature");
}

#[test]
fn a_package_without_a_body_part_is_refused() {
    let dir = tempfile::TempDir::new().expect("tempdir");
    let path = dir.path().join("empty.odt");
    let mut writer = zip::ZipWriter::new(std::fs::File::create(&path).expect("create"));
    writer
        .start_file(
            "mimetype",
            zip::write::SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Stored),
        )
        .expect("mimetype");
    writer
        .write_all(b"application/vnd.oasis.opendocument.text")
        .expect("write");
    writer.finish().expect("finish");
    match read_odt(&path).expect_err("refused") {
        OdtReadError::Refused { code, message, .. } => {
            assert_eq!(code, "malformed");
            assert!(message.contains("content.xml"), "{message}");
        }
        other => panic!("unexpected error {other}"),
    }
}

#[test]
fn garbage_truncated_and_empty_files_are_refused() {
    let dir = tempfile::TempDir::new().expect("tempdir");
    let bytes = plain().bytes();
    for (name, content) in [
        (
            "garbage.odt",
            vec![
                0u8, 159, 146, 150, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18,
                19, 20, 21, 22, 23,
            ],
        ),
        ("truncated.odt", bytes[..bytes.len() - 30].to_vec()),
        ("empty.odt", Vec::new()),
    ] {
        let path = dir.path().join(name);
        std::fs::write(&path, content).expect("write");
        match read_odt(&path).expect_err("refused") {
            OdtReadError::Refused { code, .. } => assert_eq!(code, "malformed", "{name}"),
            other => panic!("unexpected error {other}"),
        }
    }
}

#[test]
fn a_missing_file_is_an_io_error() {
    let dir = tempfile::TempDir::new().expect("tempdir");
    assert!(matches!(
        read_odt(&dir.path().join("absent.odt")),
        Err(OdtReadError::Io { .. })
    ));
}

#[test]
fn an_algorithm_element_alone_marks_the_document_as_encrypted() {
    let mut package = plain();
    package.manifest = Some(manifest(
        "<manifest:file-entry manifest:full-path=\"content.xml\" manifest:media-type=\"text/xml\"><manifest:algorithm manifest:algorithm-name=\"http://www.w3.org/2001/04/xmlenc#aes256-cbc\"/></manifest:file-entry>",
    ));
    assert_eq!(refusal(&package).0, "encrypted");
}
