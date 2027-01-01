use crate::common::options::options_for;
use std::fs;
use std::path::PathBuf;

use iqleb_core::rich_content::{
    pdf_to_docx, read_docx, DiagnosticAction, Document, DocumentBlock, FidelityImpact,
    HeadingLevel, PdfToDocxFidelity, TextDirection,
};
use iqleb_core::{convert, ConversionCancellation, OutputFormat};
use tempfile::TempDir;

use super::pdf_to_docx_filters::{ascii85_encode, hex_encode};
use super::pdf_to_docx_support::{
    assert_source_unchanged, fixture, output, pdf_from_objects, source_snapshot, stream, text,
    write_jpeg_pdf, write_text_pdf,
};

fn block_texts(document: &Document) -> Vec<&str> {
    document.sections[0].blocks.iter().map(text).collect()
}

#[test]
fn contents_arrays_produce_the_same_docx_as_scalar_controls() {
    let directory = tempfile::tempdir().unwrap();
    for name in ["ordered", "text-state", "graphics-state", "repeated"] {
        let scalar = output(&directory, "scalar.docx");
        let array = output(&directory, "array.docx");
        for (kind, destination) in [("scalar", &scalar), ("array", &array)] {
            let source = fixture(&format!("contents-{name}-{kind}.pdf"));
            let report = pdf_to_docx(&source, destination, &ConversionCancellation::new()).unwrap();
            assert_eq!(report.pages, 1);
            assert_eq!(report.fallback_pages, 0);
        }
        assert_eq!(
            fs::read(&scalar).unwrap(),
            fs::read(&array).unwrap(),
            "{name}"
        );
        let document = read_docx(&array).unwrap().document;
        assert!(!document.sections[0].blocks.is_empty(), "{name}");
    }
}

#[test]
fn compact_pdf_syntax_converts_to_the_same_docx_as_spaced_syntax() {
    let directory = tempfile::tempdir().unwrap();
    let spaced = write_jpeg_pdf(&directory, "spaced.pdf", false);
    let bytes = fs::read(&spaced).unwrap();
    let (head, image) = bytes.split_at(bytes.iter().position(|byte| *byte == 0xFF).unwrap());
    let head = std::str::from_utf8(head)
        .unwrap()
        .replace(" /", "/")
        .replace("obj\n", "obj ")
        .replace(">>\nstream", ">> stream");
    let compact = output(&directory, "compact.pdf");
    fs::write(&compact, [head.as_bytes(), image].concat()).unwrap();
    let converted = [&spaced, &compact].map(|source| {
        let destination = source.with_extension("docx");
        pdf_to_docx(source, &destination, &ConversionCancellation::new()).unwrap();
        fs::read(destination).unwrap()
    });
    assert_eq!(converted[0], converted[1]);
}

#[test]
fn a_larger_title_becomes_a_heading_and_every_other_text_line_its_own_paragraph() {
    let directory = tempfile::tempdir().unwrap();
    let source = write_text_pdf(
        &directory,
        "title.pdf",
        "BT /F1 24 Tf 72 720 Td (Annual Report) Tj ET BT /F1 12 Tf 72 680 Td (Revenue grew in every quarter of the year and the) Tj 0 -14 Td (board approved the budget.) Tj ET",
    );
    let destination = output(&directory, "title.docx");
    let report = pdf_to_docx(&source, &destination, &ConversionCancellation::new())
        .expect("title PDF converts");
    let document = read_docx(&destination).unwrap().document;
    let blocks = &document.sections[0].blocks;
    assert_eq!(
        block_texts(&document),
        [
            "Annual Report",
            "Revenue grew in every quarter of the year and the",
            "board approved the budget."
        ]
    );
    for (index, block) in blocks.iter().enumerate() {
        match block {
            DocumentBlock::Paragraph(paragraph) => assert_eq!(
                paragraph.style.heading,
                (index == 0).then_some(HeadingLevel::Level1)
            ),
            other => panic!("expected paragraph, found {other:?}"),
        }
    }
    assert!(report.diagnostics.iter().any(|diagnostic| {
        diagnostic.construct == "PDF fixed-page geometry"
            && diagnostic
                .message
                .contains("each text line becomes its own paragraph")
    }));
}

