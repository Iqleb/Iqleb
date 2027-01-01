use std::mem::size_of;
use std::rc::Rc;

use super::package::Package;
use super::reader::read_presentation;
use super::styles::Styles;
use super::tree::{parse_tree, TreeBudget};
use crate::document_security::{ProcessingLimits, SafetyError, WorkControl};
use crate::rich_content::{Run, RunDetail, SlideObject, TableCell};

const NAMESPACES: &str = "xmlns:office=\"urn:oasis:names:tc:opendocument:xmlns:office:1.0\" \
xmlns:style=\"urn:oasis:names:tc:opendocument:xmlns:style:1.0\" \
xmlns:text=\"urn:oasis:names:tc:opendocument:xmlns:text:1.0\" \
xmlns:draw=\"urn:oasis:names:tc:opendocument:xmlns:drawing:1.0\" \
xmlns:table=\"urn:oasis:names:tc:opendocument:xmlns:table:1.0\" \
xmlns:presentation=\"urn:oasis:names:tc:opendocument:xmlns:presentation:1.0\" \
xmlns:svg=\"urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0\"";

fn deck(fields: usize) -> String {
    let footer = "footer text ".repeat(20);
    let fields = "<presentation:footer/>".repeat(fields);
    format!(
        "<office:document {NAMESPACES}><office:body><office:presentation>\
<presentation:footer-decl presentation:name=\"f\">{footer}</presentation:footer-decl>\
<draw:page presentation:use-footer-name=\"f\"><draw:frame svg:width=\"9cm\" svg:height=\"9cm\"><draw:text-box>\
<text:p>{fields}</text:p></draw:text-box></draw:frame></draw:page>\
</office:presentation></office:body></office:document>"
    )
}

fn table_deck(rows: usize, columns: usize) -> String {
    let text = "cell text ".repeat(20);
    format!(
        "<office:document {NAMESPACES}><office:body><office:presentation>\
<draw:page><draw:frame svg:width=\"9cm\" svg:height=\"9cm\"><table:table>\
<table:table-row table:number-rows-repeated=\"{rows}\">\
<table:table-cell table:number-columns-repeated=\"{columns}\"><text:p>{text}</text:p></table:table-cell>\
</table:table-row></table:table></draw:frame></draw:page>\
</office:presentation></office:body></office:document>"
    )
}

fn held(bytes: String, limit: u64) -> Result<u64, SafetyError> {
    let control = WorkControl::default();
    let root = parse_tree(
        "deck",
        bytes.as_bytes(),
        &mut TreeBudget::default(),
        &control,
    )?;
    let mut package = Package::new(
        None,
        Default::default(),
        bytes.len() as u64,
        ProcessingLimits::default(),
        control,
    );
    package.hold_limit = limit;
    read_presentation(&mut package, &root, None, None, "deck")?;
    Ok(package.held)
}

#[test]
fn every_copy_of_a_declared_text_is_charged() {
    let small = held(deck(50), u64::MAX).unwrap();
    let large = held(deck(400), u64::MAX).unwrap();
    let each = (239 + size_of::<Run>() + size_of::<RunDetail>()) as u64;
    assert!(small >= 50 * each, "{small}");
    assert!(large >= 400 * each, "{large}");
    assert!(large <= 8 * small, "{small} then {large} bytes");
}

#[test]
fn every_repeat_of_a_table_cell_is_charged() {
    for (rows, columns) in [(1, 64), (64, 1), (8, 8)] {
        let needed = held(table_deck(rows, columns), u64::MAX).unwrap();
        let text = (rows * columns * 199) as u64;
        assert!(needed >= text, "{rows} by {columns}: {needed} bytes");
        let error = held(table_deck(rows, columns), text - 1).unwrap_err();
        assert_eq!(error.code().as_str(), "limit-exceeded");
    }
}

#[test]
fn text_past_the_memory_share_is_refused() {
    let needed = held(deck(50), u64::MAX).unwrap();
    assert_eq!(held(deck(50), needed).unwrap(), needed);
    let error = held(deck(50), needed - 1).unwrap_err();
    assert_eq!(error.code().as_str(), "limit-exceeded");
}

#[test]
fn a_style_name_is_shared_by_every_lookup() {
    let control = WorkControl::default();
    let name = "Family ".repeat(100);
    let bytes = format!(
        "<office:document {NAMESPACES}><office:styles>\
<style:style style:name=\"T\" style:family=\"text\">\
<style:text-properties style:font-name=\"{name}\"/></style:style>\
</office:styles></office:document>"
    );
    let root = parse_tree(
        "styles",
        bytes.as_bytes(),
        &mut TreeBudget::default(),
        &control,
    )
    .unwrap();
    let mut styles = Styles::default();
    styles.read(&root);
    let font = || styles.resolve("text", Some("T")).font.expect("a font");
    assert!(Rc::ptr_eq(&font(), &font()));
}

fn deck_of(object: &str, slides: usize) -> String {
    let objects = object.repeat(5);
    let pages = "<draw:page draw:master-page-name=\"m\"/>".repeat(slides);
    format!(
        "<office:document {NAMESPACES}><office:master-styles><style:master-page style:name=\"m\">{objects}\
</style:master-page></office:master-styles><office:body><office:presentation>{pages}\
</office:presentation></office:body></office:document>"
    )
}

#[test]
fn slide_objects_are_charged() {
    const LINE: &str = "<draw:polyline draw:name=\"line\" svg:x=\"0cm\" svg:y=\"0cm\" \
svg:width=\"9cm\" svg:height=\"9cm\" svg:viewBox=\"0 0 9 9\" draw:points=\"0,0 9,0 9,9 0,9\"/>";
    const TABLE: &str =
        "<draw:frame svg:width=\"9cm\" svg:height=\"9cm\"><table:table><table:table-row>\
<table:table-cell/><table:table-cell/></table:table-row></table:table></draw:frame>";
    let cells = 2 * size_of::<TableCell>();
    for (object, content) in [(LINE, 0), (TABLE, cells)] {
        let small = held(deck_of(object, 4), u64::MAX).unwrap();
        let large = held(deck_of(object, 32), u64::MAX).unwrap();
        let least = 4 * 5 * (size_of::<SlideObject>() + content);
        assert!(small >= least as u64, "{small}");
        assert_eq!(large, 8 * small);
        let refused = held(deck_of(object, 32), small).unwrap_err().to_string();
        assert!(refused.contains("slide content"), "{refused}");
    }
}
