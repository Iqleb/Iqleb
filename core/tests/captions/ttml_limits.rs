use iqleb_core::subtitle::{parse_ttml, CaptionError};

fn refused(source: &str) -> String {
    match parse_ttml(source).unwrap_err() {
        CaptionError::Xml { detail } => detail,
        other => panic!("expected an XML refusal, got {other:?}"),
    }
}

#[test]
fn a_doctype_is_refused_before_any_entity_is_read() {
    let source = "<?xml version=\"1.0\"?><!DOCTYPE tt [<!ENTITY a \"aaaa\"><!ENTITY b \"&a;&a;&a;&a;\">]><tt xmlns=\"http://www.w3.org/ns/ttml\"><body><div><p begin=\"1s\" end=\"2s\">&b;</p></div></body></tt>";
    assert!(refused(source).contains("DOCTYPE"));
}

#[test]
fn external_entities_are_refused() {
    let source =
        "<!DOCTYPE tt SYSTEM \"file:///etc/passwd\"><tt xmlns=\"http://www.w3.org/ns/ttml\"/>";
    assert!(refused(source).contains("DOCTYPE"));
}

#[test]
fn custom_entities_are_refused_without_a_doctype() {
    let source = "<tt xmlns=\"http://www.w3.org/ns/ttml\"><body><div><p begin=\"1s\" end=\"2s\">&xxe;</p></div></body></tt>";
    assert!(refused(source).contains("predefined"));
}

#[test]
fn deep_nesting_is_refused() {
    let depth = 200;
    let source = format!(
        "<tt xmlns=\"http://www.w3.org/ns/ttml\">{}{}</tt>",
        "<div>".repeat(depth),
        "</div>".repeat(depth)
    );
    assert!(refused(&source).contains("nested deeper"));
}

#[test]
fn malformed_xml_is_refused() {
    for source in [
        "<tt xmlns=\"http://www.w3.org/ns/ttml\"><body></tt>",
        "<tt xmlns=\"http://www.w3.org/ns/ttml\"><body><div><p begin=\"1s\" end=\"2s\">a</div></body></tt>",
        "<tt xmlns=\"http://www.w3.org/ns/ttml\" a=\"1\" a=\"2\"/>",
        "<tt",
    ] {
        assert!(parse_ttml(source).is_err(), "{source}");
    }
}

#[test]
fn too_many_attributes_are_refused() {
    let attributes: String = (0..300).map(|at| format!(" a{at}=\"1\"")).collect();
    let source = format!("<tt xmlns=\"http://www.w3.org/ns/ttml\"{attributes}/>");
    assert!(refused(&source).contains("attributes"));
}
