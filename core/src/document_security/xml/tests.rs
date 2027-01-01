use std::collections::BTreeSet;
use std::io::{BufReader, Cursor};

use super::budget::{RelationshipPolicy, XmlBudget, XmlReport};
use super::relationships::{
    TRANSITIONAL_ATTACHED_TEMPLATE_RELATIONSHIP, TRANSITIONAL_HYPERLINK_RELATIONSHIP,
};
use super::*;
use crate::document_security::{CancellationToken, WorkControl};

fn validate(
    part: &str,
    source: &str,
    entries: &[&str],
    limits: XmlLimits,
) -> Result<XmlReport, SafetyError> {
    let known_entries = entries.iter().map(|entry| (*entry).to_owned()).collect();
    let mut budget =
        XmlBudget::with_relationship_policy(known_entries, RelationshipPolicy::RefuseAllExternal);
    validate_xml(
        part,
        BufReader::new(Cursor::new(source.as_bytes())),
        &limits,
        &WorkControl::default(),
        &mut budget,
    )
}

fn validate_docx_relationships(source: &str) -> Result<XmlReport, SafetyError> {
    let known_entries = ["word/document.xml".to_owned()].into_iter().collect();
    let mut budget = XmlBudget::with_relationship_policy(
        known_entries,
        RelationshipPolicy::AllowInertHyperlinks,
    );
    validate_xml(
        "word/_rels/document.xml.rels",
        BufReader::new(Cursor::new(source.as_bytes())),
        &XmlLimits::default(),
        &WorkControl::default(),
        &mut budget,
    )
}

fn nested(depth: usize) -> String {
    let mut source = "<n>".repeat(depth);
    source.push_str(&"</n>".repeat(depth));
    source
}

#[test]
fn a_missing_or_unbalanced_root_is_refused_by_the_immediate_check() {
    for source in ["", "\u{0}\u{1}notxml", "<a>"] {
        let error = validate("customXml/item1.xml", source, &[], XmlLimits::default())
            .expect_err("rootless part must fail");
        assert!(
            error.to_string().contains("no balanced root element"),
            "{error}"
        );
    }
}

#[test]
fn element_depth_is_accepted_at_the_limit_and_refused_past_it() {
    let limits = XmlLimits {
        max_depth: 32,
        ..XmlLimits::default()
    };
    assert!(validate("word/document.xml", &nested(32), &[], limits).is_ok());
    assert_eq!(
        validate("word/document.xml", &nested(33), &[], limits)
            .expect_err("depth 33 must fail")
            .code(),
        SafetyCode::LimitExceeded
    );
}

fn utf16_part(text: &str) -> Vec<u8> {
    [0xFFu8, 0xFE]
        .into_iter()
        .chain(text.encode_utf16().flat_map(u16::to_le_bytes))
        .collect()
}

fn validate_bytes(bytes: Vec<u8>, limits: XmlLimits) -> Result<XmlReport, SafetyError> {
    validate_xml(
        "word/document.xml",
        BufReader::new(Cursor::new(bytes)),
        &limits,
        &WorkControl::default(),
        &mut XmlBudget::default(),
    )
}

#[test]
fn utf16_parts_count_their_decoded_size_against_the_part_limit() {
    let bytes = utf16_part(&format!("<r>{}</r>", "\u{4e00}".repeat(100)));
    let limits = |max_part_bytes| XmlLimits {
        max_part_bytes,
        ..XmlLimits::default()
    };
    assert!(bytes.len() < 250);
    assert_eq!(
        validate_bytes(bytes.clone(), limits(250))
            .expect_err("decoded part exceeds the limit")
            .code(),
        SafetyCode::LimitExceeded
    );
    assert_eq!(
        validate_bytes(bytes, limits(400))
            .expect("part within limit")
            .bytes(),
        307
    );
}

