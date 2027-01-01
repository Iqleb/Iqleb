use std::path::Path;

use super::support::*;
use iqleb_core::rich_content::{read_odt, OdtReadError};

const NOT_XML: [u8; 6] = [0x8f, 0x03, 0xff, 0xd1, 0x00, 0x9c];

#[test]
fn a_file_libreoffice_saved_with_a_password_is_refused_as_encrypted() {
    let path =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/odt/libreoffice-encrypted.odt");
    let OdtReadError::Refused { code, message, .. } = read_odt(&path).expect_err("refused") else {
        panic!("the file was not refused");
    };
    assert_eq!(code, "encrypted");
    assert!(message.contains("remove the password"), "{message}");
}

#[test]
fn a_damaged_part_is_refused_as_damaged_unless_the_manifest_declares_encryption() {
    for (data, expected) in [("", "malformed"), ("<m:encryption-data/>", "encrypted")] {
        let mut package =
            Package::body("", "<text:p>x</text:p>").with_extra("settings.xml", NOT_XML);
        package.manifest = Some(format!(
            "<m:manifest xmlns:m=\"urn:oasis:names:tc:opendocument:xmlns:manifest:1.0\"><m:file-entry m:full-path=\"settings.xml\" m:media-type=\"text/xml\">{data}</m:file-entry></m:manifest>"
        ));
        assert_eq!(refusal(&package).0, expected, "{data}");
    }
}

#[test]
fn only_the_manifest_of_the_package_itself_declares_encryption() {
    let encrypted = "<m:manifest xmlns:m=\"urn:oasis:names:tc:opendocument:xmlns:manifest:1.0\"><m:file-entry m:full-path=\"content.xml\"><m:encryption-data/></m:file-entry></m:manifest>";
    let mut package = Package::body("", "<text:p>x</text:p>")
        .with_extra("Object/META-INF/manifest.xml", encrypted);
    package.manifest = None;
    assert!(package.read().is_ok());

    package.manifest = Some(encrypted.to_owned());
    assert_eq!(refusal(&package).0, "encrypted");
}

#[test]
fn a_utf_16_manifest_declares_encryption_too() {
    let manifest = "<m:manifest xmlns:m=\"urn:oasis:names:tc:opendocument:xmlns:manifest:1.0\"><m:file-entry m:full-path=\"settings.xml\"><m:encryption-data/></m:file-entry></m:manifest>";
    let bytes: Vec<u8> = std::iter::once(0xfeff)
        .chain(manifest.encode_utf16())
        .flat_map(u16::to_le_bytes)
        .collect();
    let mut package = Package::body("", "<text:p>x</text:p>")
        .with_extra("settings.xml", NOT_XML)
        .with_extra("META-INF/manifest.xml", bytes);
    package.manifest = None;
    assert_eq!(refusal(&package).0, "encrypted");
}
