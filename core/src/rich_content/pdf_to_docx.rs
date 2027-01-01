// Semantic PDF-to-DOCX workflow.

use std::path::Path;

use serde::Serialize;
use thiserror::Error;

use crate::cancel::ConversionCancellation;
use crate::convert::OnExisting;
use crate::document_security::{ProcessingLimits, SafetyCode, SafetyError, WorkControl};

use super::docx_write::{
    document_relationship_count, paragraph_xml_events, table_xml_events_outside_paragraphs,
    write_docx_with_control, IMAGE_XML_EVENTS, ONE_SECTION_DOCUMENT_XML_EVENTS,
    PAGE_BREAK_XML_EVENTS,
};
use super::pdf::read_pdf_with_control;
use super::pdf_drawings::drawings_left_out;
use super::reasons::PdfReason;
use super::{
    remove_photo_details, CanvasSize, Diagnostic, DiagnosticAction, DiagnosticCode,
    DiagnosticLocation, DiagnosticSeverity, Document, DocumentBlock, DocumentPage,
    DocumentPageContent, DocumentSection, FidelityImpact, Image, PageElementContent, Paragraph,
    ParagraphStyle, PdfReadError, Run, SimpleTable,
};

mod budget;
mod reflow;
mod text;

#[cfg(test)]
mod block_limit_tests;
#[cfg(test)]
mod budget_ceilings_tests;
#[cfg(test)]
mod relationships_tests;
#[cfg(test)]
mod xml_events_tests;

use self::budget::ReflowBudget;
use self::reflow::fallback_label;
use self::reflow::reflow_document;
pub(crate) use self::text::read_pdf_for_plain_text;

