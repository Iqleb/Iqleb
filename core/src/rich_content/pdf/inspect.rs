use super::*;

pub fn inspect_pdf(input: &Path) -> Result<PdfInspection, PdfReadError> {
    let report = read_pdf(input)?;
    let mut positioned_text = 0usize;
    let mut tables = 0usize;
    let mut images = 0usize;
    let mut image_fallback_pages = 0usize;
    let mut preview = String::new();
    for page in &report.document.pages {
        match &page.content {
            DocumentPageContent::ImageFallback(_) => image_fallback_pages += 1,
            DocumentPageContent::Semantic(elements) => {
                for element in elements {
                    match &element.content {
                        PageElementContent::Paragraph(paragraph) => {
                            positioned_text += 1;
                            for run in &paragraph.runs {
                                push_preview(&mut preview, &run.text);
                            }
                        }
                        PageElementContent::Table(table) => {
                            tables += 1;
                            for row in &table.rows {
                                for cell in &row.cells {
                                    for paragraph in &cell.paragraphs {
                                        for run in &paragraph.runs {
                                            push_preview(&mut preview, &run.text);
                                        }
                                    }
                                }
                            }
                        }
                        PageElementContent::Image(_) => images += 1,
                    }
                }
            }
        }
    }
    let (preview_blocks, preview_truncated) = document_preview_cut(&report.document, &[]);
    Ok(PdfInspection {
        pages: report.pages,
        positioned_text,
        tables,
        images,
        image_fallback_pages,
        text_preview: preview,
        pdf_tables: preview_tables(&report.document),
        preview_blocks,
        preview_truncated,
        diagnostics: report.document.diagnostics,
    })
}
