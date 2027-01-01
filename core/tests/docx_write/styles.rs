use super::support::*;
use iqleb_core::rich_content::{read_docx, write_docx};

#[test]
fn heading_styles_are_bold_sized_and_keep_with_next() {
    let styles = package_part_of(&styled_document(), "styles.docx", "word/styles.xml");
    let sizes = (1..=6)
        .map(|level| {
            let style = style_xml(&styles, &format!("Heading{level}"));
            assert!(style.contains("<w:keepNext/>"), "Heading{level}: {style}");
            assert!(style.contains("<w:b/>"), "Heading{level}: {style}");
            assert!(style.contains("<w:spacing "), "Heading{level}: {style}");
            assert!(style.contains(&format!("<w:outlineLvl w:val=\"{}\"/>", level - 1)));
            attribute_values(style, "w:sz", "w:val")[0]
        })
        .collect::<Vec<_>>();
    assert!(sizes.windows(2).all(|pair| pair[0] >= pair[1]), "{sizes:?}");
    assert!(sizes[0] > 22 && sizes[0] > sizes[3], "{sizes:?}");
}

#[test]
fn code_character_style_is_monospace_and_shaded() {
    let styles = package_part_of(&styled_document(), "code.docx", "word/styles.xml");
    let style = style_xml_named(&styles, "code");
    assert!(style.contains("w:ascii=\"Courier New\""), "{style}");
    assert!(style.contains("<w:shd "), "{style}");
}

#[test]
fn links_use_the_hyperlink_character_style() {
    let document = styled_document();
    let styles = package_part_of(&document, "links-styles.docx", "word/styles.xml");
    let style = style_xml(&styles, "Hyperlink");
    assert!(style.contains("<w:u w:val=\"single\"/>"), "{style}");
    assert!(style.contains("<w:color w:val=\"0563C1\"/>"), "{style}");
    let xml = package_part_of(&document, "links.docx", "word/document.xml");
    assert!(xml.contains("<w:hyperlink r:id=\"rId2\"><w:r><w:rPr><w:rStyle w:val=\"Hyperlink\"/></w:rPr><w:t>link</w:t>"));
}

#[test]
fn tables_have_borders_and_a_repeating_bold_header_row() {
    let document = styled_document();
    let styles = package_part_of(&document, "table-styles.docx", "word/styles.xml");
    let style = style_xml(&styles, "TableGrid");
    for edge in ["top", "left", "bottom", "right", "insideH", "insideV"] {
        assert!(
            style.contains(&format!("<w:{edge} w:val=\"single\"")),
            "{style}"
        );
    }
    assert!(style.contains("<w:tblStylePr w:type=\"firstRow\"><w:rPr><w:b/><w:bCs/></w:rPr>"));
    let xml = package_part_of(&document, "tables.docx", "word/document.xml");
    assert_eq!(xml.matches("<w:tblStyle w:val=\"TableGrid\"/>").count(), 2);
    assert_eq!(xml.matches("<w:tblLook ").count(), 2);
    assert_eq!(
        xml.matches("<w:tr><w:trPr><w:tblHeader/></w:trPr>").count(),
        2
    );
    assert_eq!(xml.matches("<w:tblHeader/>").count(), 2);
}

#[test]
fn visible_styles_do_not_change_what_the_reader_returns() {
    let directory = tempfile::tempdir().expect("test output directory");
    let output = output_path(&directory, "round-trip.docx");
    let document = styled_document();
    write_docx(&document, &output).expect("write fixture");
    let reopened = read_docx(&output).expect("reopen").document;
    assert_eq!(reopened.sections[0].blocks, document.sections[0].blocks);
}