#[test]
fn multiline_relative_text_converts_to_editable_docx_in_reading_order() {
    let directory = tempfile::tempdir().unwrap();
    for lines in [
        "0 -14 Td (Line Two) Tj 0 -14 Td (Line Three) Tj",
        "0 -14 TD (Line Two) Tj 0 -14 TD (Line Three) Tj",
        "T* (Line Two) Tj T* (Line Three) Tj",
        "(Line Two) ' (Line Three) '",
        "0 0 (Line Two) \" 0 0 (Line Three) \"",
    ] {
        let source = write_text_pdf(
            &directory,
            "multiline.pdf",
            format!("BT /F1 12 Tf 14 TL 72 720 Td (Line One) Tj {lines} ET"),
        );
        let before = source_snapshot(&source);
        let direct = output(&directory, "direct.docx");
        pdf_to_docx(&source, &direct, &ConversionCancellation::new())
            .expect("direct multiline conversion");
        let generic = output(&directory, "generic.docx");
        convert(&source, &generic, &options_for(OutputFormat::Docx), |_| {})
            .expect("generic multiline conversion");
        for destination in [&direct, &generic] {
            let document = read_docx(destination).unwrap().document;
            let actual = block_texts(&document);
            assert_eq!(actual, ["Line One", "Line Two", "Line Three"], "{lines}");
        }
        assert_source_unchanged(&source, &before);
    }
}

#[test]
fn single_column_runs_and_aligned_lines_convert_in_reading_order() {
    let directory = tempfile::tempdir().unwrap();
    for (content, expected) in [
        (
            "BT /F1 12 Tf 72 720 Td (Hello ) Tj (World) Tj ET",
            &["Hello World"][..],
        ),
        (
            "BT /F1 12 Tf 72 720 Td [(Hello)-333(World)] TJ ET",
            &["Hello World"],
        ),
        (
            "BT /F1 12 Tf 72 720 Td (Plain ) Tj /F1 12 Tf (bold) Tj ET",
            &["Plain bold"],
        ),
        (
            "BT /F1 12 Tf 72 720 Td (Hello ) Tj () Tj (World) Tj ET",
            &["Hello World"],
        ),
        (
            "BT /F1 12 Tf 72 720 Td [(Kern)-100(ing)-250(pairs) 120 (AV)] TJ ET",
            &["Kerning pairsAV"],
        ),
        (
            "BT /F1 18 Tf 250 720 Td (Title) Tj ET BT /F1 12 Tf 72 690 Td (Body text line one.) Tj ET",
            &["Title", "Body text line one."],
        ),
        (
            "BT /F1 12 Tf 108 720 Td (Indented first line) Tj -36 -14 Td (second line of paragraph) Tj ET",
            &["Indented first line", "second line of paragraph"],
        ),
        (
            "BT /F1 12 Tf 108 720 Td (Tight leading) Tj -36 -11 Td (and an indent) Tj ET",
            &["Tight leading", "and an indent"],
        ),
        (
            "BT /F1 12 Tf 72 720 Td (Body) Tj ET BT /F1 10 Tf 540 40 Td (1) Tj ET",
            &["Body", "1"],
        ),
        (
            r"BT /F1 12 Tf 1 0 0 1 72 720 Tm (Amount: \101\040\102) Tj ET",
            &["Amount: A B"],
        ),
        (
            "BT /F1 12 Tf 1 0 0 1 72 720 Tm (A\\\nB\\\rC\\\r\nD) Tj ET",
            &["ABCD"],
        ),
    ] {
        let source = write_text_pdf(&directory, "single-column.pdf", content);
        let destination = output(&directory, "single-column.docx");
        pdf_to_docx(&source, &destination, &ConversionCancellation::new())
            .unwrap_or_else(|error| panic!("{content}: {error}"));
        let document = read_docx(&destination).unwrap().document;
        let actual = block_texts(&document);
        assert_eq!(actual, expected, "{content}");
    }
}