#[test]
fn malformed_utf16_parts_are_refused() {
    let mut odd = utf16_part("<r/>");
    odd.push(0x41);
    let mut surrogate = utf16_part("<r>");
    surrogate.extend([0x00, 0xD8]);
    surrogate.extend(utf16_part("</r>").split_off(2));
    let mut ends_in_high = utf16_part("<r/>");
    ends_in_high.extend([0x00, 0xD8]);
    for bytes in [
        odd,
        surrogate,
        ends_in_high,
        utf16_part("<r/>").split_off(2),
    ] {
        let error = validate_bytes(bytes, XmlLimits::default()).expect_err("refused");
        assert_eq!(error.code(), SafetyCode::Malformed);
    }
}

#[test]
fn event_attribute_and_text_boundaries_are_deterministic() {
    let limits = XmlLimits {
        max_events: 2,
        ..XmlLimits::default()
    };
    assert!(validate("word/document.xml", "<r></r>", &[], limits).is_ok());
    let limits = XmlLimits {
        max_events: 1,
        ..XmlLimits::default()
    };
    assert_eq!(
        validate("word/document.xml", "<r></r>", &[], limits)
            .expect_err("second event must fail")
            .code(),
        SafetyCode::LimitExceeded
    );

    let attributes = (0..128)
        .map(|index| format!(" a{index}=\"v\""))
        .collect::<String>();
    let limits = XmlLimits {
        max_attributes_per_element: 128,
        ..XmlLimits::default()
    };
    assert!(validate(
        "word/document.xml",
        &format!("<r{attributes}/>"),
        &[],
        limits
    )
    .is_ok());
    assert_eq!(
        validate(
            "word/document.xml",
            &format!("<r{attributes} overflow=\"v\"/>"),
            &[],
            limits,
        )
        .expect_err("129 attributes must fail")
        .code(),
        SafetyCode::LimitExceeded
    );

    let limits = XmlLimits {
        max_text_event_bytes: 3,
        max_text_bytes: 3,
        ..XmlLimits::default()
    };
    assert!(validate("word/document.xml", "<r>abc</r>", &[], limits).is_ok());
    assert_eq!(
        validate("word/document.xml", "<r>abcd</r>", &[], limits)
            .expect_err("text event over the limit must fail")
            .code(),
        SafetyCode::LimitExceeded
    );
}

#[test]
fn dtd_processing_instruction_and_custom_entities_are_refused() {
    for source in [
        "<!DOCTYPE r><r/>",
        "<?unsafe value?><r/>",
        "<r>&untrusted;</r>",
    ] {
        assert_eq!(
            validate("word/document.xml", source, &[], XmlLimits::default())
                .expect_err("unsafe XML construct must fail")
                .code(),
            SafetyCode::UnsupportedFeature
        );
    }
    let report = validate(
        "word/document.xml",
        "<r>&amp;&#x41;&quot;</r>",
        &[],
        XmlLimits::default(),
    )
    .expect("predefined and numeric references are safe");
    assert_eq!(report.text_bytes(), 3);
}

#[test]
fn relationships_are_internal_unique_and_present() {
    let entries = ["word/document.xml", "word/styles.xml"];
    let source = concat!(
        "<Relationships>",
        "<Relationship Id=\"rId1\" Type=\"urn:test\" Target=\"styles.xml\"/>",
        "</Relationships>"
    );
    let report = validate(
        "word/_rels/document.xml.rels",
        source,
        &entries,
        XmlLimits::default(),
    )
    .expect("existing internal target is safe");
    assert_eq!(report.relationships()[0].id(), "rId1");
    assert_eq!(report.relationships()[0].target(), "word/styles.xml");

    let duplicate = concat!(
        "<Relationships>",
        "<Relationship Id=\"rId1\" Type=\"urn:test\" Target=\"styles.xml\"/>",
        "<Relationship Id=\"rId1\" Type=\"urn:test\" Target=\"styles.xml\"/>",
        "</Relationships>"
    );
    assert_eq!(
        validate(
            "word/_rels/document.xml.rels",
            duplicate,
            &entries,
            XmlLimits::default(),
        )
        .expect_err("duplicate Id must fail")
        .code(),
        SafetyCode::Malformed
    );
}

