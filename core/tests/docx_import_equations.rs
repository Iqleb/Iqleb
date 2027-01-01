use super::docx_import_support::{
    body_document, body_paragraphs, diagnostic_constructs, document_parts, fixture, list_outputs,
    list_parts, numbered, paragraph_texts, table_cell_texts, Parts, HEADER,
};
use crate::common::{to_markdown, to_plain_text};
use iqleb_core::inspect;
use iqleb_core::rich_content::read_docx;
use iqleb_core::rich_content::Document;
use std::fs::{self};

const MATH_NAMESPACE: &str =
    r#"xmlns:m="http://schemas.openxmlformats.org/officeDocument/2006/math""#;

fn math_document(body: &str) -> String {
    body_document(body).replacen("<w:document ", &format!("<w:document {MATH_NAMESPACE} "), 1)
}

fn math_run(text: &str) -> String {
    format!("<m:r><m:t>{text}</m:t></m:r>")
}

fn math_report(body: &str) -> Document {
    let (_temp, path) = fixture(&document_parts(&math_document(body)));
    read_docx(&path).expect("equation DOCX imports").document
}

fn issue_2266_body() -> String {
    let run = math_run;
    let inline = format!(
        "<m:oMath>{}{}{}<m:sSup><m:e>{}</m:e><m:sup>{}</m:sup></m:sSup></m:oMath>",
        run("E"),
        run("="),
        run("m"),
        run("c"),
        run("2")
    );
    let display = format!(
        "<m:oMathPara><m:oMath><m:f><m:num>{}</m:num><m:den>{}</m:den></m:f>{}{}</m:oMath></m:oMathPara>",
        run("a"),
        run("b"),
        run("+"),
        run("x")
    );
    format!(
        "<w:p><w:r><w:t xml:space=\"preserve\">The energy is </w:t></w:r>{inline}<w:r><w:t xml:space=\"preserve\"> joules.</w:t></w:r></w:p>\
         <w:p><w:r><w:t>Then:</w:t></w:r></w:p><w:p>{display}</w:p><w:p><w:r><w:t>Done.</w:t></w:r></w:p>"
    )
}

#[test]
fn issue_2266_equations_keep_their_text_in_place() {
    let document = math_report(&issue_2266_body());
    assert_eq!(
        paragraph_texts(&document),
        ["The energy is E=mc^2 joules.", "Then:", "a/b+x", "Done."]
    );
    assert_eq!(diagnostic_constructs(&document), ["equation"]);
}

fn math_run_with(properties: &str, text: &str) -> String {
    format!("<m:r>{properties}<m:t>{text}</m:t></m:r>")
}

fn math_part(tag: &str, inner: &str) -> String {
    format!("<m:{tag}>{inner}</m:{tag}>")
}

fn equation_text(equation: &str) -> String {
    let document = math_report(&format!("<w:p><m:oMath>{equation}</m:oMath></w:p>"));
    paragraph_texts(&document).concat()
}

