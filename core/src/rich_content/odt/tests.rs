use std::fs::File;

use super::body::{Converter, Mode};
use super::omission::Counts;
use super::package::Package;
use super::read_odt_with_control;
use super::styles::Styles;
use crate::document_security::{CancellationToken, ProcessingLimits, SafetyError, WorkControl};
use crate::rich_content::{Paragraph, Run};

const NAMESPACES: &str = "xmlns:office=\"urn:oasis:names:tc:opendocument:xmlns:office:1.0\" \
xmlns:style=\"urn:oasis:names:tc:opendocument:xmlns:style:1.0\" \
xmlns:fo=\"urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0\" \
xmlns:text=\"urn:oasis:names:tc:opendocument:xmlns:text:1.0\" \
xmlns:xlink=\"http://www.w3.org/1999/xlink\"";

fn held(body: &str, limit: u64) -> Result<u64, SafetyError> {
    let name = "Named".repeat(20);
    let xml = format!(
        "<office:document-content {NAMESPACES}><office:styles>\
<style:style style:name=\"{name}\" style:family=\"paragraph\"/></office:styles><office:automatic-styles>\
<style:style style:name=\"font\" style:family=\"text\"><style:text-properties fo:font-family=\"{name}\"/></style:style>\
<style:style style:name=\"bold\" style:family=\"text\"><style:text-properties fo:font-weight=\"bold\"/></style:style>\
</office:automatic-styles><office:body><office:text>{}</office:text></office:body></office:document-content>",
        body.replace("NAMED", &name)
    );
    let dir = tempfile::TempDir::new().expect("tempdir");
    let path = dir.path().join("document.odt");
    zip::ZipWriter::new(File::create(&path).expect("create"))
        .finish()
        .expect("finish");
    let archive = zip::ZipArchive::new(File::open(&path).expect("open")).expect("archive");
    let control = WorkControl::without_deadline(CancellationToken::new());
    let mut package = Package::new(
        archive,
        Default::default(),
        xml.len() as u64,
        ProcessingLimits::default(),
        control.clone(),
    );
    package.hold_limit = limit;
    let mut styles = Styles::default();
    styles.read(xml.as_bytes(), true, true, &control)?;
    Converter::run(
        xml.as_bytes(),
        Mode::Body,
        &styles,
        &mut package,
        &mut Counts::default(),
        &control,
    )?;
    Ok(package.held)
}

fn is_charged_in_step(build: impl Fn(usize) -> String, each: usize) {
    let small = held(&build(50), u64::MAX).expect("read");
    let large = held(&build(400), u64::MAX).expect("read");
    assert!(small >= (50 * each) as u64, "{small}");
    assert!(large <= 8 * small, "{small} then {large}");
    let refused = held(&build(400), small).expect_err("over the limit");
    assert!(refused.to_string().contains("document text"), "{refused}");
}

#[test]
fn a_link_is_charged() {
    let target = "target".repeat(50);
    let build = |pieces: usize| {
        let pieces = "<text:span text:style-name=\"bold\">b</text:span>p".repeat(pieces);
        format!("<text:p><text:a xlink:href=\"https://example.org/{target}\">{pieces}</text:a></text:p>")
    };
    is_charged_in_step(build, 2 * (size_of::<Run>() + target.len()));
}

#[test]
fn a_font_is_charged() {
    let build = |runs: usize| {
        let runs = "<text:span text:style-name=\"font\">f</text:span>p".repeat(runs);
        format!("<text:p>{runs}</text:p>")
    };
    is_charged_in_step(build, 2 * size_of::<Run>() + 100);
}

#[test]
fn a_paragraph_is_charged() {
    let build = |paragraphs: usize| "<text:p text:style-name=\"NAMED\"/>".repeat(paragraphs);
    is_charged_in_step(build, size_of::<Paragraph>() + 100);
}

#[test]
fn a_cancelled_read_stops_before_parsing() {
    let token = CancellationToken::new();
    token.cancel();
    let control = WorkControl::without_deadline(token);
    let dir = tempfile::TempDir::new().expect("tempdir");
    let path = dir.path().join("document.odt");
    std::fs::write(&path, b"PK").expect("write");
    let error = read_odt_with_control(&path, &control).expect_err("a cancelled read must stop");
    assert_eq!(error.kind(), "cancelled");
}
