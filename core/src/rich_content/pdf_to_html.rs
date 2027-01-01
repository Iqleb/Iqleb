use std::path::Path;

use crate::cancel::ConversionCancellation;
use crate::document_security::{SafetyError, WorkControl};

use super::pdf::read_pdf_with_control;
use super::pdf_drawings::{drawings_left_out, omitted};
use super::reasons::PdfReason;
use super::{
    Diagnostic, DiagnosticAction, DiagnosticCode, DiagnosticLocation, DiagnosticSeverity, Document,
    DocumentBlock, DocumentPageContent, DocumentSection, FidelityImpact, PageElementContent,
    PdfToDocxError, PdfToDocxProgress, PdfToDocxStage,
};

const MAX_LISTED_PAGES: usize = 50;

pub(crate) struct PdfReflowImport {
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

pub(super) fn image_only_pages_omitted(pages: &[u32]) -> Option<Diagnostic> {
    let first = *pages.first()?;
    let (noun, verb) = if pages.len() == 1 {
        ("page", "was")
    } else {
        ("pages", "were")
    };
    let listed = page_list(pages);
    Some(omitted(
        "image-only PDF page",
        Some(first),
        format!(
            "{} image-only PDF {noun} (page {listed}) had no text and {verb} omitted; Iqleb does not run OCR.",
            pages.len()
        ),
        PdfReason::ImageOnlyPageOmitted
            .reason()
            .with("count", pages.len())
            .with("pages", listed),
    ))
}

fn page_list(pages: &[u32]) -> String {
    let mut listed: Vec<String> = pages
        .iter()
        .take(MAX_LISTED_PAGES)
        .map(u32::to_string)
        .collect();
    if pages.len() > MAX_LISTED_PAGES {
        listed.push(format!("and {} more", pages.len() - MAX_LISTED_PAGES));
    }
    listed.join(", ")
}

pub(crate) fn read_pdf_for_html(
    input: &Path,
    cancellation: &ConversionCancellation,
    progress: impl FnMut(PdfToDocxProgress),
) -> Result<PdfReflowImport, PdfToDocxError> {
    read_pdf_reflowed(input, cancellation, progress, "HTML")
}

pub(crate) fn read_pdf_for_epub(
    input: &Path,
    cancellation: &ConversionCancellation,
    progress: impl FnMut(PdfToDocxProgress),
) -> Result<PdfReflowImport, PdfToDocxError> {
    read_pdf_reflowed(input, cancellation, progress, "EPUB")
}

fn read_pdf_reflowed(
    input: &Path,
    cancellation: &ConversionCancellation,
    mut progress: impl FnMut(PdfToDocxProgress),
    target: &str,
) -> Result<PdfReflowImport, PdfToDocxError> {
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
            message: format!("the PDF has no pages to convert into {target}"),
        });
    }

    let mut blocks = Vec::new();
    let mut image_only_pages = Vec::new();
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
                        PageElementContent::Image(image) => {
                            blocks.push(DocumentBlock::Image(image));
                        }
                    }
                }
            }
            DocumentPageContent::ImageFallback(_) => image_only_pages.push(page.number),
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
            message: format!("the PDF has no text to convert into {target}; its pages hold only images or drawings, and Iqleb does not run OCR"),
        });
    }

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
        message: format!("PDF page geometry was converted into reflowed {target}: columns, page numbers, headers, footers, coordinates, font sizes and rendered pagination are not reproduced, and each text line becomes its own paragraph."),
        reason: None,
    });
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
                "the PDF-to-{target} reflow result violates the document model: {error:?}"
            ),
        })?;
    Ok(PdfReflowImport {
        document,
        input_bytes: imported.input_bytes,
        pages,
        image_only_pages: image_only_pages.len(),
    })
}
