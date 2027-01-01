use std::path::Path;

use crate::cancel::ConversionCancellation;
use crate::document_security::{SafetyError, WorkControl};

use super::pdf::read_pdf_with_control;
use super::pdf_drawings::{drawings_left_out, omitted};
use super::pdf_to_html::image_only_pages_omitted;
use super::reasons::{MarkdownReason, PdfReason};
use super::{
    Diagnostic, DiagnosticAction, DiagnosticCode, DiagnosticLocation, DiagnosticSeverity, Document,
    DocumentBlock, DocumentPageContent, DocumentSection, FidelityImpact, PageElementContent,
    PdfToDocxError, PdfToDocxProgress, PdfToDocxStage,
};

pub(crate) struct PdfMarkdownImport {
    pub document: Document,
    pub input_bytes: u64,
    pub pages: usize,
    pub image_only_pages: usize,
}

fn refused(error: SafetyError) -> PdfToDocxError {
    PdfToDocxError::Refused {
        code: error.code().as_str(),
        stage: error.stage(),
        message: error.detail().to_owned(),
    }
}

pub(crate) fn read_pdf_for_markdown(
    input: &Path,
    cancellation: &ConversionCancellation,
    mut progress: impl FnMut(PdfToDocxProgress),
) -> Result<PdfMarkdownImport, PdfToDocxError> {
    let control = WorkControl::with_default_deadline(cancellation.token().clone());
    control.checkpoint().map_err(refused)?;
    progress(PdfToDocxProgress {
        stage: PdfToDocxStage::Reading,
        completed_pages: 0,
        total_pages: None,
    });
    let imported = read_pdf_with_control(input, &control, &mut |_| Ok(()))?;
    let pages = imported.pages;
    let mut document = imported.document;
    let page_contents = std::mem::take(&mut document.pages);
    if page_contents.is_empty() {
        return Err(PdfToDocxError::Refused {
            code: "unsupported-content",
            stage: "reflow",
            message: "the PDF has no pages to convert into Markdown".into(),
        });
    }

    let mut blocks = Vec::new();
    let mut image_only_pages = Vec::new();
    let mut images = 0usize;
    let mut text_blocks = 0usize;
    let page_count = page_contents.len();
    for (index, page) in page_contents.into_iter().enumerate() {
        control.checkpoint().map_err(refused)?;
        match page.content {
            DocumentPageContent::Semantic(mut elements) => {
                elements.sort_by_key(|element| element.reading_order);
                for element in elements {
                    match element.content {
                        PageElementContent::Paragraph(paragraph) => {
                            text_blocks += 1;
                            blocks.push(DocumentBlock::Paragraph(paragraph));
                        }
                        PageElementContent::Table(table) => {
                            text_blocks += 1;
                            blocks.push(DocumentBlock::Table(table));
                        }
                        PageElementContent::Image(_) => images += 1,
                    }
                }
            }
            DocumentPageContent::ImageFallback(_) => image_only_pages.push(page.number),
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

    if text_blocks == 0 {
        return Err(PdfToDocxError::Refused {
            code: "unsupported-content",
            stage: "reflow",
            message: "the PDF has no text to convert into Markdown; its pages hold only images or drawings, and Iqleb does not run OCR".into(),
        });
    }

    document.media.clear();
    document.diagnostics.retain(|diagnostic| {
        diagnostic.reason.as_ref().map(|reason| reason.id.as_str())
            != Some(PdfReason::ImageOnlyPagePreserved.id())
    });
    document.sections = vec![DocumentSection {
        blocks,
        ..DocumentSection::default()
    }];
    document.diagnostics.push(Diagnostic {
        code: DiagnosticCode::FidelityLoss,
        severity: DiagnosticSeverity::Warning,
        location: DiagnosticLocation::default(),
        construct: "PDF fixed-page geometry".into(),
        action: DiagnosticAction::Flattened,
        fidelity_impact: FidelityImpact::PartialContent,
        message: "PDF page geometry was converted into reflowed Markdown: each text line becomes its own paragraph, and coordinates, font sizes, and rendered pagination are not preserved.".into(),
        reason: Some(PdfReason::FixedPageGeometryReflowedMarkdown.reason()),
    });
    if images > 0 {
        document.diagnostics.push(omitted(
            "image block",
            None,
            format!(
                "{images} PDF {} omitted because Markdown image serialization is outside the declared local-media subset.",
                if images == 1 { "image was" } else { "images were" }
            ),
            MarkdownReason::ImageNotWritten.reason(),
        ));
    }
    document
        .diagnostics
        .extend(image_only_pages_omitted(&image_only_pages));
    document
        .diagnostics
        .extend(drawings_left_out(&imported.drawn_pages));
    document
        .validate()
        .map_err(|error| PdfToDocxError::Refused {
            code: "invalid-model",
            stage: "reflow",
            message: format!(
                "the PDF-to-Markdown reflow result violates the document model: {error:?}"
            ),
        })?;
    Ok(PdfMarkdownImport {
        document,
        input_bytes: imported.input_bytes,
        pages,
        image_only_pages: image_only_pages.len(),
    })
}