#[test]
fn reflowed_output_preserves_declared_page_order_and_is_deterministic() {
    let directory = tempfile::tempdir().expect("fixture directory");
    let source = fixture("page-tree-order.pdf");
    let before = source_snapshot(&source);
    let first = output(&directory, "first.docx");
    let second = output(&directory, "second.docx");

    let report =
        pdf_to_docx(&source, &first, &ConversionCancellation::new()).expect("ordered PDF converts");
    pdf_to_docx(&source, &second, &ConversionCancellation::new())
        .expect("same PDF converts deterministically");

    assert_source_unchanged(&source, &before);
    assert_eq!(report.pages, 2);
    assert_eq!(report.fallback_pages, 0);
    assert_eq!(report.fidelity, PdfToDocxFidelity::ReflowedEditable);
    assert!(report.diagnostics.iter().any(|diagnostic| {
        diagnostic.action == DiagnosticAction::Flattened
            && diagnostic.fidelity_impact == FidelityImpact::PartialContent
            && diagnostic.construct == "PDF fixed-page geometry"
    }));
    assert_eq!(
        fs::read(&first).expect("first output"),
        fs::read(&second).expect("second output"),
        "DOC-4 keeps the PDF-2 reflow deterministic"
    );

    let reopened = read_docx(&first)
        .expect("DOC-3 reopens PDF-2 output")
        .document;
    assert_eq!(reopened.sections.len(), 1);
    assert_eq!(text(&reopened.sections[0].blocks[0]), "First");
    assert!(matches!(
        reopened.sections[0].blocks[1],
        DocumentBlock::PageBreak
    ));
    assert_eq!(text(&reopened.sections[0].blocks[2]), "Second");
    assert!(
        reopened.pages.is_empty(),
        "DOCX contains reflowed flow, not PDF geometry"
    );
}

#[test]
fn unicode_and_rtl_text_remain_logical_editable_word_content() {
    let directory = tempfile::tempdir().expect("fixture directory");
    let source = write_text_pdf(
        &directory,
        "unicode-rtl.pdf",
        "BT /F1 12 Tf 1 0 0 1 72 720 Tm (םלוע ابحرم 你好) Tj ET",
    );
    let destination = output(&directory, "unicode-rtl.docx");
    pdf_to_docx(&source, &destination, &ConversionCancellation::new())
        .expect("UTF-8 literal PDF converts");

    let document = read_docx(&destination)
        .expect("DOC-3 reopens Unicode output")
        .document;
    let paragraph = match &document.sections[0].blocks[0] {
        DocumentBlock::Paragraph(paragraph) => paragraph,
        other => panic!("expected Unicode paragraph, found {other:?}"),
    };
    assert_eq!(paragraph.runs[0].text, "مرحبا עולם 你好");
    assert_eq!(paragraph.style.direction, TextDirection::RightToLeft);
    assert_eq!(
        paragraph.runs[0].style.direction,
        Some(TextDirection::RightToLeft)
    );
}

