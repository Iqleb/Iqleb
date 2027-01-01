use iqleb_core::rich_content::{pdf_to_docx, read_docx, DocumentBlock};
use iqleb_core::ConversionCancellation;

use super::pdf_to_docx_support::{
    assert_source_unchanged, attribute_of, document_xml_of_docx, fixture, output, source_snapshot,
    text, valid_jpeg, write_jpeg_pdf, write_sized_jpeg_pdf, write_text_pdf,
};

#[test]
fn side_by_side_text_refuses_with_a_reason_that_names_it() {
    let directory = tempfile::tempdir().unwrap();
    for content in [
        "BT /F1 18 Tf 200 750 Td (Two columns) Tj ET \
         BT /F1 12 Tf 72 720 Td (Left one) Tj 0 -14 Td (Left two) Tj ET \
         BT /F1 12 Tf 320 720 Td (Right one) Tj 0 -14 Td (Right two) Tj ET",
        "BT /F1 12 Tf 72 720 Td (Left one) Tj 0 -14 Td (Left two) Tj 0 -14 Td (Left three) Tj ET \
         BT /F1 12 Tf 320 720 Td (Right one) Tj 0 -14 Td (Right two) Tj ET",
        "BT /F1 12 Tf 72 720 Td (Left one) Tj 0 -14 Td (Left two) Tj ET \
         BT /F1 12 Tf 320 713 Td (Right one) Tj 0 -14 Td (Right two) Tj ET",
        "BT /F1 12 Tf 72 720 Td (Left one) Tj 248 0 Td (Right one) Tj -248 -14 Td (Left two) Tj ET",
        "BT /F1 12 Tf 72 720 Td (Hello) Tj ET BT /F1 12 Tf 150 720 Td (World) Tj ET",
        "BT /F1 12 Tf 72 720 Td (The quick brown fox jumps over a lazy dog) Tj          0 -14 Td (and then runs far away from the farm) Tj          0 -14 Td (until the evening bell rings out loud) Tj ET          BT /F1 12 Tf 320 720 Td (Pack my box with five dozen liquor jugs) Tj          0 -14 Td (while the band plays a quiet little tune) Tj          0 -14 Td (and every guest finally goes back home) Tj ET",
    ] {
        let source = write_text_pdf(&directory, "side-by-side.pdf", content);
        let destination = output(&directory, "side-by-side.docx");
        let error = pdf_to_docx(&source, &destination, &ConversionCancellation::new())
            .expect_err("side-by-side text must refuse");
        assert_eq!(error.kind(), "unsupported-feature", "{content}: {error}");
        let rendered = error.to_string();
        assert!(rendered.contains("side by side"), "{content}: {rendered}");
        assert_eq!(
            rendered.matches("unsupported-feature").count(),
            1,
            "{content}: {rendered}"
        );
        assert!(!destination.exists(), "{content}");
    }
}

#[test]
fn short_multi_word_cells_still_become_a_table() {
    let directory = tempfile::tempdir().unwrap();
    let source = write_text_pdf(
        &directory,
        "labels.pdf",
        "BT /F1 12 Tf 72 720 Td (Left one) Tj 0 -14 Td (Left two) Tj 0 -14 Td (Left three) Tj ET          BT /F1 12 Tf 320 720 Td (Right one) Tj 0 -14 Td (Right two) Tj 0 -14 Td (Right three) Tj ET",
    );
    let destination = output(&directory, "labels.docx");
    pdf_to_docx(&source, &destination, &ConversionCancellation::new())
        .expect("short labels convert");
    let document = read_docx(&destination).unwrap().document;
    let table = match &document.sections[0].blocks[0] {
        DocumentBlock::Table(table) => table,
        other => panic!("expected editable DOCX table, found {other:?}"),
    };
    assert_eq!(table.rows.len(), 3);
    assert!(table.rows.iter().all(|row| row.cells.len() == 2));
    assert_eq!(
        table.rows[2].cells[1].paragraphs[0].runs[0].text,
        "Right three"
    );
}

#[test]
fn reflow_preserves_editable_simple_tables_and_inline_jpegs() {
    let directory = tempfile::tempdir().expect("fixture directory");
    let table_output = output(&directory, "table.docx");
    let table_report = pdf_to_docx(
        &fixture("rectangular-table.pdf"),
        &table_output,
        &ConversionCancellation::new(),
    )
    .expect("rectangular table converts");
    assert_eq!(table_report.fallback_pages, 0);
    let table_document = read_docx(&table_output)
        .expect("table DOCX reopens")
        .document;
    let table = match &table_document.sections[0].blocks[0] {
        DocumentBlock::Table(table) => table,
        other => panic!("expected editable DOCX table, found {other:?}"),
    };
    assert_eq!(table.rows.len(), 2);
    assert_eq!(table.rows[0].cells.len(), 2);
    assert_eq!(table.rows[1].cells[1].paragraphs[0].runs[0].text, "D");

    let image_source = write_jpeg_pdf(&directory, "inline-image.pdf", false);
    let image_before = source_snapshot(&image_source);
    let image_output = output(&directory, "inline-image.docx");
    let image_report = pdf_to_docx(&image_source, &image_output, &ConversionCancellation::new())
        .expect("inline JPEG converts");
    assert_source_unchanged(&image_source, &image_before);
    assert_eq!(image_report.fallback_pages, 0);
    let image_document = read_docx(&image_output)
        .expect("inline image DOCX reopens")
        .document;
    assert_eq!(
        text(&image_document.sections[0].blocks[0]),
        "Editable caption"
    );
    let image = match &image_document.sections[0].blocks[1] {
        DocumentBlock::Image(image) => image,
        other => panic!("expected editable inline image, found {other:?}"),
    };
    assert_eq!(image_document.media[&image.media].bytes, valid_jpeg());
}

#[test]
fn the_first_pdf_page_size_becomes_the_docx_page_size() {
    let directory = tempfile::tempdir().expect("fixture directory");
    let content = "q 100 0 0 100 72 500 cm /Im1 Do Q";
    for (name, media_box, width, height) in [
        ("a4.pdf", "0 0 595.28 841.89", 11905, 16837),
        ("tiny.pdf", "0 0 100 100", 12240, 15840),
        ("huge.pdf", "0 0 5000 5000", 12240, 15840),
    ] {
        let source = write_sized_jpeg_pdf(&directory, name, media_box, content);
        let converted = output(&directory, &format!("{name}.docx"));
        pdf_to_docx(&source, &converted, &ConversionCancellation::new()).expect("PDF converts");
        let xml = document_xml_of_docx(&converted);
        assert_eq!(attribute_of(&xml, "w:pgSz", "w:w"), width, "{name}");
        assert_eq!(attribute_of(&xml, "w:pgSz", "w:h"), height, "{name}");
    }
}
