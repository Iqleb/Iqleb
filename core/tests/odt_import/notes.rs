use super::support::*;

#[test]
fn footnotes_are_written_after_the_body_and_reported() {
    let document = read_body(
        "<text:p>Claim<text:note text:note-class=\"footnote\"><text:note-citation>1</text:note-citation><text:note-body><text:p>The source</text:p></text:note-body></text:note> continues.</text:p><text:p>End</text:p>",
    );
    assert_eq!(
        paragraph_texts(&document),
        ["Claim continues.", "End", "The source"]
    );
    assert_eq!(diagnostic_constructs(&document), ["footnote"]);
}

#[test]
fn comments_are_dropped_and_reported() {
    let document = read_body(
        "<text:p>Text<office:annotation><dc:creator>A</dc:creator><text:p>Remark</text:p></office:annotation>more</text:p>",
    );
    assert_eq!(paragraph_texts(&document), ["Textmore"]);
    assert_eq!(diagnostic_constructs(&document), ["comment"]);
}

#[test]
fn tracked_changes_are_read_as_accepted_and_reported() {
    let document = read_body(
        "<text:tracked-changes><text:changed-region text:id=\"c1\"><text:deletion><text:p>Deleted text</text:p></text:deletion></text:changed-region></text:tracked-changes><text:p>Kept</text:p>",
    );
    assert_eq!(paragraph_texts(&document), ["Kept"]);
    assert_eq!(diagnostic_constructs(&document), ["tracked change"]);
}

#[test]
fn drawings_and_embedded_objects_are_dropped_and_reported() {
    let document = read_body(
        "<text:p>a<draw:custom-shape><text:p>shape text</text:p></draw:custom-shape><draw:frame><draw:object xlink:href=\"./Object 1\"/></draw:frame>b</text:p>",
    );
    assert_eq!(paragraph_texts(&document), ["ab"]);
    assert_eq!(
        diagnostic_constructs(&document),
        ["drawing or embedded object"]
    );
    assert!(document.diagnostics[0].message.starts_with("2 "));
}

#[test]
fn a_text_box_is_flattened_into_paragraphs_and_reported() {
    let document = read_body(
        "<text:p>before<draw:frame><draw:text-box><text:p>boxed</text:p></draw:text-box></draw:frame>after</text:p>",
    );
    assert_eq!(paragraph_texts(&document), ["before", "boxed", "after"]);
    assert_eq!(diagnostic_constructs(&document), ["text box"]);
}

#[test]
fn superscript_and_subscript_are_written_as_plain_text_and_reported() {
    let document = read_with(
        "<style:style style:name=\"Sup\" style:family=\"text\"><style:text-properties style:text-position=\"super 58%\"/></style:style>",
        "<text:p>x<text:span text:style-name=\"Sup\">2</text:span></text:p>",
    );
    assert_eq!(paragraph_texts(&document), ["x2"]);
    assert_eq!(diagnostic_constructs(&document), ["text formatting"]);
}

#[test]
fn form_controls_are_dropped_and_reported() {
    let document = read_body("<office:forms><form:form xmlns:form=\"urn:oasis:names:tc:opendocument:xmlns:form:1.0\"/></office:forms><text:p>x</text:p>");
    assert_eq!(paragraph_texts(&document), ["x"]);
    assert_eq!(diagnostic_constructs(&document), ["form control"]);
}

#[test]
fn headers_and_footers_of_the_first_page_style_are_read() {
    let mut package = Package::body("", "<text:p>Body</text:p>");
    package.styles = Some(styles(
        "",
        "<style:master-page style:name=\"Standard\"><style:header><text:p>Top</text:p></style:header><style:footer><text:p>Bottom</text:p></style:footer></style:master-page><style:master-page style:name=\"Other\"><style:header><text:p>Ignored</text:p></style:header></style:master-page>",
    ));
    let document = package.read().expect("read");
    let section = &document.sections[0];
    let header = &document.header_footers[section.headers.default.as_ref().expect("header")];
    let footer = &document.header_footers[section.footers.default.as_ref().expect("footer")];
    assert_eq!(text(&header.paragraphs[0]), "Top");
    assert_eq!(text(&footer.paragraphs[0]), "Bottom");
    assert_eq!(paragraph_texts(&document), ["Body"]);
}

#[test]
fn named_styles_from_styles_xml_apply_to_the_body() {
    let mut package = Package::body("", "<text:p text:style-name=\"Quote\">Said</text:p>");
    package.styles = Some(styles(
        "<style:style style:name=\"Quote\" style:family=\"paragraph\"><style:paragraph-properties fo:text-align=\"center\"/><style:text-properties fo:font-style=\"italic\"/></style:style>",
        "",
    ));
    let document = package.read().expect("read");
    let paragraph = paragraphs(&document)[0];
    assert_eq!(paragraph.style.name.as_deref(), Some("Quote"));
    assert!(paragraph.runs[0].style.italic);
}
