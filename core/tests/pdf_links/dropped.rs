use super::support::{document, line, links, pdf, rect_text, span, texts, uri_annotation, EXAMPLE};

const TEXT: &str = "Visit the site now";

fn imports_unlinked(annots: &[String], extras: &[String]) {
    let content = line(700, TEXT);
    let document = document(&pdf(&content, "", extras, annots));
    assert_eq!(links(&document), []);
    assert_eq!(texts(&document), [TEXT]);
}

#[test]
fn a_target_outside_the_inert_policy_is_dropped() {
    for uri in [
        "javascript:alert(1)",
        "file:///etc/passwd",
        "ftp://example.com/file",
        "https://user:secret@example.com/",
        "https:///missing-host",
        "//example.com/",
        "mailto:nobody",
        "relative/path",
        "https://example.com/a\\b",
    ] {
        imports_unlinked(&[uri_annotation(span(700, 10, 14), uri)], &[]);
    }
}

#[test]
fn go_to_and_other_actions_are_dropped() {
    let rect = rect_text(span(700, 10, 14));
    for annotation in [
        format!("<< /Type /Annot /Subtype /Link /Rect {rect} /A << /S /GoTo /D [3 0 R /Fit] >> >>"),
        format!("<< /Type /Annot /Subtype /Link /Rect {rect} /Dest [3 0 R /Fit] >>"),
        format!("<< /Type /Annot /Subtype /Link /Rect {rect} /A << /S /Named /N /NextPage >> >>"),
        format!("<< /Type /Annot /Subtype /Link /Rect {rect} /A << /URI (https://example.com/) >> >>"),
        format!("<< /Type /Annot /Subtype /Text /Rect {rect} /A << /S /URI /URI (https://example.com/) >> >>"),
        format!("<< /Type /Annot /Subtype /Link /Rect {rect} /F 2 /A << /S /URI /URI (https://example.com/) >> >>"),
    ] {
        imports_unlinked(&[annotation], &[]);
    }
}

#[test]
fn an_indirect_action_is_followed() {
    let rect = rect_text(span(700, 10, 14));
    let extras = ["<< /S /URI /URI (https://example.com/) >>".to_owned()];
    let annots = [format!(
        "<< /Type /Annot /Subtype /Link /Rect {rect} /A 6 0 R >>"
    )];

    let document = document(&pdf(&line(700, TEXT), "", &extras, &annots));

    assert_eq!(links(&document), [("site".to_owned(), EXAMPLE.to_owned())]);
}

#[test]
fn a_hostile_annotation_array_imports_without_links_or_refusal() {
    let rect = rect_text(span(700, 10, 14));
    let long = "a".repeat(5_000);
    let hostile = [
        format!("<< /Type /Annot /Subtype /Link /Rect [99999999999999999999 -99999999999999999999 99999999999999999999 99999999999999999999] /A << /S /URI /URI ({EXAMPLE}) >> >>"),
        format!("<< /Type /Annot /Subtype /Link /Rect [0 0] /A << /S /URI /URI ({EXAMPLE}) >> >>"),
        format!("<< /Type /Annot /Subtype /Link /Rect {rect} /A 7 0 R >>"),
        format!("<< /Type /Annot /Subtype /Link /Rect {rect} /A [ << /S /URI >> ] >>"),
        format!("<< /Type /Annot /Subtype /Link /Rect {rect} /A << /S /URI /URI (https://example.com/{long}) >> >>"),
        format!("<< /Type /Annot /Subtype /Link /Rect {rect} /A << /S /URI /URI 12 >> >>"),
        "<< /Type /Annot /Subtype /Link /A << /S /URI /URI (https://example.com/) >> >>".to_owned(),
        "null".to_owned(),
    ];
    let content = line(700, TEXT);
    let bytes = pdf(&content, "", &[], &hostile);

    let document = document(&bytes);

    assert_eq!(links(&document), []);
    assert_eq!(texts(&document), [TEXT]);
}
