use super::*;

pub(super) fn reflow_document(
    mut document: Document,
    control: &WorkControl,
    progress: &mut impl FnMut(PdfToDocxProgress),
) -> Result<(Document, usize, Option<CanvasSize>), PdfToDocxError> {
    let pages = std::mem::take(&mut document.pages);
    let page_size = pages.first().map(|page| match page.content {
        DocumentPageContent::ImageFallback(_) if page.rotation_degrees % 180 == 90 => CanvasSize {
            width_emu: page.canvas.height_emu,
            height_emu: page.canvas.width_emu,
        },
        _ => page.canvas,
    });
    if pages.is_empty() {
        return Err(PdfToDocxError::Refused {
            code: "unsupported-content",
            stage: "reflow",
            message: "the PDF has no pages to convert into a Word document".into(),
        });
    }

    let mut blocks = Vec::new();
    let mut fallback_pages = 0usize;
    let page_count = pages.len();
    for (index, page) in pages.into_iter().enumerate() {
        control.checkpoint().map_err(PdfToDocxError::safety)?;
        match page.content {
            DocumentPageContent::Semantic(mut elements) => {
                elements.sort_by_key(|element| element.reading_order);
                for element in elements {
                    control.checkpoint().map_err(PdfToDocxError::safety)?;
                    match element.content {
                        super::PageElementContent::Paragraph(paragraph) => {
                            blocks.push(DocumentBlock::Paragraph(paragraph));
                        }
                        super::PageElementContent::Table(table) => {
                            blocks.push(DocumentBlock::Table(table));
                        }
                        super::PageElementContent::Image(image) => {
                            blocks.push(DocumentBlock::Image(image));
                        }
                    }
                }
            }
            DocumentPageContent::ImageFallback(image) => {
                fallback_pages += 1;
                let label = fallback_label(page.number);
                blocks.push(label);
                blocks.push(DocumentBlock::Image(fallback_image(
                    page.number,
                    page.rotation_degrees,
                    image,
                )));
            }
        }
        if index + 1 != page_count {
            blocks.push(DocumentBlock::PageBreak);
        }
        progress(PdfToDocxProgress {
            stage: PdfToDocxStage::Reflowing,
            completed_pages: index + 1,
            total_pages: Some(page_count),
        });
    }

    document.sections = vec![DocumentSection {
        blocks,
        ..DocumentSection::default()
    }];
    document.diagnostics.push(
        Diagnostic {
            code: DiagnosticCode::FidelityLoss,
            severity: super::DiagnosticSeverity::Warning,
            location: DiagnosticLocation::default(),
            construct: "PDF fixed-page geometry".into(),
            action: DiagnosticAction::Flattened,
            fidelity_impact: FidelityImpact::PartialContent,
            message: "PDF page geometry was converted into reflowed Word content: each text line becomes its own paragraph, and coordinates, font sizes, and rendered pagination are not preserved.".into(),
            reason: Some(PdfReason::FixedPageGeometryReflowed.reason()),
        }
    );
    document
        .validate()
        .map_err(|error| PdfToDocxError::Refused {
            code: "invalid-model",
            stage: "reflow",
            message: format!(
                "the PDF-to-DOCX reflow result violates the document model: {error:?}"
            ),
        })?;
    Ok((document, fallback_pages, page_size))
}

pub(super) fn fallback_label(page: u32) -> DocumentBlock {
    DocumentBlock::Paragraph(Paragraph {
        style: super::ParagraphStyle::default(),
        runs: vec![Run {
            text: format!(
                "Page {page} was retained as a non-editable image because it could not be safely reconstructed as editable Word content."
            ),
            ..Run::default()
        }],
        list: None,
        continues_item: None,
    })
}

fn fallback_image(page: u32, rotation_degrees: u16, mut image: super::Image) -> super::Image {
    image.rotation_degrees = rotation_degrees;
    image.alt_text = Some(format!("Non-editable image fallback for PDF page {page}"));
    image.description =
        Some("This PDF page could not be safely reconstructed as editable Word content.".into());
    image
}
