use super::super::pdf_to_html::image_only_pages_omitted;
use super::*;

pub(crate) struct PdfTextImport {
    pub(crate) document: Document,
    pub(crate) input_bytes: u64,
    pub(crate) pages: usize,
    pub(crate) image_only_pages: usize,
}

pub(crate) fn read_pdf_for_plain_text(
    input: &Path,
    cancellation: &ConversionCancellation,
    mut progress: impl FnMut(PdfToDocxProgress),
) -> Result<PdfTextImport, PdfToDocxError> {
    let control = WorkControl::with_default_deadline(cancellation.token().clone());
    control.checkpoint().map_err(PdfToDocxError::safety)?;
    progress(PdfToDocxProgress {
        stage: PdfToDocxStage::Reading,
        completed_pages: 0,
        total_pages: None,
    });
    let imported = read_pdf_with_control(input, &control, &mut |_| Ok(()))?;
    let pages = imported.pages;
    let mut document = imported.document;
    let source_pages = std::mem::take(&mut document.pages);
    document.media.clear();
    document.diagnostics.retain(|diagnostic| {
        diagnostic.action != DiagnosticAction::Rasterized
            || diagnostic.fidelity_impact != FidelityImpact::NonEditableFallback
    });

    let mut blocks = Vec::new();
    let mut textless_pages = Vec::new();
    let mut image_only_pages = Vec::new();
    let mut omitted_images = 0usize;
    for (index, page) in source_pages.into_iter().enumerate() {
        control.checkpoint().map_err(PdfToDocxError::safety)?;
        match page.content {
            DocumentPageContent::Semantic(mut elements) => {
                let before = blocks.len();
                elements.sort_by_key(|element| element.reading_order);
                for element in elements {
                    match element.content {
                        PageElementContent::Paragraph(paragraph) if has_text(&paragraph) => {
                            blocks.push(DocumentBlock::Paragraph(paragraph));
                        }
                        PageElementContent::Table(table) if table_has_text(&table) => {
                            blocks.push(DocumentBlock::Table(table));
                        }
                        PageElementContent::Image(_) => omitted_images += 1,
                        _ => {}
                    }
                }
                if blocks.len() == before {
                    textless_pages.push(page.number);
                }
            }
            DocumentPageContent::ImageFallback(_) => image_only_pages.push(page.number),
        }
        progress(PdfToDocxProgress {
            stage: PdfToDocxStage::Reflowing,
            completed_pages: index + 1,
            total_pages: Some(pages),
        });
    }
    if blocks.is_empty() {
        return Err(PdfToDocxError::Refused {
            code: "unsupported-content",
            stage: "pdf-text",
            message: "no page of the PDF has text, so there is nothing to write; Iqleb does not offer OCR, so scanned and image-only pages cannot be read as text".into(),
        });
    }

    document
        .diagnostics
        .extend(image_only_pages_omitted(&image_only_pages));
    document
        .diagnostics
        .extend(drawings_left_out(&imported.drawn_pages));
    for page in textless_pages {
        document.diagnostics.push(Diagnostic {
            code: DiagnosticCode::UnsupportedContent,
            severity: DiagnosticSeverity::Warning,
            location: DiagnosticLocation {
                page: Some(page),
                ..DiagnosticLocation::default()
            },
            construct: "page without text".into(),
            action: DiagnosticAction::Omitted,
            fidelity_impact: FidelityImpact::PartialContent,
            message: format!("PDF page {page} has no text (an image or a scan) and contributes nothing to the plain-text output; Iqleb does not offer OCR."),
            reason: None,
        });
    }
    if omitted_images > 0 {
        document.diagnostics.push(Diagnostic {
            code: DiagnosticCode::UnsupportedContent,
            severity: DiagnosticSeverity::Warning,
            location: DiagnosticLocation::default(),
            construct: "PDF images".into(),
            action: DiagnosticAction::Omitted,
            fidelity_impact: FidelityImpact::PartialContent,
            message: format!("{omitted_images} PDF images were left out of the plain-text output."),
            reason: None,
        });
    }
    document.sections = vec![DocumentSection {
        blocks,
        ..DocumentSection::default()
    }];
    Ok(PdfTextImport {
        document,
        input_bytes: imported.input_bytes,
        pages,
        image_only_pages: image_only_pages.len(),
    })
}

fn has_text(paragraph: &Paragraph) -> bool {
    paragraph.runs.iter().any(|run| !run.text.trim().is_empty())
}

fn table_has_text(table: &SimpleTable) -> bool {
    table.rows.iter().any(|row| {
        row.cells
            .iter()
            .any(|cell| cell.paragraphs.iter().any(has_text))
    })
}