const MIB: usize = 1024 * 1024;
const MAX_REFLOWED_TEXT_BYTES: usize = 8 * MIB;
const MAX_REFLOWED_BLOCKS: usize = 50_000;
const MAX_REFLOWED_TABLE_CELLS: usize = 100_000;
const MAX_REFLOWED_DOCUMENT_XML_BYTES: usize = 48 * MIB;

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PdfToDocxReport {
    pub input_bytes: u64,
    pub output_bytes: u64,
    pub pages: usize,
    pub fallback_pages: usize,
    pub fidelity: PdfToDocxFidelity,
    pub diagnostics: Vec<Diagnostic>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PdfToDocxProgress {
    pub stage: PdfToDocxStage,
    pub completed_pages: usize,
    pub total_pages: Option<usize>,
}

impl PdfToDocxProgress {
    pub fn fraction(self) -> Option<f64> {
        match (self.stage, self.total_pages) {
            (PdfToDocxStage::Complete, _) => Some(1.0),
            (PdfToDocxStage::Reflowing, Some(total)) if total > 0 => {
                Some((self.completed_pages as f64 / (total + 1) as f64).min(1.0))
            }
            (PdfToDocxStage::Writing, Some(total)) if total > 0 => {
                Some((total as f64 / (total + 1) as f64).min(1.0))
            }
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts-export", ts(rename_all = "kebab-case"))]
pub enum PdfToDocxStage {
    Reading,
    Reflowing,
    Writing,
    Complete,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts-export", ts(rename_all = "kebab-case"))]
pub enum PdfToDocxFidelity {
    ReflowedEditable,
}

#[derive(Debug, Error)]
pub enum PdfToDocxError {
    #[error(transparent)]
    Pdf(#[from] PdfReadError),
    #[error(transparent)]
    Docx(#[from] super::DocxWriteError),
    #[error("PDF-to-DOCX conversion was refused ({code} at {stage}): {message}")]
    Refused {
        code: &'static str,
        stage: &'static str,
        message: String,
    },
}

impl PdfToDocxError {
    pub const fn kind(&self) -> &'static str {
        match self {
            Self::Pdf(error) => error.kind(),
            Self::Docx(error) => error.kind(),
            Self::Refused { code, .. } => code,
        }
    }

    pub const fn stage(&self) -> &'static str {
        match self {
            Self::Pdf(PdfReadError::Io { .. }) => "pdf-read",
            Self::Pdf(PdfReadError::Refused { stage, .. }) => stage,
            Self::Docx(
                super::DocxWriteError::Io { .. } | super::DocxWriteError::TempUnusable { .. },
            ) => "docx-write",
            Self::Docx(super::DocxWriteError::Refused { stage, .. }) => stage,
            Self::Refused { stage, .. } => stage,
        }
    }

    fn safety(error: SafetyError) -> Self {
        Self::Refused {
            code: error.code().as_str(),
            stage: error.stage(),
            message: error.detail().to_owned(),
        }
    }
}

pub fn pdf_to_docx(
    input: &Path,
    output: &Path,
    cancellation: &ConversionCancellation,
) -> Result<PdfToDocxReport, PdfToDocxError> {
    pdf_to_docx_with_progress(input, output, cancellation, |_| {})
}

pub fn pdf_to_docx_with_progress(
    input: &Path,
    output: &Path,
    cancellation: &ConversionCancellation,
    progress: impl FnMut(PdfToDocxProgress),
) -> Result<PdfToDocxReport, PdfToDocxError> {
    pdf_to_docx_on_existing(
        input,
        output,
        OnExisting::Replace,
        false,
        false,
        false,
        cancellation,
        progress,
    )
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn pdf_to_docx_on_existing(
    input: &Path,
    output: &Path,
    on_existing: OnExisting,
    fail_on_loss: bool,
    verify: bool,
    strip_metadata: bool,
    cancellation: &ConversionCancellation,
    progress: impl FnMut(PdfToDocxProgress),
) -> Result<PdfToDocxReport, PdfToDocxError> {
    pdf_to_docx_within(
        input,
        output,
        on_existing,
        fail_on_loss,
        verify,
        strip_metadata,
        cancellation,
        progress,
        MAX_REFLOWED_BLOCKS,
    )
}

#[allow(clippy::too_many_arguments)]
fn pdf_to_docx_within(
    input: &Path,
    output: &Path,
    on_existing: OnExisting,
    fail_on_loss: bool,
    verify: bool,
    strip_metadata: bool,
    cancellation: &ConversionCancellation,
    mut progress: impl FnMut(PdfToDocxProgress),
    max_blocks: usize,
) -> Result<PdfToDocxReport, PdfToDocxError> {
    if resolves_to_same_file(input, output) {
        return Err(PdfToDocxError::Refused {
            code: "invalid-output",
            stage: "output-path",
            message: "the PDF input and DOCX output must name different files".into(),
        });
    }

    let control = WorkControl::with_default_deadline(cancellation.token().clone());
    control.checkpoint().map_err(PdfToDocxError::safety)?;
    progress(PdfToDocxProgress {
        stage: PdfToDocxStage::Reading,
        completed_pages: 0,
        total_pages: None,
    });
    let mut budget = ReflowBudget::new(&Document::default())?;
    budget.max_blocks = max_blocks;
    let mut first_page = true;
    let imported = read_pdf_with_control(input, &control, &mut |page| {
        budget
            .page(page, !std::mem::take(&mut first_page))
            .map_err(|error| match error {
                PdfToDocxError::Refused { message, .. } => {
                    SafetyError::new(SafetyCode::LimitExceeded, "reflow", message)
                }
                error => SafetyError::new(SafetyCode::LimitExceeded, "reflow", error.to_string()),
            })
    })?;
    ReflowBudget::new(&imported.document)?;
    let pages = imported.pages;
    progress(PdfToDocxProgress {
        stage: PdfToDocxStage::Reflowing,
        completed_pages: 0,
        total_pages: Some(pages),
    });
    let mut source = imported.document;
    source
        .diagnostics
        .extend(drawings_left_out(&imported.drawn_pages));
    let (mut document, fallback_pages, page_size) =
        reflow_document(source, &control, &mut progress)?;
    if strip_metadata {
        remove_photo_details(&mut document.media);
    }
    control.checkpoint().map_err(PdfToDocxError::safety)?;
    if fail_on_loss {
        let kinds = super::diagnostics::loss_kinds(&document.diagnostics);
        if !kinds.is_empty() {
            return Err(PdfToDocxError::Refused {
                code: "fidelity-loss",
                stage: "diagnostics",
                message: kinds.join(", "),
            });
        }
    }
    progress(PdfToDocxProgress {
        stage: PdfToDocxStage::Writing,
        completed_pages: pages,
        total_pages: Some(pages),
    });
    let written =
        write_docx_with_control(&document, output, &control, on_existing, page_size, verify)?;
    progress(PdfToDocxProgress {
        stage: PdfToDocxStage::Complete,
        completed_pages: pages,
        total_pages: Some(pages),
    });

    Ok(PdfToDocxReport {
        input_bytes: imported.input_bytes,
        output_bytes: written.output_bytes,
        pages,
        fallback_pages,
        fidelity: PdfToDocxFidelity::ReflowedEditable,
        diagnostics: written.diagnostics,
    })
}

fn resolves_to_same_file(input: &Path, output: &Path) -> bool {
    if let (Ok(input), Ok(output)) = (input.canonicalize(), output.canonicalize()) {
        return input == output;
    }
    match (std::path::absolute(input), std::path::absolute(output)) {
        (Ok(input), Ok(output)) => input == output,
        _ => false,
    }
}