#[test]
fn external_missing_and_escaping_relationship_targets_are_refused() {
    let entries = ["word/document.xml"];
    let cases = [
        (
            "<Relationships><Relationship Id=\"r\" Type=\"urn:test\" Target=\"https://example.invalid/\"/></Relationships>",
            SafetyCode::ExternalResource,
        ),
        (
            "<Relationships><Relationship Id=\"r\" Type=\"urn:test\" Target=\"document.xml\" TargetMode=\"External\"/></Relationships>",
            SafetyCode::ExternalResource,
        ),
        (
            "<Relationships><Relationship Id=\"r\" Type=\"urn:test\" Target=\"missing.xml\"/></Relationships>",
            SafetyCode::Malformed,
        ),
        (
            "<Relationships><Relationship Id=\"r\" Type=\"urn:test\" Target=\"../../escape.xml\"/></Relationships>",
            SafetyCode::UnsafePath,
        ),
    ];
    for (source, code) in cases {
        assert_eq!(
            validate(
                "word/_rels/document.xml.rels",
                source,
                &entries,
                XmlLimits::default(),
            )
            .expect_err("unsafe relationship target must fail")
            .code(),
            code
        );
    }
}

#[test]
fn docx_policy_preserves_permitted_inert_https_and_mailto_targets() {
    let hyperlink_type = TRANSITIONAL_HYPERLINK_RELATIONSHIP;
    let source = format!(
        "<Relationships>\
         <Relationship Id=\"https\" Type=\"{hyperlink_type}\" TargetMode=\"External\" Target=\"https://example.invalid/report?q=1#top\"/>\
         <Relationship Id=\"mail\" Type=\"{hyperlink_type}\" TargetMode=\"External\" Target=\"mailto:reader@example.invalid\"/>\
         </Relationships>"
    );

    let report = validate_docx_relationships(&source)
        .expect("safe external hyperlinks are retained as inert text");
    assert_eq!(report.relationships().len(), 2);
    assert_eq!(
        report.relationships()[0].target(),
        "https://example.invalid/report?q=1#top"
    );
    assert_eq!(
        report.relationships()[0].relationship_type(),
        hyperlink_type
    );
    assert!(report.relationships()[0].is_external_hyperlink());
    assert_eq!(
        report.relationships()[1].target(),
        "mailto:reader@example.invalid"
    );
    assert!(report.relationships()[1].is_external_hyperlink());
}

#[test]
fn docx_policy_refuses_a_non_hyperlink_external_relationship() {
    let source = "<Relationships><Relationship Id=\"r\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/image\" TargetMode=\"External\" Target=\"https://example.invalid/image.png\"/></Relationships>";
    assert_eq!(
        validate_docx_relationships(source)
            .expect_err("unsafe external relationship must be refused")
            .code(),
        SafetyCode::ExternalResource
    );
}

#[test]
fn docx_policy_drops_the_target_of_any_other_external_hyperlink() {
    let hyperlink_type = TRANSITIONAL_HYPERLINK_RELATIONSHIP;
    for target in [
        "https://user@example.invalid/",
        "mailto:reader@example.invalid?subject=x",
        "mailto:@example.invalid",
        "mailto:reader@",
        "tel:+15551234567",
        "javascript:alert(1)",
        "file:///tmp/secret",
        "FILE:///tmp/secret",
        "\\\\server\\share\\secret.docx",
        "//server/share/secret.docx",
        "C:/Users/reader/secret.docx",
        "secret.docx",
        "../secret.docx",
    ] {
        let source = format!(
            "<Relationships><Relationship Id=\"r\" Type=\"{hyperlink_type}\" TargetMode=\"External\" Target=\"{target}\"/></Relationships>"
        );
        let report = validate_docx_relationships(&source)
            .unwrap_or_else(|error| panic!("{target}: {error:?}"));
        assert_eq!(report.relationships().len(), 1, "{target}");
        assert_eq!(report.relationships()[0].target(), "", "{target}");
        assert!(
            report.relationships()[0].is_external_hyperlink(),
            "{target}"
        );
    }
}

