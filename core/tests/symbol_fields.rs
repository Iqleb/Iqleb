use crate::common::reason_locales::assert_reasons;
use crate::docx_import_support::{body_document, document_parts, fixture, paragraph_texts};
use iqleb_core::rich_content::{read_docx, read_rtf_bytes, Document, DocumentBlock};
use std::collections::BTreeSet;

fn rtf_field(instruction: &str, tail: &str) -> Document {
    let rtf = format!(
        r"{{\rtf1\ansi\ansicpg1252\deff0{{\fonttbl{{\f0 Arial;}}{{\f1\fcharset2 Symbol;}}}}\f0 5 {{\field{{\*\fldinst {instruction}}}{tail}}} g\par}}"
    );
    read_rtf_bytes(rtf.as_bytes()).expect("RTF reads").document
}

fn rtf_text(instruction: &str, tail: &str) -> String {
    paragraph_texts(&rtf_field(instruction, tail)).concat()
}

fn constructs(document: &Document) -> Vec<&str> {
    document
        .diagnostics
        .iter()
        .map(|diagnostic| diagnostic.construct.as_str())
        .collect()
}

#[test]
fn an_rtf_symbol_field_without_a_stored_result_writes_its_character() {
    for tail in [r"{\fldrslt\f1}", "", r"{\fldrslt }"] {
        let document = rtf_field(r#"SYMBOL 109 \\f "Symbol""#, tail);
        assert_eq!(paragraph_texts(&document), ["5 \u{3bc} g"], "{tail}");
        assert!(document.diagnostics.is_empty(), "{tail}");
    }
}

#[test]
fn rtf_symbol_switches_select_the_character() {
    for (instruction, shown) in [
        (r#"symbol 0x6D \\f Symbol \\s 12 \\h"#, "\u{3bc}"),
        (r#"SYMBOL 61549 \\f"Symbol" \* MERGEFORMAT"#, "\u{3bc}"),
        (r#"SYMBOL 252 \\f "Wingdings""#, "\u{2713}"),
        (r#"SYMBOL 8364 \\u"#, "\u{20ac}"),
        (r#"SYMBOL 109 \\u \\f "Symbol""#, "m"),
        (r#"SYMBOL 169 \\a"#, "\u{a9}"),
        (r#"SYMBOL 128"#, "\u{20ac}"),
        (r#"SYMBOL 109 \\f "Arial""#, "m"),
        (r#"SYMBOL 8364"#, "\u{20ac}"),
        (r#"SYMBOL 8364 \\f "Symbol""#, "\u{20ac}"),
        (r#"SYMBOL \\s 12 109 \\f "Symbol""#, "\u{3bc}"),
        (r#"SYMBOL 127 \\j \\f "Wingdings""#, "\u{25af}"),
    ] {
        assert_eq!(
            rtf_text(instruction, ""),
            format!("5 {shown} g"),
            "{instruction}"
        );
    }
}

#[test]
fn an_rtf_ansi_symbol_code_follows_the_document_code_page() {
    let rtf = r#"{\rtf1\ansi\ansicpg1251 {\field{\*\fldinst SYMBOL 192}}\par}"#;
    let document = read_rtf_bytes(rtf.as_bytes()).expect("RTF reads").document;
    assert_eq!(paragraph_texts(&document), ["\u{410}"]);
}

#[test]
fn an_rtf_symbol_field_takes_the_formatting_of_its_instruction() {
    let document = rtf_field(r#"{\v SYMBOL 109 \\f "Symbol"}"#, "");
    assert_eq!(paragraph_texts(&document), ["5  g"]);
    assert_eq!(constructs(&document), ["hidden text"]);
}

#[test]
fn an_unmappable_rtf_symbol_field_is_named_in_a_warning() {
    for (instruction, construct) in [
        (r#"SYMBOL 250 \\f "Webdings""#, "sym: Webdings 250"),
        (r#"SYMBOL 127 \\f "Symbol""#, "sym: Symbol 127"),
        (r#"SYMBOL 57344 \\u"#, "sym:  57344"),
        (r#"SYMBOL m \\f "Symbol""#, "sym: Symbol m"),
        (r#"SYMBOL 9"#, "sym:  9"),
        (r#"SYMBOL 33088 \\j"#, "sym:  33088"),
        (r#"SYMBOL 128 \\j"#, "sym:  128"),
        (r#"SYMBOL"#, "sym:  "),
    ] {
        let document = rtf_field(instruction, "");
        assert_eq!(paragraph_texts(&document), ["5  g"], "{instruction}");
        assert_eq!(constructs(&document), [construct], "{instruction}");
        assert_reasons(&document.diagnostics, &mut BTreeSet::new());
    }
}

#[test]
fn an_rtf_ansi_symbol_code_in_a_utf_8_document_is_windows_1252() {
    let rtf = br"{\rtf1\ansi\ansicpg65001 {\field{\*\fldinst SYMBOL 169}}\par}";
    let document = read_rtf_bytes(rtf).expect("RTF reads").document;
    assert_eq!(paragraph_texts(&document), ["\u{a9}"]);
}

#[test]
fn an_unmappable_rtf_symbol_field_that_is_not_shown_is_not_named() {
    for (formatting, construct) in [("v", "hidden text"), ("deleted", "tracked changes")] {
        let instruction = format!(r#"{{\{formatting} SYMBOL 250 \\f "Webdings"}}"#);
        let document = rtf_field(&instruction, "");
        assert_eq!(constructs(&document), [construct], "{formatting}");
    }
}

#[test]
fn an_rtf_symbol_field_inside_another_field_instruction_is_not_named() {
    let rtf = br#"{\rtf1 {\field{\*\fldinst IF {\field{\*\fldinst SYMBOL 250 \\f "Webdings"}}}{\fldrslt y}}\par}"#;
    let document = read_rtf_bytes(rtf).expect("RTF reads").document;
    assert_eq!(paragraph_texts(&document), ["y"]);
    assert_eq!(constructs(&document), ["field"]);
}

#[test]
fn many_distinct_unmappable_rtf_symbol_fields_are_bounded() {
    let fields = (0..40)
        .map(|code| format!(r#"{{\field{{\*\fldinst SYMBOL {code} \\f "Webdings"}}}}"#))
        .collect::<String>();
    let rtf = format!(r"{{\rtf1\ansi {fields}x\par}}");
    let document = read_rtf_bytes(rtf.as_bytes()).expect("RTF reads").document;
    assert_eq!(paragraph_texts(&document), ["x"]);
    assert_eq!(document.diagnostics.len(), 33);
    assert_eq!(document.diagnostics[0].construct, "symbol");
}

#[test]
fn an_rtf_symbol_field_keeps_a_stored_result() {
    let document = rtf_field(r#"SYMBOL 109 \\f "Symbol""#, r"{\fldrslt\f1 a}");
    assert_eq!(paragraph_texts(&document), ["5 \u{3b1} g"]);
    assert_eq!(constructs(&document), ["field", "text formatting"]);
}

fn field_char(kind: &str) -> String {
    format!(r#"<w:r><w:fldChar w:fldCharType="{kind}"/></w:r>"#)
}

fn field_instruction(text: &str) -> String {
    format!(r#"<w:r><w:instrText xml:space="preserve">{text}</w:instrText></w:r>"#)
}

fn text_run(text: &str) -> String {
    format!(r#"<w:r><w:t xml:space="preserve">{text}</w:t></w:r>"#)
}

fn docx(field: &str) -> Document {
    let body = format!("<w:p>{}{field}{}</w:p>", text_run("5 "), text_run(" g"));
    let (_temp, path) = fixture(&document_parts(&body_document(&body)));
    read_docx(&path).expect("DOCX reads").document
}

fn complex(instruction: &str, middle: &str) -> String {
    field_char("begin") + &field_instruction(instruction) + middle + &field_char("end")
}

fn simple(instruction: &str, content: &str) -> String {
    let instruction = instruction.replace('"', "&quot;");
    format!(r#"<w:fldSimple w:instr=" {instruction} ">{content}</w:fldSimple>"#)
}

const MU: &str = r#"SYMBOL 109 \f "Symbol""#;

#[test]
fn a_docx_symbol_field_without_a_stored_result_writes_its_character() {
    let empty_simple = simple(MU, "").replace("></w:fldSimple>", "/>");
    let split = field_char("begin")
        + &field_instruction("SYM")
        + &field_instruction("BOL 109 \\f Symbol")
        + &field_char("end");
    let one_run = r#"<w:r><w:fldChar w:fldCharType="begin"/><w:instrText>SYMBOL 109 \f Symbol</w:instrText><w:fldChar w:fldCharType="separate"/><w:fldChar w:fldCharType="end"/></w:r>"#;
    let begin_with_data = complex(MU, "").replacen(
        r#"w:fldCharType="begin"/>"#,
        r#"w:fldCharType="begin"><w:ffData/></w:fldChar>"#,
        1,
    );
    for field in [
        complex(MU, ""),
        complex(MU, &field_char("separate")),
        complex(MU, &(field_char("separate") + &text_run(""))),
        split,
        one_run.to_owned(),
        empty_simple.clone(),
        simple(MU, ""),
        simple(MU, "<w:r/>"),
        format!(r#"<w:hyperlink w:anchor="a">{empty_simple}</w:hyperlink>"#),
        format!(
            r#"<w:hyperlink w:anchor="a">{}</w:hyperlink>"#,
            simple(MU, "")
        ),
        format!(
            r#"<w:hyperlink w:anchor="a">{}</w:hyperlink>"#,
            simple(MU, "<w:r/>")
        ),
        begin_with_data,
    ] {
        assert_eq!(paragraph_texts(&docx(&field)), ["5 \u{3bc} g"], "{field}");
    }
}

#[test]
fn a_docx_symbol_field_keeps_a_stored_result() {
    let sym = r#"<w:r><w:sym w:font="Symbol" w:char="F061"/></w:r>"#;
    for (result, shown) in [(text_run("x"), "x"), (sym.to_owned(), "\u{3b1}")] {
        for field in [
            complex(MU, &(field_char("separate") + &result)),
            simple(MU, &result),
        ] {
            assert_eq!(
                paragraph_texts(&docx(&field)),
                [format!("5 {shown} g")],
                "{field}"
            );
        }
    }
}

#[test]
fn a_docx_symbol_field_inside_another_field_instruction_is_not_written() {
    for inner in [complex(MU, ""), simple(MU, "")] {
        let field = complex(" IF ", &(inner + &field_char("separate") + &text_run("y")));
        assert_eq!(paragraph_texts(&docx(&field)), ["5 y g"], "{field}");
    }
}

#[test]
fn a_docx_symbol_field_that_is_a_result_counts_for_the_outer_field() {
    let inner = complex(MU, "");
    let field = complex("SYMBOL 97", &(field_char("separate") + &inner));
    assert_eq!(paragraph_texts(&docx(&field)), ["5 \u{3bc} g"]);
}

#[test]
fn a_hidden_docx_symbol_field_is_not_written() {
    let end = r#"<w:r><w:rPr><w:vanish/></w:rPr><w:fldChar w:fldCharType="end"/></w:r>"#;
    let field = field_char("begin") + &field_instruction(MU) + end;
    assert_eq!(paragraph_texts(&docx(&field)), ["5  g"]);
}

#[test]
fn an_unmappable_docx_symbol_field_is_named_in_a_warning() {
    let instruction = r#"SYMBOL 250 \f "Webdings""#;
    for field in [complex(instruction, ""), simple(instruction, "")] {
        let document = docx(&field);
        assert_eq!(paragraph_texts(&document), ["5  g"]);
        assert!(
            constructs(&document).contains(&"sym: Webdings 250"),
            "{:?}",
            constructs(&document)
        );
    }
}

#[test]
fn an_empty_docx_symbol_field_keeps_the_link_of_the_field_around_it() {
    let inner = simple(MU, "<w:r/>");
    let field = simple(
        r#"HYPERLINK "https://example.com/""#,
        &(inner + &text_run("z")),
    );
    let document = docx(&field);
    assert_eq!(paragraph_texts(&document), ["5 \u{3bc}z g"]);
    let linked = document.sections[0]
        .blocks
        .iter()
        .filter_map(|block| match block {
            DocumentBlock::Paragraph(paragraph) => Some(paragraph),
            _ => None,
        })
        .flat_map(|paragraph| &paragraph.runs)
        .filter(|run| run.link.is_some())
        .map(|run| run.text.as_str())
        .collect::<String>();
    assert_eq!(linked, "\u{3bc}z");
}

#[test]
fn a_docx_symbol_field_keeps_a_stored_tab() {
    let field = simple(MU, "<w:r><w:tab/></w:r>");
    assert_eq!(paragraph_texts(&docx(&field)), ["5 \t g"]);
}

#[test]
fn a_docx_symbol_field_is_read_to_the_field_depth_limit() {
    let outer = field_char("begin") + &field_instruction(" QUOTE ") + &field_char("separate");
    for (depth, shown) in [(63, "5 \u{3bc} g"), (64, "5  g")] {
        let field = outer.repeat(depth) + &complex(MU, "") + &field_char("end").repeat(depth);
        assert_eq!(paragraph_texts(&docx(&field)), [shown], "{depth}");
    }
}

#[test]
fn a_docx_symbol_instruction_is_read_to_its_length_limit() {
    for (length, shown) in [(4_095, "5 a g"), (4_096, "5  g")] {
        let head = format!("{:<length$}", "SYMBOL");
        let field = field_char("begin")
            + &field_instruction(&head)
            + &field_instruction("97")
            + &field_char("end");
        assert_eq!(paragraph_texts(&docx(&field)), [shown], "{length}");
    }
}

#[test]
fn a_docx_symbol_field_left_open_at_the_end_of_a_paragraph_is_dropped() {
    let body = format!(
        "<w:p>{}{}</w:p><w:p>{}{}</w:p>",
        field_char("begin"),
        field_instruction(MU),
        field_char("end"),
        text_run("z")
    );
    let (_temp, path) = fixture(&document_parts(&body_document(&body)));
    let document = read_docx(&path).expect("DOCX reads").document;
    assert_eq!(paragraph_texts(&document).concat(), "z");
}

#[test]
fn a_docx_symbol_field_that_is_never_closed_refuses_the_document() {
    let document = r#"<?xml version="1.0"?><w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body><w:p><w:fldSimple w:instr="SYMBOL 109">"#;
    let (_temp, path) = fixture(&document_parts(document));
    assert!(read_docx(&path).is_err());
}

fn stored(result: &str) -> Document {
    docx(&complex(r"SYMBOL 169", &(field_char("separate") + result)))
}

fn text_of(document: &Document) -> String {
    paragraph_texts(document).concat()
}

#[test]
fn a_docx_stored_result_of_any_kind_is_not_written_twice() {
    for result in [
        "<w:r><w:tab/></w:r>",
        "<w:r><w:ptab/></w:r>",
        "<w:r><w:br/></w:r>",
        "<w:r><w:cr/></w:r>",
        "<w:r><w:noBreakHyphen/></w:r>",
        r#"<w:r><w:footnoteReference w:id="1"/></w:r>"#,
        r#"<w:r><w:endnoteReference w:id="1"/></w:r>"#,
        "<w:r><w:object></w:object></w:r>",
        "<w:r><w:pict><w:x/></w:pict></w:r>",
        "<w:r><w:drawing><w:x/></w:drawing></w:r>",
        "<m:oMath><m:r><m:t>x</m:t></m:r></m:oMath>",
        r#"<w:hyperlink w:anchor="a"><m:oMath><m:r><m:t>x</m:t></m:r></m:oMath></w:hyperlink>"#,
        "<w:r><w:rPr><w:vanish/></w:rPr><w:t>h</w:t></w:r>",
    ] {
        let body = format!(
            "<w:p>{}{}{}</w:p>",
            text_run("5 "),
            complex("SYMBOL 169", &(field_char("separate") + result)),
            text_run(" g")
        );
        let document = body_document(&body).replacen(
            "<w:document ",
            r#"<w:document xmlns:m="http://schemas.openxmlformats.org/officeDocument/2006/math" "#,
            1,
        );
        let (_temp, path) = fixture(&document_parts(&document));
        match read_docx(&path) {
            Ok(report) => {
                let shown = text_of(&report.document);
                assert!(!shown.contains('\u{a9}'), "{result}: {shown}");
            }
            Err(error) => assert!(result.contains("Reference"), "{result}: {error}"),
        }
    }
}

#[test]
fn a_docx_result_that_spans_paragraphs_is_not_written_twice() {
    let body = format!(
        "<w:p>{}{}{}</w:p><w:p>{}{}</w:p>",
        field_char("begin"),
        field_instruction("SYMBOL 169"),
        field_char("separate"),
        field_char("end"),
        text_run("z")
    );
    let (_temp, path) = fixture(&document_parts(&body_document(&body)));
    let document = read_docx(&path).expect("DOCX reads").document;
    assert_eq!(text_of(&document), "z");
}

#[test]
fn a_tracked_deleted_docx_result_is_no_result() {
    let deleted = r#"<w:del w:id="1"><w:r><w:delText>OLD</w:delText><w:tab/></w:r></w:del>"#;
    let moved = r#"<w:moveFrom w:id="1"><w:r><w:t>OLD</w:t></w:r></w:moveFrom>"#;
    for result in [deleted, moved] {
        for document in [stored(result), docx(&simple("SYMBOL 169", result))] {
            assert_eq!(text_of(&document), "5 \u{a9} g", "{result}");
            assert!(
                constructs(&document).contains(&"tracked changes"),
                "{result}"
            );
        }
    }
}

#[test]
fn a_hidden_docx_symbol_field_writes_nothing() {
    let hidden = |run: String| run.replace("<w:r>", "<w:r><w:rPr><w:vanish/></w:rPr>");
    let end = field_char("end");
    for field in [
        hidden(field_char("begin")) + &field_instruction(MU) + &end,
        field_char("begin") + &hidden(field_instruction(MU)) + &end,
        simple(MU, "<w:r><w:rPr><w:vanish/></w:rPr></w:r>"),
        simple(MU, "<w:r><w:rPr><w:vanish></w:vanish></w:rPr></w:r>"),
    ] {
        let document = docx(&field);
        assert_eq!(text_of(&document), "5  g", "{field}");
        assert!(constructs(&document).contains(&"hidden text"), "{field}");
    }
}

#[test]
fn a_docx_symbol_field_that_is_not_hidden_is_written() {
    let change = r#"<w:r><w:rPr><w:rPrChange w:id="1"><w:rPr><w:vanish/></w:rPr></w:rPrChange></w:rPr></w:r>"#;
    for content in [r#"<w:r><w:rPr><w:vanish w:val="0"/></w:rPr></w:r>"#, change] {
        let document = docx(&simple(MU, content));
        assert_eq!(text_of(&document), "5 \u{3bc} g", "{content}");
    }
}

#[test]
fn an_empty_field_inside_an_empty_docx_symbol_field_keeps_the_symbol() {
    for inner in [
        simple("PAGE", ""),
        simple("PAGE", "<w:r/>"),
        simple("PAGE", &simple("DATE", "<w:r/>")),
    ] {
        let field = simple(MU, &inner);
        assert_eq!(text_of(&docx(&field)), "5 \u{3bc} g", "{field}");
    }
}

#[test]
fn a_docx_symbol_field_is_scanned_through_a_limited_number_of_nested_fields() {
    for (depth, shown) in [(8, "5 \u{3bc} g"), (9, "5  g")] {
        let inner = (0..depth).fold("<w:r/>".to_owned(), |inner, _| simple("PAGE", &inner));
        assert_eq!(text_of(&docx(&simple(MU, &inner))), shown, "{depth}");
    }
}

#[test]
fn many_distinct_unmappable_docx_symbol_fields_are_bounded() {
    let body = (0..1_100)
        .map(|code| format!("<w:p>{}</w:p>", simple(&format!("SYMBOL z{code}"), "")))
        .collect::<String>();
    let repeated = format!("<w:p>{}</w:p>", simple("SYMBOL z0", ""));
    let (_temp, path) = fixture(&document_parts(&body_document(&(body + &repeated))));
    let document = read_docx(&path).expect("DOCX reads").document;
    let named = constructs(&document)
        .into_iter()
        .filter(|construct| construct.starts_with("sym:"))
        .collect::<Vec<_>>();
    assert_eq!(named.len(), 33, "{named:?}");
    assert!(named.contains(&"sym: \u{2026} \u{2026}"), "{named:?}");
}

#[test]
fn an_rtf_stored_result_of_any_kind_is_not_written_twice() {
    for result in [
        r#"{\field{\*\fldinst QUOTE "x"}{\fldrslt x}}"#,
        r#"{\field{\*\fldinst HYPERLINK "http://a.example"}{\fldrslt x}}"#,
        r"{\field{\*\fldinst PAGE}{\fldrslt 7}}",
        r"{\pict\pngblip 89504e470d0a1a0a}",
        r"{\object x}",
        r"{\footnote n}",
        r"{\shp{\*\shpinst }}",
        r"\par ",
        r"\sect ",
        r"\page ",
        r"\cell ",
        r"\row ",
        r"\nestcell ",
        r"\line ",
        r"\tab ",
        r"\v X",
    ] {
        let shown = rtf_text("SYMBOL 169", &format!(r"{{\fldrslt {result}}}"));
        assert!(!shown.contains('\u{a9}'), "{result}: {shown}");
    }
}

#[test]
fn a_tracked_deleted_rtf_result_is_no_result() {
    for result in [
        r"\deleted OLD",
        r"\deleted\par ",
        r"\deleted{\pict\pngblip 89}",
    ] {
        let document = rtf_field("SYMBOL 169", &format!(r"{{\fldrslt{result}}}"));
        assert_eq!(text_of(&document), "5 \u{a9} g", "{result}");
        assert!(
            constructs(&document).contains(&"tracked changes"),
            "{result}"
        );
    }
}

#[test]
fn a_hidden_run_beside_a_docx_symbol_field_is_still_reported() {
    let document = docx(r#"<w:r><w:rPr><w:vanish/></w:rPr><w:t>h</w:t></w:r>"#);
    assert_eq!(text_of(&document), "5  g");
    assert_eq!(constructs(&document), ["hidden text"]);
}