#[test]
fn form_field_values_and_free_text_annotations_reach_the_docx() {
    let directory = tempfile::tempdir().unwrap();
    let source = output(&directory, "annots.pdf");
    let stream = |dictionary: &str, data: &str| {
        format!(
            "<< {dictionary} /Length {} >>\nstream\n{data}\nendstream",
            data.len()
        )
    };
    let objects = [
        "<< /Type /Catalog /Pages 2 0 R /AcroForm << /Fields [6 0 R] >> >>".to_owned(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 612 792] >>".to_owned(),
        "<< /Type /Page /Parent 2 0 R /Resources << /Font << /F1 4 0 R >> >> /Contents 5 0 R /Annots [6 0 R 8 0 R] >>".to_owned(),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_owned(),
        stream("", "BT /F1 12 Tf 72 700 Td (Name:) Tj 0 -40 Td (Comment:) Tj ET"),
        "<< /Type /Annot /Subtype /Widget /FT /Tx /T (name) /V (Alice Example) /F 4 /Rect [130 690 330 710] /P 3 0 R /AP << /N 7 0 R >> >>".to_owned(),
        stream("/Type /XObject /Subtype /Form /BBox [0 0 200 20]", "BT /F1 12 Tf 2 6 Td (Alice Example) Tj ET"),
        "<< /Type /Annot /Subtype /FreeText /Contents (Reviewer note: check this) /F 4 /Rect [130 650 330 670] /P 3 0 R /AP << /N 9 0 R >> >>".to_owned(),
        stream("/Type /XObject /Subtype /Form /BBox [0 0 200 20]", "BT /F1 12 Tf 2 6 Td (Reviewer note: check this) Tj ET"),
    ];
    fs::write(&source, pdf_from_objects("1.4", &objects)).unwrap();
    let destination = output(&directory, "annots.docx");
    pdf_to_docx(&source, &destination, &ConversionCancellation::new())
        .expect("annotated PDF converts");
    let document = read_docx(&destination).unwrap().document;
    assert_eq!(
        block_texts(&document),
        ["Name: Alice Example", "Comment: Reviewer note: check this"]
    );
}

#[test]
fn ascii_filtered_contents_convert_like_flate() {
    use flate2::{write::ZlibEncoder, Compression};
    use std::io::Write;

    let directory = tempfile::tempdir().unwrap();
    let source = write_text_pdf(&directory, "plain.pdf", "x");
    let template = fs::read(&source).unwrap();
    let prefix = &template[..template.windows(7).position(|w| w == b"4 0 obj").unwrap()];
    let program = b"BT /F1 12 Tf 72 700 Td (Filter test) Tj ET";
    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
    encoder.write_all(program).unwrap();
    let flate = encoder.finish().unwrap();
    let cases: [(&str, &str, Vec<u8>); 5] = [
        ("flate", "/FlateDecode", flate.clone()),
        (
            "a85-flate",
            "[/ASCII85Decode /FlateDecode]",
            ascii85_encode(&flate),
        ),
        ("a85", "/ASCII85Decode", ascii85_encode(program)),
        ("hex", "/ASCIIHexDecode", hex_encode(program)),
        (
            "hex-flate",
            "[/ASCIIHexDecode /FlateDecode]",
            hex_encode(&flate),
        ),
    ];
    let mut converted = Vec::new();
    for (name, filter, data) in cases {
        let mut bytes = prefix.to_vec();
        bytes.extend_from_slice(
            format!(
                "4 0 obj\n<< /Length {} /Filter {filter} >>\nstream\n",
                data.len()
            )
            .as_bytes(),
        );
        bytes.extend_from_slice(&data);
        bytes.extend_from_slice(b"\nendstream\nendobj\ntrailer << /Root 1 0 R >>\n%%EOF\n");
        let path = output(&directory, &format!("{name}.pdf"));
        fs::write(&path, bytes).unwrap();
        let destination = output(&directory, &format!("{name}.docx"));
        pdf_to_docx(&path, &destination, &ConversionCancellation::new()).unwrap();
        converted.push(fs::read(&destination).unwrap());
    }
    for docx in &converted[1..] {
        assert_eq!(docx, &converted[0]);
    }
}