#[test]
fn docx_policy_ignores_an_external_attached_template() {
    let source = format!(
        "<Relationships><Relationship Id=\"t\" Type=\"{TRANSITIONAL_ATTACHED_TEMPLATE_RELATIONSHIP}\" TargetMode=\"External\" Target=\"https://example.invalid/Report.dotm\"/></Relationships>"
    );
    let report = validate_docx_relationships(&source).expect("the template is never opened");
    assert!(report.relationships().is_empty());
}

#[test]
fn cancellation_is_checked_before_xml_is_consumed() {
    let cancellation = CancellationToken::new();
    cancellation.cancel();
    let mut budget = XmlBudget::default();
    let error = validate_xml(
        "word/document.xml",
        BufReader::new(Cursor::new(b"<r/>")),
        &XmlLimits::default(),
        &WorkControl::without_deadline(cancellation),
        &mut budget,
    )
    .expect_err("cancelled work must not parse XML");
    assert_eq!(error.code(), SafetyCode::Cancelled);
}

fn validate_xhtml(part: &str, source: &str) -> Result<XmlReport, SafetyError> {
    let mut budget = XmlBudget::xhtml(BTreeSet::new());
    validate_xml(
        part,
        BufReader::new(Cursor::new(source.as_bytes())),
        &XmlLimits::default(),
        &WorkControl::default(),
        &mut budget,
    )
}

#[test]
fn xhtml_dialect_accepts_public_doctypes_named_entities_and_processing_instructions() {
    let report = validate_xhtml(
        "OEBPS/c.xhtml",
        "<?xml version=\"1.0\"?><!DOCTYPE html PUBLIC \"-//W3C//DTD XHTML 1.1//EN\" \"http://www.w3.org/TR/xhtml11/DTD/xhtml11.dtd\"><?xml-stylesheet href=\"s.css\"?><html a=\"x&nbsp;y\">&nbsp;&mdash;&amp;&#x41;</html>",
    )
    .expect("ordinary XHTML is accepted");
    assert_eq!(report.text_bytes(), 2 + 3 + 1 + 1);
}

#[test]
fn xhtml_dialect_still_refuses_internal_subsets_and_unknown_entities() {
    for source in [
        "<!DOCTYPE html [<!ENTITY x \"y\">]><html>&x;</html>",
        "<!DOCTYPE html [<!ENTITY x SYSTEM \"file:///etc/passwd\">]><html/>",
        "<html>&notanentity;</html>",
    ] {
        assert_eq!(
            validate_xhtml("OEBPS/c.xhtml", source)
                .expect_err("unsafe XML construct must fail")
                .code(),
            SafetyCode::UnsupportedFeature,
            "{source}"
        );
    }
}

#[test]
fn the_ooxml_dialect_keeps_refusing_what_xhtml_allows() {
    for source in [
        "<!DOCTYPE html PUBLIC \"-//W3C//DTD XHTML 1.1//EN\" \"x.dtd\"><r/>",
        "<r>&nbsp;</r>",
    ] {
        assert_eq!(
            validate("word/document.xml", source, &[], XmlLimits::default())
                .expect_err("OOXML parts keep the strict rules")
                .code(),
            SafetyCode::UnsupportedFeature
        );
    }
}

#[test]
fn xhtml_entity_resolves_only_plain_html_names() {
    use super::xhtml_entity;
    assert_eq!(xhtml_entity("nbsp").as_deref(), Some("\u{a0}"));
    assert_eq!(xhtml_entity("eacute").as_deref(), Some("\u{e9}"));
    for name in [
        "",
        "1a",
        "a;b",
        "amp;x",
        "a&amp",
        "not an entity",
        "notanentity",
    ] {
        assert_eq!(xhtml_entity(name), None, "{name:?}");
    }
    assert_eq!(xhtml_entity(&"a".repeat(40)), None);
}
