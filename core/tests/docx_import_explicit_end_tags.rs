use super::docx_import_support::{
    anchor_hyperlink_parts, body_document, diagnostic_constructs, document_parts, fixture,
    list_body_parts, list_outputs, list_parts, numbered, paragraph_texts, styled, table_cell_texts,
    Parts, CONTENT_TYPES, FOOTER, HEADER, RELATIONSHIPS, WORD_CHARACTERS,
};
use iqleb_core::inspect;
use iqleb_core::rich_content::read_docx;

fn explicit_end_tags(xml: &str) -> String {
    let mut output = String::with_capacity(xml.len() + xml.len() / 8);
    let mut rest = xml;
    while let Some(start) = rest.find('<') {
        output.push_str(&rest[..start]);
        rest = &rest[start..];
        if rest.starts_with("<!--") || rest.starts_with("<![CDATA[") {
            let close = if rest.starts_with("<!--") {
                "-->"
            } else {
                "]]>"
            };
            let end = rest.find(close).map_or(rest.len(), |at| at + close.len());
            output.push_str(&rest[..end]);
            rest = &rest[end..];
            continue;
        }
        let mut quote = None;
        let mut end = rest.len();
        for (index, character) in rest.char_indices() {
            match (quote, character) {
                (None, '"' | '\'') => quote = Some(character),
                (Some(open), _) if open == character => quote = None,
                (None, '>') => {
                    end = index + 1;
                    break;
                }
                _ => {}
            }
        }
        let tag = &rest[..end];
        if tag.ends_with("/>") && !tag.starts_with("<?") && !tag.starts_with("<!") {
            let inner = tag[1..tag.len() - 2].trim_end();
            let name = inner.split_whitespace().next().unwrap_or("");
            output.push_str(&format!("<{inner}></{name}>"));
        } else {
            output.push_str(tag);
        }
        rest = &rest[end..];
    }
    output.push_str(rest);
    output
}

fn with_explicit_end_tags(parts: &Parts) -> Parts {
    Parts {
        content_types: explicit_end_tags(&parts.content_types),
        root_rels: explicit_end_tags(&parts.root_rels),
        document_rels: explicit_end_tags(&parts.document_rels),
        document: explicit_end_tags(&parts.document),
        header: explicit_end_tags(&parts.header),
        footer: explicit_end_tags(&parts.footer),
        with_image: parts.with_image,
        extra: parts
            .extra
            .iter()
            .map(|(name, xml)| (*name, explicit_end_tags(xml)))
            .collect(),
    }
}

fn assert_reads_alike(parts: &Parts) {
    let (_compact_temp, compact) = fixture(parts);
    let (_explicit_temp, explicit) = fixture(&with_explicit_end_tags(parts));
    let compact_report = read_docx(&compact).expect("self-closing DOCX imports");
    let explicit_report = read_docx(&explicit).expect("explicit end tag DOCX imports");
    assert_eq!(explicit_report.document, compact_report.document);
    assert_eq!(list_outputs(&explicit), list_outputs(&compact));
    let compact_inspection = inspect(&compact, None).expect("self-closing inspection");
    let explicit_inspection = inspect(&explicit, None).expect("explicit inspection");
    assert_eq!(explicit_inspection.document, compact_inspection.document);
}

