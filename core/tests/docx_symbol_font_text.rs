use super::docx_import_support::{
    body_document, document_parts, fixture, list_parts_with_styles, paragraph_texts,
};
use iqleb_core::rich_content::{
    read_docx, DiagnosticAction, Document, DocumentBlock, FidelityImpact,
};

fn read(body: &str) -> Document {
    let (_temp, path) = fixture(&document_parts(&body_document(body)));
    read_docx(&path).expect("symbol text DOCX imports").document
}

fn dose(properties: &str, content: &str) -> String {
    format!(
        r#"<w:p><w:r><w:t xml:space="preserve">Dose 5 </w:t></w:r><w:r><w:rPr>{properties}</w:rPr>{content}</w:r><w:r><w:t>g</w:t></w:r></w:p>"#
    )
}

fn fonts(ascii: &str, high: &str) -> String {
    format!(r#"<w:rFonts w:ascii="{ascii}" w:hAnsi="{high}"/>"#)
}

fn notes(document: &Document) -> Vec<(&str, &str)> {
    document
        .diagnostics
        .iter()
        .map(|note| (note.construct.as_str(), note.message.as_str()))
        .collect()
}

#[test]
fn symbol_codes_in_symbol_font_text_read_as_the_characters_they_show() {
    for properties in [
        fonts("Symbol", "Symbol"),
        fonts("Arial", "symbol"),
        r#"<w:rFonts w:ascii="Symbol"/>"#.to_owned(),
    ] {
        let document = read(&dose(&properties, "<w:t>&#xF06D;</w:t>"));
        assert_eq!(paragraph_texts(&document), ["Dose 5 \u{3bc}g"]);
        assert!(document.diagnostics.is_empty());
        assert!(paragraph_runs_name_no_symbol_font(&document));
    }
    let every_code = (0xF020..=0xF0FE)
        .map(|code| format!("&#x{code:X};"))
        .collect::<String>();
    let document = read(&dose(
        &fonts("Symbol", "Symbol"),
        &format!("<w:t>{every_code}</w:t>"),
    ));
    let text = paragraph_texts(&document).concat();
    assert!(text.contains("\u{2264}") && text.contains("\u{3b1}\u{3b2}\u{3c7}"));
    assert!(!text
        .chars()
        .any(|character| ('\u{e000}'..='\u{f8ff}').contains(&character)));
}

fn paragraph_runs_name_no_symbol_font(document: &Document) -> bool {
    !format!("{document:?}")
        .to_lowercase()
        .contains("some(\"symbol\")")
}

#[test]
fn wingdings_codes_read_as_characters_and_unmapped_codes_are_named() {
    let document = read(&dose(
        &fonts("Wingdings", "Wingdings"),
        "<w:t>&#xF0FC;</w:t>",
    ));
    assert_eq!(paragraph_texts(&document), ["Dose 5 \u{2713}g"]);
    let document = read(&dose(
        &fonts("Symbol", "Symbol"),
        "<w:t>&#xF080;&#xF0FF;</w:t>",
    ));
    assert_eq!(paragraph_texts(&document), ["Dose 5 g"]);
    assert_eq!(
        notes(&document)
            .iter()
            .map(|(construct, _)| *construct)
            .collect::<Vec<_>>(),
        ["sym: Symbol F080", "sym: Symbol F0FF"]
    );
}

#[test]
fn plain_letters_in_symbol_font_text_are_kept_with_one_note_naming_them() {
    let symbol = fonts("Symbol", "Symbol");
    let body = [
        dose(&symbol, "<w:t>m</w:t>"),
        dose(&symbol, "<w:t>m 1</w:t>"),
        dose(&symbol, "<w:t>a</w:t>"),
    ]
    .concat();
    let document = read(&body);
    assert_eq!(
        paragraph_texts(&document),
        ["Dose 5 mg", "Dose 5 m 1g", "Dose 5 ag"]
    );
    assert_eq!(
        notes(&document),
        [(
            "text in the Symbol font",
            "Word may show these letters as other characters: a \u{2192} \u{3b1}, m \u{2192} \u{3bc}. The output keeps the letters stored in the file."
        )]
    );
    assert_eq!(document.diagnostics[0].action, DiagnosticAction::Normalized);
    assert_eq!(
        document.diagnostics[0].fidelity_impact,
        FidelityImpact::PartialContent
    );
}

#[test]
fn letters_above_ascii_follow_the_high_font_slot() {
    let document = read(&dose(
        &fonts("Arial", "Symbol"),
        "<w:t>\u{a5}\u{b0}\u{fe}m</w:t>",
    ));
    assert_eq!(paragraph_texts(&document), ["Dose 5 \u{a5}\u{b0}\u{fe}mg"]);
    assert_eq!(
        notes(&document),
        [(
            "text in the Symbol font",
            "Word may show these letters as other characters: \u{a5} \u{2192} \u{221e}, \u{fe} \u{2192} \u{23ad}. The output keeps the letters stored in the file."
        )]
    );
}

#[test]
fn symbol_text_in_a_header_and_a_link_is_read_and_noted_by_part() {
    let run = format!(
        "<w:r><w:rPr>{}</w:rPr><w:t>&#xF06D;m</w:t></w:r>",
        fonts("Symbol", "Symbol")
    );
    let mut parts = document_parts(&body_document(&format!(
        r#"<w:p><w:hyperlink w:anchor="top">{run}</w:hyperlink></w:p>"#
    )));
    parts.document = parts.document.replace(
        "<w:sectPr/>",
        r#"<w:sectPr xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><w:headerReference w:type="default" r:id="rHeader"/></w:sectPr>"#,
    );
    parts.header = format!(
        r#"<w:hdr xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:p>{run}</w:p></w:hdr>"#
    );
    let (_temp, path) = fixture(&parts);
    let document = read_docx(&path).expect("symbol text DOCX imports").document;
    assert_eq!(paragraph_texts(&document), ["\u{3bc}m"]);
    assert!(format!("{:?}", document.header_footers).contains("\u{3bc}m"));
    assert_eq!(
        document
            .diagnostics
            .iter()
            .filter(|note| note.construct == "text in the Symbol font")
            .filter_map(|note| note.location.package_part.as_deref())
            .collect::<Vec<_>>(),
        ["word/document.xml", "word/header1.xml"]
    );
}

#[test]
fn text_that_word_shows_unchanged_or_hides_gets_no_symbol_note() {
    let symbol = fonts("Symbol", "Symbol");
    for (properties, content, text) in [
        (symbol.clone(), "1 + 2", "Dose 5 1 + 2g"),
        (fonts("Arial", "Symbol"), "m", "Dose 5 mg"),
        (fonts("Arial", "Arial"), "m", "Dose 5 mg"),
        (r#"<w:rFonts w:cs="Symbol"/>"#.to_owned(), "m", "Dose 5 mg"),
        (
            r#"<w:rFonts w:ascii="Symbol" w:asciiTheme="minorHAnsi"/>"#.to_owned(),
            "m",
            "Dose 5 mg",
        ),
        (fonts("Arial", "Arial"), "\u{f06d}", "Dose 5 \u{f06d}g"),
    ] {
        let document = read(&dose(&properties, &format!("<w:t>{content}</w:t>")));
        assert_eq!(paragraph_texts(&document), [text]);
        assert!(document.diagnostics.is_empty(), "{properties} {content}");
    }
    let document = read(&dose(
        &format!("{symbol}<w:vanish/>"),
        "<w:t>m&#xF080;</w:t>",
    ));
    assert_eq!(paragraph_texts(&document), ["Dose 5 g"]);
    assert_eq!(notes(&document).len(), 1);
    assert_eq!(notes(&document)[0].0, "hidden text");
}

#[test]
fn a_document_full_of_different_symbol_words_is_not_refused_for_its_notes() {
    let symbol = fonts("Symbol", "Symbol");
    let body = (0..1_500)
        .map(|index| {
            let word = format!("{index:04}")
                .bytes()
                .map(|digit| char::from(digit - b'0' + b'a'))
                .collect::<String>();
            dose(&symbol, &format!("<w:t>{word}</w:t>"))
        })
        .collect::<String>();
    assert_eq!(read(&body).diagnostics.len(), 1);
}

fn read_styled(body: &str, styles: &str) -> Document {
    let styles = format!(
        r#"<w:styles xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">{styles}</w:styles>"#
    );
    let (_temp, path) = fixture(&list_parts_with_styles(body, styles));
    read_docx(&path).expect("styled DOCX imports").document
}

fn style(kind: &str, id: &str, properties: &str) -> String {
    format!(
        r#"<w:style w:type="{kind}" w:styleId="{id}"><w:name w:val="{id}"/>{properties}</w:style>"#
    )
}

fn symbol_run_properties() -> String {
    format!("<w:rPr>{}</w:rPr>", fonts("Symbol", "Symbol"))
}

fn styled_paragraph(paragraph: &str, run: &str, content: &str) -> String {
    format!(
        "<w:p><w:pPr>{paragraph}</w:pPr><w:r><w:rPr>{run}</w:rPr><w:t>{content}</w:t></w:r></w:p>"
    )
}

fn symbol_from_each_kind_of_style() -> Vec<(&'static str, String, &'static str, &'static str)> {
    let symbol = symbol_run_properties();
    let based_on = r#"<w:basedOn w:val="Base"/>"#;
    let defaults = format!("<w:docDefaults><w:rPrDefault>{symbol}</w:rPrDefault></w:docDefaults>");
    let default_paragraph = format!(
        r#"<w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/>{symbol}</w:style>"#
    );
    vec![
        (
            "character style",
            style("character", "Greek", &symbol),
            "",
            r#"<w:rStyle w:val="Greek"/>"#,
        ),
        (
            "inherited character style",
            style("character", "Base", &symbol) + &style("character", "Greek", based_on),
            "",
            r#"<w:rStyle w:val="Greek"/>"#,
        ),
        (
            "paragraph style",
            style("paragraph", "Greek", &symbol),
            r#"<w:pStyle w:val="Greek"/>"#,
            "",
        ),
        (
            "inherited paragraph style",
            style("paragraph", "Base", &symbol) + &style("paragraph", "Greek", based_on),
            r#"<w:pStyle w:val="Greek"/>"#,
            "",
        ),
        ("default paragraph style", default_paragraph, "", ""),
        ("document defaults", defaults, "", ""),
    ]
}

#[test]
fn a_symbol_font_from_a_style_reads_like_one_the_run_names() {
    for (source, styles, paragraph, run) in symbol_from_each_kind_of_style() {
        let body = styled_paragraph(paragraph, run, "5 &#xF06D;m");
        let document = read_styled(&body, &styles);
        assert_eq!(paragraph_texts(&document), ["5 \u{3bc}m"], "{source}");
        assert_eq!(
            notes(&document),
            [(
                "text in the Symbol font",
                "Word may show these letters as other characters: m \u{2192} \u{3bc}. The output keeps the letters stored in the file."
            )],
            "{source}"
        );
    }
}

#[test]
fn a_run_without_properties_and_a_link_take_the_symbol_font_of_the_paragraph() {
    let run = "<w:r><w:t>&#xF06D;</w:t></w:r>";
    let body = format!(
        r#"<w:p><w:pPr><w:pStyle w:val="Greek"/></w:pPr>{run}<w:hyperlink w:anchor="top">{run}</w:hyperlink></w:p>"#
    );
    let styles = style("paragraph", "Greek", &symbol_run_properties());
    let document = read_styled(&body, &styles);
    assert_eq!(paragraph_texts(&document), ["\u{3bc}\u{3bc}"]);
}

#[test]
fn a_nearer_font_overrides_the_symbol_font_of_a_style() {
    let arial = fonts("Arial", "Arial");
    let theme = r#"<w:rFonts w:asciiTheme="minorHAnsi" w:hAnsiTheme="minorHAnsi"/>"#;
    let plain = style("character", "Plain", &format!("<w:rPr>{arial}</w:rPr>"));
    let styles = style("paragraph", "Greek", &symbol_run_properties()) + &plain;
    for run in [arial.as_str(), theme, r#"<w:rStyle w:val="Plain"/>"#] {
        let body = styled_paragraph(r#"<w:pStyle w:val="Greek"/>"#, run, "&#xF06D;m");
        let document = read_styled(&body, &styles);
        assert_eq!(paragraph_texts(&document), ["\u{f06d}m"], "{run}");
        assert!(document.diagnostics.is_empty(), "{run}");
    }
}

#[test]
fn a_nearer_style_overrides_the_symbol_font_of_a_farther_one() {
    let symbol = symbol_run_properties();
    let defaults = format!("<w:docDefaults><w:rPrDefault>{symbol}</w:rPrDefault></w:docDefaults>");
    let base = style("paragraph", "Base", &symbol);
    let theme = r#"<w:rFonts w:asciiTheme="minorHAnsi" w:hAnsiTheme="minorHAnsi"/>"#;
    for font in [fonts("Arial", "Arial"), theme.to_owned()] {
        let child = format!(r#"<w:basedOn w:val="Base"/><w:rPr>{font}</w:rPr>"#);
        for farther in [&defaults, &base] {
            let styles = format!("{farther}{}", style("paragraph", "Plain", &child));
            let body = styled_paragraph(r#"<w:pStyle w:val="Plain"/>"#, "", "&#xF06D;m");
            let document = read_styled(&body, &styles);
            assert_eq!(paragraph_texts(&document), ["\u{f06d}m"], "{styles}");
            assert!(document.diagnostics.is_empty(), "{styles}");
        }
    }
}

#[test]
fn a_symbol_code_is_read_when_either_slot_still_names_the_symbol_font() {
    let styles = style("paragraph", "Greek", &symbol_run_properties());
    for run in [
        r#"<w:rFonts w:ascii="Arial"/>"#,
        r#"<w:rFonts w:hAnsi="Arial"/>"#,
    ] {
        let body = styled_paragraph(r#"<w:pStyle w:val="Greek"/>"#, run, "&#xF06D;");
        assert_eq!(paragraph_texts(&read_styled(&body, &styles)), ["\u{3bc}"]);
    }
}

#[test]
fn a_run_font_for_one_slot_leaves_the_other_slot_to_the_style() {
    let styles = style("paragraph", "Greek", &symbol_run_properties());
    for (run, noted) in [
        (r#"<w:rFonts w:ascii="Arial"/>"#, "\u{a5} \u{2192} \u{221e}"),
        (r#"<w:rFonts w:hAnsi="Arial"/>"#, "m \u{2192} \u{3bc}"),
    ] {
        let body = styled_paragraph(r#"<w:pStyle w:val="Greek"/>"#, run, "\u{a5}m");
        let document = read_styled(&body, &styles);
        assert_eq!(paragraph_texts(&document), ["\u{a5}m"]);
        assert_eq!(notes(&document).len(), 1);
        assert!(
            notes(&document)[0].1.contains(&format!(": {noted}. ")),
            "{run}"
        );
    }
}

#[test]
fn a_style_that_names_the_symbol_font_for_one_slot_applies_to_that_slot() {
    for (ascii, high, noted) in [
        ("Arial", "Symbol", "\u{a5} \u{2192} \u{221e}"),
        ("Symbol", "Arial", "m \u{2192} \u{3bc}"),
    ] {
        let properties = format!("<w:rPr>{}</w:rPr>", fonts(ascii, high));
        let styles = style("paragraph", "Greek", &properties);
        let body = styled_paragraph(r#"<w:pStyle w:val="Greek"/>"#, "", "\u{a5}m");
        let document = read_styled(&body, &styles);
        assert_eq!(notes(&document).len(), 1);
        assert!(notes(&document)[0].1.contains(&format!(": {noted}. ")));
    }
}

#[test]
fn a_bold_character_style_that_also_names_a_font_keeps_its_name() {
    let arial = fonts("Arial", "Arial");
    for (font, kept) in [("", None), (arial.as_str(), Some("Term"))] {
        let properties = format!("<w:rPr>{font}<w:b/></w:rPr>");
        let styles = style("character", "Term", &properties);
        let body = styled_paragraph("", r#"<w:rStyle w:val="Term"/>"#, "word");
        let document = read_styled(&body, &styles);
        let DocumentBlock::Paragraph(paragraph) = &document.sections[0].blocks[0] else {
            panic!("a paragraph");
        };
        let run = &paragraph.runs[0];
        assert_eq!((run.style.bold, run.style.name.as_deref()), (true, kept));
    }
}