#[test]
fn equation_structures_read_as_deterministic_linear_text() {
    let run = math_run;
    let part = math_part;
    let fraction =
        |top: &str, bottom: &str| part("f", &(part("num", &run(top)) + &part("den", &run(bottom))));
    let script = |tag: &str, base: &str, key: &str, value: &str| {
        part(tag, &(part("e", &run(base)) + &part(key, &run(value))))
    };
    let delimiters = |properties: &str, items: &[&str]| {
        let properties = format!("<m:dPr>{properties}</m:dPr>");
        let items: String = items.iter().map(|item| part("e", &run(item))).collect();
        part("d", &(properties + &items))
    };
    let cases: Vec<(String, &str)> = vec![
        (fraction("a", "b"), "a/b"),
        (fraction("a+b", "c"), "(a+b)/c"),
        (fraction("12", "x2"), "12/(x2)"),
        (
            part(
                "f",
                &(r#"<m:fPr><m:type m:val="noBar"/></m:fPr>"#.to_owned()
                    + &part("num", &run("n"))
                    + &part("den", &run("k"))),
            ),
            "n k",
        ),
        (script("sSup", "c", "sup", "2"), "c^2"),
        (script("sSup", "c", "sup", "n+1"), "c^(n+1)"),
        (script("sSub", "x", "sub", "i"), "x_i"),
        (
            part(
                "sSubSup",
                &(part("e", &run("y"))
                    + &part("sub", &run("12"))
                    + &part("sup", &run("n+1"))),
            ),
            "y_12^(n+1)",
        ),
        (
            part(
                "sPre",
                &(part("sub", &run("a")) + &part("sup", &run("b")) + &part("e", &run("Z"))),
            ),
            "_a^bZ",
        ),
        (
            part("rad", &(r#"<m:radPr><m:degHide m:val="1"/></m:radPr><m:deg/>"#.to_owned() + &part("e", &run("x+1")))),
            "\u{221a}(x+1)",
        ),
        (
            part("rad", &(part("deg", &run("3")) + &part("e", &run("y")))),
            "3\u{221a}(y)",
        ),
        (
            part(
                "nary",
                &(r#"<m:naryPr><m:chr m:val="∑"/></m:naryPr>"#.to_owned()
                    + &part("sub", &run("i=1"))
                    + &part("sup", &run("n"))
                    + &part("e", &(run("i") + &script("sSup", "x", "sup", "2")))),
            ),
            "\u{2211}_(i=1)^n ix^2",
        ),
        (
            part("nary", &(part("sub", &run("0")) + &part("sup", &run("1")) + &part("e", &run("f(x)dx")))),
            "\u{222b}_0^1 f(x)dx",
        ),
        (part("nary", &part("e", &run("q"))), "\u{222b} q"),
        (delimiters("", &["a"]), "(a)"),
        (
            delimiters(
                r#"<m:begChr m:val="["/><m:endChr m:val="]"/><m:sepChr m:val=";"/>"#,
                &["1", "2", "3"],
            ),
            "[1;2;3]",
        ),
        (delimiters(r#"<m:begChr m:val=""/><m:endChr m:val="|"/>"#, &["v"]), "v|"),
        (delimiters("", &["a", "b"]), "(a|b)"),
        (
            part(
                "m",
                &(part("mr", &(part("e", &run("a")) + &part("e", &run("b"))))
                    + &part("mr", &(part("e", &run("c")) + &part("e", &run("d"))))),
            ),
            "a, b; c, d",
        ),
        (part("eqArr", &(part("e", &run("x=1")) + &part("e", &run("y=2")))), "x=1; y=2"),
        (part("func", &(part("fName", &run("sin")) + &part("e", &run("x")))), "sin x"),
        (part("acc", &part("e", &run("x"))), "x\u{302}"),
        (
            part("acc", &(r#"<m:accPr><m:chr m:val="→"/></m:accPr>"#.to_owned() + &part("e", &run("v")))),
            "v\u{2192}",
        ),
        (script("limLow", "lim", "lim", "x→0"), "lim_(x→0)"),
        (script("limUpp", "S", "lim", "top"), "S^(top)"),
        (part("bar", &part("e", &run("AB"))), "AB"),
        (part("groupChr", &part("e", &run("xyz"))), "xyz"),
        (part("box", &part("e", &run("bx"))), "bx"),
        (part("borderBox", &part("e", &run("bb"))), "bb"),
        (part("phant", &part("e", &run("shown"))), "shown"),
        (
            part("phant", &(r#"<m:phantPr><m:show m:val="0"/></m:phantPr>"#.to_owned() + &part("e", &run("hid")))),
            "",
        ),
        (math_run_with("<m:rPr><m:nor/></m:rPr>", "plain"), "plain"),
        (
            "<m:r><m:rPr><m:sty m:val=\"p\"/></m:rPr><w:rPr><w:b/></w:rPr><m:t xml:space=\"preserve\"> sp </m:t></m:r>".to_owned(),
            " sp ",
        ),
        (run("&amp;&lt;&gt;"), "&<>"),
        (run("\u{2200}x\u{2208}\u{211d}, \u{03b1}\u{00b2}") + &run("\u{05e9}\u{05dc}\u{05d5}\u{05dd}"), "\u{2200}x\u{2208}\u{211d}, \u{03b1}\u{00b2}\u{05e9}\u{05dc}\u{05d5}\u{05dd}"),
        (run("a\r\nb\nc"), "a b c"),
        ("<m:r><m:t/></m:r><m:r></m:r><m:e/>".to_owned(), ""),
        (
            format!("<w:ins w:id=\"1\" w:author=\"a\">{}</w:ins><w:del w:id=\"2\" w:author=\"a\">{}</w:del>", run("kept"), run("gone")),
            "kept",
        ),
    ];
    for (xml, expected) in cases {
        assert_eq!(equation_text(&xml), expected, "{xml}");
    }
}

#[test]
fn an_equation_without_text_adds_nothing_and_no_warning() {
    let body = "<w:p><w:r><w:t>a</w:t></w:r><m:oMath/><m:oMath><m:r><w:rPr/></m:r></m:oMath><m:oMath></m:oMath>\
        <m:oMathPara/><m:oMathPara><m:oMath/></m:oMathPara><w:r><w:t>b</w:t></w:r></w:p>";
    let document = math_report(body);
    assert_eq!(paragraph_texts(&document), ["ab"]);
    assert!(
        document.diagnostics.is_empty(),
        "{:?}",
        document.diagnostics
    );
}

#[test]
fn the_equation_warning_says_equation_and_names_no_xml_element() {
    let document = math_report(&issue_2266_body());
    let [warning] = document.diagnostics.as_slice() else {
        panic!("one warning expected: {:?}", document.diagnostics);
    };
    assert_eq!(warning.construct, "equation");
    assert!(warning
        .message
        .starts_with("Equations are read as linear text"));
    for banned in ["oMath", "OOXML", "omitted"] {
        assert!(!warning.message.contains(banned), "{}", warning.message);
    }
}

#[test]
fn a_display_equation_is_its_own_paragraph() {
    let two = format!(
        "<m:oMathPara><m:oMathParaPr><m:jc m:val=\"center\"/></m:oMathParaPr><m:oMath>{}</m:oMath><m:oMath>{}</m:oMath></m:oMathPara>",
        math_run("x=1"),
        math_run("y=2")
    );
    let body = format!(
        "<w:p><w:r><w:t xml:space=\"preserve\">before </w:t></w:r>{two}<w:r><w:t xml:space=\"preserve\"> after</w:t></w:r></w:p>\
         <w:p><m:oMath>{}</m:oMath></w:p>\
         <w:p><w:r><w:t xml:space=\"preserve\">inline </w:t></w:r><m:oMath>{}</m:oMath><w:r><w:t> end</w:t></w:r></w:p>",
        math_run("alone"),
        math_run("z")
    );
    let document = math_report(&body);
    assert_eq!(
        paragraph_texts(&document),
        ["before ", "x=1", "y=2", " after", "alone", "inline z end"]
    );
}

#[test]
fn a_display_equation_in_a_heading_or_list_item_keeps_the_heading_and_marker_on_the_text() {
    let display = format!(
        "<m:oMathPara><m:oMath>{}</m:oMath></m:oMathPara>",
        math_run("x=1")
    );
    let body = format!(
        "<w:p><w:pPr><w:outlineLvl w:val=\"0\"/></w:pPr><w:r><w:t>Title</w:t></w:r>{display}</w:p>\
         {}",
        numbered(2, 0, "item").replace("</w:p>", &format!("{display}</w:p>"))
    );
    let parts = Parts {
        document: math_document(&body),
        ..list_parts()
    };
    let (_temp, path) = fixture(&parts);
    let (markdown, text) = list_outputs(&path);
    assert!(markdown.starts_with("# Title\n\nx=1"), "{markdown}");
    assert!(markdown.contains("1. item"), "{markdown}");
    assert!(markdown.contains("x=1"), "{markdown}");
    assert!(text.contains("1. item"), "{text}");
}

#[test]
fn equations_in_cells_headings_list_items_hyperlinks_and_notes_keep_their_order() {
    let eq = |text: &str| format!("<m:oMath>{}</m:oMath>", math_run(text));
    let body = format!(
        "<w:p><w:pPr><w:outlineLvl w:val=\"0\"/></w:pPr><w:r><w:t xml:space=\"preserve\">H </w:t></w:r>{}</w:p>\
         <w:p><w:hyperlink w:anchor=\"top\"><w:r><w:t xml:space=\"preserve\">see </w:t></w:r>{}<w:r><w:t> end</w:t></w:r></w:hyperlink></w:p>\
         <w:tbl><w:tr><w:tc><w:p><w:r><w:t xml:space=\"preserve\">c </w:t></w:r>{}<m:oMathPara><m:oMath>{}</m:oMath></m:oMathPara></w:p></w:tc></w:tr></w:tbl>",
        eq("x2"),
        eq("y2"),
        eq("a&lt;b"),
        math_run("d=1"),
    );
    let document = math_report(&body);
    let rows = table_cell_texts(&document);
    assert_eq!(rows, [[["c a<b/d=1".to_owned()]]]);
    let texts = paragraph_texts(&document);
    assert_eq!(texts, ["H x2", "see y2 end"]);
    let link_runs: Vec<_> = body_paragraphs(&document)
        .nth(1)
        .expect("link paragraph")
        .runs
        .iter()
        .map(|run| (run.text.as_str(), run.link.is_some()))
        .collect();
    assert_eq!(link_runs, [("see ", true), ("y2", true), (" end", true)]);
    assert_eq!(diagnostic_constructs(&document), ["equation"]);
}

#[test]
fn equations_in_footnotes_and_headers_keep_their_text_and_warn_in_their_own_part() {
    let eq = |text: &str| format!("<m:oMath>{}</m:oMath>", math_run(text));
    let footnotes = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?><w:footnotes xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\" {MATH_NAMESPACE}><w:footnote w:id=\"1\"><w:p><w:r><w:t xml:space=\"preserve\">note </w:t></w:r>{}<m:oMathPara><m:oMath>{}</m:oMath></m:oMathPara></w:p></w:footnote></w:footnotes>",
        eq("f1"),
        math_run("g=2")
    );
    let mut parts = document_parts(&math_document(
        "<w:p><w:r><w:t>body</w:t></w:r><w:r><w:footnoteReference w:id=\"1\"/></w:r></w:p>",
    ));
    parts.document_rels = parts.document_rels.replace(
        "</Relationships>",
        "<Relationship Id=\"rFoot\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/footnotes\" Target=\"footnotes.xml\"/></Relationships>",
    );
    parts.content_types = parts.content_types.replace(
        "</Types>",
        "<Override PartName=\"/word/footnotes.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.footnotes+xml\"/></Types>",
    );
    parts.extra.push(("word/footnotes.xml", footnotes));
    let (_temp, path) = fixture(&parts);
    let document = read_docx(&path)
        .expect("equations in notes and headers import")
        .document;
    let texts = paragraph_texts(&document);
    assert!(texts.iter().any(|text| text == "[1] note f1"), "{texts:?}");
    assert!(texts.iter().any(|text| text == "g=2"), "{texts:?}");
    assert_eq!(diagnostic_constructs(&document), ["equation"]);
}

#[test]
fn an_equation_in_a_header_keeps_its_text_and_warns_in_the_header_part() {
    let header = HEADER
        .replace("<w:hdr ", &format!("<w:hdr {MATH_NAMESPACE} "))
        .replace(
            "<w:r>",
            &format!("<m:oMath>{}</m:oMath><w:r>", math_run("h1")),
        );
    let parts = Parts {
        header,
        ..Parts::default()
    };
    let (_temp, path) = fixture(&parts);
    let document = read_docx(&path)
        .expect("equation in a header imports")
        .document;
    assert!(document.header_footers.values().any(|part| part
        .paragraphs
        .iter()
        .any(|paragraph| paragraph.runs.iter().any(|run| run.text == "h1"))));
    let parts: Vec<_> = document
        .diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.construct == "equation")
        .map(|diagnostic| diagnostic.location.package_part.as_deref().unwrap_or(""))
        .collect();
    assert_eq!(parts, ["word/header1.xml"]);
}

#[test]
fn markdown_and_plain_text_outputs_keep_the_equation_text_and_warn_with_the_word_equation() {
    let (_temp, path) = fixture(&document_parts(&math_document(&issue_2266_body())));
    let directory = tempfile::tempdir().expect("output directory");
    let text = directory.path().join("out.txt");
    let markdown = directory.path().join("out.md");
    to_plain_text(&path, &text).expect("plain-text conversion");
    to_markdown(&path, &markdown).expect("Markdown conversion");
    assert_eq!(
        fs::read_to_string(&text).unwrap().trim_end(),
        "The energy is E=mc^2 joules.\n\nThen:\n\na/b+x\n\nDone."
    );
    assert_eq!(
        fs::read_to_string(&markdown).unwrap().trim_end(),
        "The energy is E=mc^2 joules.\n\nThen:\n\na/b\\+x\n\nDone."
    );
    let inspection = inspect(&path, None)
        .expect("DOCX inspection")
        .document
        .expect("document inspection payload");
    let constructs: Vec<_> = inspection
        .diagnostics
        .iter()
        .map(|diagnostic| diagnostic.construct.as_str())
        .collect();
    assert_eq!(constructs, ["equation"]);
}

fn nested_equation(levels: usize) -> String {
    format!(
        "<w:p><m:oMath>{}{}{}</m:oMath></w:p>",
        "<m:f><m:num>".repeat(levels),
        math_run("x"),
        "</m:num><m:den><m:r><m:t>y</m:t></m:r></m:den></m:f>".repeat(levels)
    )
}

#[test]
fn equation_nesting_follows_the_structural_depth_limit() {
    let read = |levels: usize| {
        let (_temp, path) = fixture(&document_parts(&math_document(&nested_equation(levels))));
        read_docx(&path).map(|report| paragraph_texts(&report.document).concat())
    };
    let at_limit = (1..40)
        .take_while(|levels| read(*levels).is_ok())
        .last()
        .expect("a shallow equation imports");
    assert!(at_limit >= 8, "{at_limit}");
    let expected = |levels: usize| {
        (0..levels).fold("x".to_owned(), |inner, _| {
            format!(
                "{}/y",
                if inner.len() > 1 {
                    format!("({inner})")
                } else {
                    inner
                }
            )
        })
    };
    assert_eq!(read(at_limit).unwrap(), expected(at_limit));
    let error = read(at_limit + 1).expect_err("one level past the limit is refused");
    assert_eq!(error.kind(), "limit-exceeded", "{error}");
    assert!(error.to_string().contains("depth"), "{error}");
}

#[test]
fn deeply_nested_equations_read_in_linear_time() {
    let levels = (1..40)
        .take_while(|levels| {
            let (_temp, path) = fixture(&document_parts(&math_document(&nested_equation(*levels))));
            read_docx(&path).is_ok()
        })
        .last()
        .expect("a shallow equation imports");
    let body: String = (0..2_000).map(|_| nested_equation(levels)).collect();
    let (_temp, path) = fixture(&document_parts(&math_document(&body)));
    let started = std::time::Instant::now();
    let report = read_docx(&path).expect("many deep equations import");
    assert!(started.elapsed() < std::time::Duration::from_secs(20));
    assert_eq!(paragraph_texts(&report.document).len(), 2_000);
}

#[test]
fn equation_text_counts_toward_the_xml_text_and_event_limits() {
    let big = "a".repeat(8 * 1024 * 1024 + 1);
    let document = math_report(&format!("<w:p><m:oMath>{}</m:oMath></w:p>", math_run("ok")));
    assert_eq!(paragraph_texts(&document), ["ok"]);
    let (_temp, path) = fixture(&document_parts(&math_document(&format!(
        "<w:p><m:oMath>{}</m:oMath></w:p>",
        math_run(&big)
    ))));
    let error = read_docx(&path).expect_err("an oversized equation text event is refused");
    assert_eq!(error.kind(), "limit-exceeded", "{error}");

    let many = "<w:p><m:oMath><m:r><m:t>x</m:t></m:r></m:oMath></w:p>".repeat(100_000);
    let (_temp, path) = fixture(&document_parts(&math_document(&many)));
    let error = read_docx(&path).expect_err("too many XML events are refused");
    assert_eq!(error.kind(), "limit-exceeded", "{error}");
}

#[test]
fn equation_paragraphs_count_toward_the_model_node_limit() {
    let display = |count: usize| {
        "<w:p><m:oMathPara><m:oMath><m:t>x</m:t></m:oMath></m:oMathPara></w:p>".repeat(count)
    };
    let (_temp, path) = fixture(&document_parts(&math_document(&display(60_000))));
    let report = read_docx(&path).expect("60,000 display equations are within the node limit");
    assert_eq!(paragraph_texts(&report.document).len(), 60_000);
    let (_temp, path) = fixture(&document_parts(&math_document(&display(70_000))));
    let error = read_docx(&path).expect_err("70,000 display equations pass the node limit");
    assert_eq!(error.kind(), "limit-exceeded", "{error}");
    assert!(error.to_string().contains("DOCX model nodes"), "{error}");
}