#[test]
fn explicit_end_tags_of_the_helper_cover_attributes_and_quoted_angle_brackets() {
    assert_eq!(
        explicit_end_tags(r#"<a x="1"/><b y='>/>'/><c></c><!-- <d/> -->"#),
        r#"<a x="1"></a><b y='>/>'></b><c></c><!-- <d/> -->"#
    );
}

#[test]
fn explicit_end_tag_run_characters_read_like_the_self_closing_forms() {
    let rows = [
        ("tab", "<w:tab/>", "here"),
        ("line", "<w:br/>", "break"),
        ("carriage", "<w:cr/>", "return"),
        ("non", "<w:noBreakHyphen/>", "breaking"),
        ("alpha", r#"<w:sym w:font="Symbol" w:char="F061"/>"#, "done"),
        ("before", r#"<w:br w:type="page"/>"#, "after"),
    ];
    for (before, element, after) in rows {
        let run = format!("<w:r><w:t>{before}</w:t>{element}<w:t>{after}</w:t></w:r>");
        let table = format!("<w:tbl><w:tr><w:tc><w:p>{run}</w:p></w:tc></w:tr></w:tbl>");
        let parts = Parts {
            document: body_document(&format!("<w:p>{run}</w:p>{table}")),
            header: HEADER.replace("</w:hdr>", &format!("<w:p>{run}</w:p></w:hdr>")),
            footer: FOOTER.replace("</w:ftr>", &format!("<w:p>{run}</w:p></w:ftr>")),
            ..Parts::default()
        };
        assert_reads_alike(&parts);
        let (_temp, path) = fixture(&with_explicit_end_tags(&parts));
        let report = read_docx(&path).expect("explicit end tag DOCX imports");
        assert!(
            diagnostic_constructs(&report.document)
                .iter()
                .all(|construct| !["tab", "br", "cr", "noBreakHyphen"]
                    .iter()
                    .chain(&["sym"])
                    .any(|name| construct.starts_with(name))),
            "{element}"
        );
    }
}

#[test]
fn empty_container_elements_import_alike_in_both_spellings_without_false_omissions() {
    let text = "<w:r><w:t>Text</w:t></w:r>";
    let revision = r#"w:id="1" w:author="a""#;
    let cases: [(String, &[&str]); 14] = [
        (format!("<w:p/><w:p>{text}</w:p>"), &[]),
        (format!("<w:p><w:r/>{text}</w:p>"), &[]),
        (
            format!(r#"<w:p><w:hyperlink w:anchor="a"/>{text}</w:p>"#),
            &[],
        ),
        (
            format!(r#"<w:p><w:hyperlink xmlns:r="{RELATIONSHIPS}" r:id="rHttps"/>{text}</w:p>"#),
            &[],
        ),
        (
            format!("<w:p><w:ins {revision}/>{text}</w:p>"),
            &["tracked changes"],
        ),
        (
            format!(r#"<w:p><w:smartTag w:uri="u" w:element="e"/>{text}</w:p>"#),
            &[],
        ),
        (
            format!(r#"<w:p><w:fldSimple w:instr="PAGE"/>{text}</w:p>"#),
            &[],
        ),
        (
            format!("<w:sdt><w:sdtContent/></w:sdt><w:p>{text}</w:p>"),
            &[],
        ),
        (
            format!("<w:sdt><w:sdtContent><w:p/></w:sdtContent></w:sdt><w:p>{text}</w:p>"),
            &[],
        ),
        (
            format!("<w:ins {revision}><w:p/></w:ins><w:p>{text}</w:p>"),
            &["tracked changes"],
        ),
        (
            format!(
                "<w:tbl><w:tr><w:tc><w:p/></w:tc><w:tc><w:p>{text}</w:p></w:tc></w:tr></w:tbl>"
            ),
            &[],
        ),
        (
            "<w:tbl><w:tr><w:tc><w:sdt><w:sdtContent/></w:sdt><w:p/></w:tc></w:tr></w:tbl>"
                .to_owned(),
            &[],
        ),
        (
            "<w:tbl><w:tr><w:tc><w:p><w:r/></w:p><w:p/></w:tc></w:tr></w:tbl>".to_owned(),
            &[],
        ),
        (
            format!("<w:p><w:hyperlink w:anchor=\"a\"><w:r/></w:hyperlink>{text}</w:p>"),
            &[],
        ),
    ];
    for (body, expected) in cases {
        let parts = document_parts(&body_document(&body));
        assert_reads_alike(&parts);
        let (_temp, path) = fixture(&parts);
        let report = read_docx(&path).expect("DOCX imports");
        assert_eq!(diagnostic_constructs(&report.document), expected, "{body}");
    }
}

#[test]
fn an_alignment_tab_reads_like_a_tab_everywhere_a_run_can_appear() {
    let ptab = r#"<w:ptab w:relativeTo="margin" w:alignment="right" w:leader="none"/>"#;
    let run = format!("<w:r><w:t>Acme Corp</w:t>{ptab}<w:t>2019</w:t></w:r>");
    let link = format!("<w:hyperlink w:anchor=\"a\">{run}</w:hyperlink>");
    let deleted = format!("<w:del><w:r><w:t>x</w:t>{ptab}<w:t>y</w:t></w:r></w:del>");
    let paragraphs = format!(
        "<w:p>{run}</w:p><w:p>{link}</w:p><w:p><w:r><w:t>a</w:t></w:r>{deleted}</w:p><w:p><w:r>{ptab}{ptab}</w:r></w:p>\
         <w:tbl><w:tr><w:tc><w:p>{run}</w:p></w:tc></w:tr></w:tbl>"
    );
    let parts = Parts {
        document: body_document(&paragraphs).replace(
            "<w:sectPr/>",
            &format!(
                r#"<w:sectPr xmlns:r="{RELATIONSHIPS}"><w:headerReference w:type="default" r:id="rHeader"/><w:footerReference w:type="default" r:id="rFooter"/></w:sectPr>"#
            ),
        ),
        header: HEADER.replace("</w:hdr>", &format!("<w:p>{run}</w:p></w:hdr>")),
        footer: FOOTER.replace("</w:ftr>", &format!("<w:p>{run}</w:p></w:ftr>")),
        ..Parts::default()
    };
    assert_reads_alike(&parts);
    let (_temp, path) = fixture(&parts);
    let report = read_docx(&path).expect("alignment tab DOCX imports");
    assert_eq!(
        paragraph_texts(&report.document),
        ["Acme Corp\t2019", "Acme Corp\t2019", "a", "\t\t"]
    );
    assert_eq!(table_cell_texts(&report.document), [[["Acme Corp\t2019"]]]);
    let aligned_header_footer_runs = report
        .document
        .header_footers
        .iter()
        .flat_map(|part| &part.1.paragraphs)
        .flat_map(|paragraph| &paragraph.runs)
        .filter(|run| run.text == "Acme Corp\t2019")
        .count();
    assert_eq!(aligned_header_footer_runs, 2);
    assert!(!diagnostic_constructs(&report.document).contains(&"ptab"));
}

#[test]
fn every_fixture_reads_alike_with_explicit_end_tags() {
    for parts in [
        Parts::default(),
        document_parts(WORD_CHARACTERS),
        list_parts(),
        list_body_parts(&format!(
            "{}{}",
            numbered(1, 0, "first"),
            styled("Heading1", "styled")
        )),
        anchor_hyperlink_parts(),
    ] {
        assert_reads_alike(&parts);
    }
}

#[test]
fn whitespace_only_content_is_not_an_empty_element() {
    let compact = document_parts(&body_document(
        "<w:p><w:r><w:t>a</w:t><w:tab/><w:t>b</w:t></w:r></w:p>",
    ));
    let padded = document_parts(&body_document(
        "<w:p><w:r><w:t>a</w:t><w:tab> </w:tab><w:t>b</w:t></w:r></w:p>",
    ));
    let (_a, compact_path) = fixture(&compact);
    let (_b, padded_path) = fixture(&padded);
    let compact_texts = paragraph_texts(&read_docx(&compact_path).expect("imports").document);
    let padded_texts = paragraph_texts(&read_docx(&padded_path).expect("imports").document);
    assert_eq!(compact_texts, ["a\tb"]);
    assert_eq!(padded_texts, ["ab"]);
}

#[test]
fn explicit_end_tag_overrides_before_the_main_document_are_read() {
    let reordered = CONTENT_TYPES.replace(
        "<Override PartName=\"/word/document.xml\"",
        "<Override PartName=\"/word/styles.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml\"/><Override PartName=\"/word/document.xml\"",
    );
    assert_reads_alike(&Parts {
        content_types: reordered,
        ..Parts::default()
    });
}