#[test]
fn a_control_character_in_a_pdf_text_string_is_dropped_with_a_page_warning() {
    let directory = tempfile::tempdir().unwrap();
    let source = write_text_pdf(
        &directory,
        "control.pdf",
        "BT /F1 12 Tf 72 720 Td (a\\000b\\014c) Tj ET",
    );
    let destination = output(&directory, "control.docx");
    let report = pdf_to_docx(&source, &destination, &ConversionCancellation::new())
        .expect("a control character no longer refuses");
    let document = read_docx(&destination).unwrap().document;
    assert_eq!(block_texts(&document), ["abc"]);
    for (code_point, construct) in [
        ("U+0000", "control character U+0000"),
        ("U+000C", "control character U+000C"),
    ] {
        let diagnostic = report
            .diagnostics
            .iter()
            .find(|diagnostic| diagnostic.construct == construct)
            .unwrap_or_else(|| panic!("missing {code_point}: {:?}", report.diagnostics));
        assert_eq!(diagnostic.location.page, Some(1));
        assert_eq!(diagnostic.action, DiagnosticAction::Omitted);
        assert!(diagnostic.message.contains("1 occurrence"));
    }
}

fn write_form_pdf(directory: &TempDir, name: &str, content: &str) -> PathBuf {
    let path = output(directory, name);
    let form = "BT /F1 12 Tf 72 700 Td (text inside the form) Tj ET";
    let objects = [
        "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 5 0 R >> /XObject << /Fm1 6 0 R >> >> /Contents 4 0 R >>".to_owned(),
        stream(content),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>".to_owned(),
        format!("<< /Type /XObject /Subtype /Form /BBox [0 0 612 792] /Resources << /Font << /F1 5 0 R >> >> /Length {} >>\nstream\n{form}\nendstream", form.len()),
    ];
    fs::write(&path, pdf_from_objects("1.4", &objects)).expect("write form PDF fixture");
    path
}

#[test]
fn text_drawn_through_a_form_xobject_reaches_the_docx_without_an_image_warning() {
    let directory = tempfile::tempdir().unwrap();
    for (name, content, expected) in [
        (
            "mixed",
            "BT /F1 12 Tf 72 740 Td (page text) Tj ET /Fm1 Do",
            vec!["page text", "text inside the form"],
        ),
        ("only", "/Fm1 Do", vec!["text inside the form"]),
    ] {
        let source = write_form_pdf(&directory, &format!("{name}.pdf"), content);
        let destination = output(&directory, &format!("{name}.docx"));
        let report = pdf_to_docx(&source, &destination, &ConversionCancellation::new())
            .unwrap_or_else(|error| panic!("{name}: {error}"));
        let document = read_docx(&destination).unwrap().document;
        let lines = block_texts(&document);
        assert_eq!(lines, expected, "{name}");
        assert!(
            report
                .diagnostics
                .iter()
                .all(|diagnostic| diagnostic.construct != "painted XObject"),
            "{name}"
        );
    }
}

#[test]
fn a_carriage_return_in_a_pdf_text_string_becomes_one_line_break_with_a_page_warning() {
    for (name, string, count) in [
        ("cr", "a\\rb", "1 occurrence"),
        ("crlf", "a\\r\\nb", "1 occurrence"),
    ] {
        let directory = tempfile::tempdir().unwrap();
        let source = write_text_pdf(
            &directory,
            &format!("{name}.pdf"),
            format!("BT /F1 12 Tf 72 720 Td ({string}) Tj ET"),
        );
        let destination = output(&directory, &format!("{name}.docx"));
        let report = pdf_to_docx(&source, &destination, &ConversionCancellation::new())
            .expect("a carriage return no longer refuses");
        let document = read_docx(&destination).unwrap().document;
        assert_eq!(block_texts(&document).join("\n"), "a\nb", "{name}");
        let diagnostic = report
            .diagnostics
            .iter()
            .find(|diagnostic| diagnostic.construct == "control character U+000D")
            .unwrap_or_else(|| panic!("missing U+000D: {:?}", report.diagnostics));
        assert_eq!(diagnostic.location.page, Some(1));
        assert_eq!(diagnostic.action, DiagnosticAction::Normalized);
        assert!(diagnostic.message.contains(count), "{}", diagnostic.message);
    }
}
