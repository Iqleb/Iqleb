use std::path::Path;

use crate::detail::Ours;
use crate::progress::Progress;
use crate::rich_content::{
    DocxReadError, DocxWriteError, EpubReadError, EpubWriteError, Fb2ReadError, HtmlFileReadError,
    HtmlReadError, HtmlWriteError, MarkdownFileReadError, MarkdownWriteError, NotebookReadError,
    OdtReadError, OdtWriteError, PdfReadError, PdfToDocxError, PdfToDocxProgress, PdfToDocxStage,
    PlainTextWriteError, RtfFileReadError, RtfdReadError, TextClippingReadError,
};
use crate::IqlebError;

pub(super) fn document_progress(snapshot: PdfToDocxProgress, total_bytes: u64) -> Progress {
    let total_pages = snapshot.total_pages.map(|pages| pages as u64 + 1);
    let rows = match snapshot.stage {
        PdfToDocxStage::Complete => total_pages.unwrap_or(1),
        _ => snapshot.completed_pages as u64,
    };
    Progress {
        rows,
        bytes_read: None,
        total_bytes,
        total_rows: total_pages,
    }
}

pub(super) fn map_pdf_to_docx_error(
    input: &Path,
    output: &Path,
    error: PdfToDocxError,
) -> IqlebError {
    match error {
        PdfToDocxError::Pdf(PdfReadError::Io { path, source }) => IqlebError::Io { path, source },
        PdfToDocxError::Pdf(PdfReadError::Refused {
            path,
            code,
            stage,
            message,
        }) => IqlebError::DocumentRefused {
            path,
            code,
            stage,
            message,
        },
        PdfToDocxError::Docx(error) => map_docx_write_error(input, output, error),
        PdfToDocxError::Refused {
            code: "fidelity-loss",
            message,
            ..
        } => IqlebError::FidelityLoss {
            output: output.display().to_string(),
            kinds: message,
            advice: String::new(),
        },
        PdfToDocxError::Refused {
            code,
            stage,
            message,
        } => IqlebError::DocumentRefused {
            path: input.display().to_string(),
            code,
            stage,
            message,
        },
    }
}

pub(crate) fn map_markdown_read_error(input: &Path, error: MarkdownFileReadError) -> IqlebError {
    match error {
        MarkdownFileReadError::Io { path, source } => IqlebError::Io { path, source },
        MarkdownFileReadError::Markdown(error) => IqlebError::DocumentRefused {
            path: input.display().to_string(),
            code: error.kind(),
            stage: "markdown-read",
            message: error.to_string(),
        },
    }
}

pub(crate) fn map_html_read_error(input: &Path, error: HtmlFileReadError) -> IqlebError {
    match error {
        HtmlFileReadError::Io { path, source } => IqlebError::Io { path, source },
        HtmlFileReadError::Html(HtmlReadError::Cancelled) => {
            crate::cancel::cancelled(input, crate::cancel::DECODE)
        }
        HtmlFileReadError::Html(error) => IqlebError::DocumentRefused {
            path: input.display().to_string(),
            code: error.kind(),
            stage: "html-read",
            message: error.to_string(),
        },
    }
}

pub(crate) fn map_rtf_read_error(input: &Path, error: RtfFileReadError) -> IqlebError {
    match error {
        RtfFileReadError::Io { path, source } => IqlebError::Io { path, source },
        RtfFileReadError::Memory(error) => *error,
        RtfFileReadError::Rtf(error) => IqlebError::DocumentRefused {
            path: input.display().to_string(),
            code: error.kind(),
            stage: "rtf-read",
            message: error.to_string(),
        },
    }
}

pub(crate) fn map_rtfd_read_error(input: &Path, error: RtfdReadError) -> IqlebError {
    match error {
        RtfdReadError::Io { path, source } => IqlebError::Io { path, source },
        RtfdReadError::Memory(error) => *error,
        error => IqlebError::DocumentRefused {
            path: input.display().to_string(),
            code: error.kind(),
            stage: "rtfd-read",
            message: error.to_string(),
        },
    }
}

pub(crate) fn map_text_clipping_read_error(
    input: &Path,
    error: TextClippingReadError,
) -> IqlebError {
    match error {
        TextClippingReadError::Io { path, source } => IqlebError::Io { path, source },
        TextClippingReadError::Memory(error) => *error,
        error => IqlebError::DocumentRefused {
            path: input.display().to_string(),
            code: error.kind(),
            stage: "text-clipping-read",
            message: error.to_string(),
        },
    }
}

pub(super) fn map_epub_read_error(error: EpubReadError) -> IqlebError {
    match error {
        EpubReadError::Io { path, source } => IqlebError::Io { path, source },
        EpubReadError::Refused {
            path,
            code: "io",
            message,
            ..
        } if crate::error::ends_with_out_of_descriptors(&message) => {
            IqlebError::read(Path::new(&path), message)
        }
        EpubReadError::Refused {
            path,
            code,
            stage,
            message,
        } => IqlebError::DocumentRefused {
            path,
            code,
            stage,
            message,
        },
    }
}

pub(crate) fn map_fb2_read_error(error: Fb2ReadError) -> IqlebError {
    match error {
        Fb2ReadError::Io { path, source } => IqlebError::Io { path, source },
        Fb2ReadError::Refused {
            path,
            code,
            stage,
            message,
        } => IqlebError::DocumentRefused {
            path,
            code,
            stage,
            message,
        },
    }
}

pub(crate) fn map_notebook_read_error(error: NotebookReadError) -> IqlebError {
    match error {
        NotebookReadError::Io { path, source } => IqlebError::Io { path, source },
        NotebookReadError::Refused {
            path,
            code,
            stage,
            message,
        } => IqlebError::DocumentRefused {
            path,
            code,
            stage,
            message,
        },
    }
}

pub(super) fn map_docx_read_error(error: DocxReadError) -> IqlebError {
    match error {
        DocxReadError::Io { path, source } => IqlebError::Io { path, source },
        DocxReadError::Refused {
            path,
            code: "io",
            message,
            ..
        } if crate::error::ends_with_out_of_descriptors(&message) => {
            IqlebError::read(Path::new(&path), message)
        }
        DocxReadError::Refused {
            path,
            code,
            stage,
            message,
        } => IqlebError::DocumentRefused {
            path,
            code,
            stage,
            message,
        },
    }
}

fn staging_unusable(cause: String) -> IqlebError {
    IqlebError::temp_unusable("the staged DOCX package", cause)
}

fn docx_write_refusal_path(code: &str, input: &Path, output: &Path) -> String {
    let named = if code == "io" { output } else { input };
    named.display().to_string()
}

pub(super) fn map_docx_write_error(
    input: &Path,
    output: &Path,
    error: DocxWriteError,
) -> IqlebError {
    match error {
        DocxWriteError::Io { path, source } => IqlebError::write_error(Path::new(&path), source),
        DocxWriteError::TempUnusable { cause } => staging_unusable(cause),
        DocxWriteError::Refused {
            code: "io",
            message,
            ..
        } if crate::error::ends_with_out_of_descriptors(&message) => {
            IqlebError::write_ours(output, Ours::OutputOpenFileLimit { message })
        }
        DocxWriteError::Refused {
            code,
            stage,
            message,
        } => IqlebError::DocumentRefused {
            path: docx_write_refusal_path(code, input, output),
            code,
            stage,
            message,
        },
    }
}

pub(super) fn map_plain_text_write_error(output: &Path, error: PlainTextWriteError) -> IqlebError {
    IqlebError::DocumentRefused {
        path: output.display().to_string(),
        code: error.kind(),
        stage: "plain-text-write",
        message: error.to_string(),
    }
}

pub(super) fn map_markdown_write_error(output: &Path, error: MarkdownWriteError) -> IqlebError {
    IqlebError::DocumentRefused {
        path: output.display().to_string(),
        code: error.kind(),
        stage: "markdown-write",
        message: error.to_string(),
    }
}

pub(super) fn map_html_write_error(output: &Path, error: HtmlWriteError) -> IqlebError {
    IqlebError::DocumentRefused {
        path: output.display().to_string(),
        code: error.kind(),
        stage: "html-write",
        message: error.to_string(),
    }
}

pub(super) fn map_epub_write_error(output: &Path, error: EpubWriteError) -> IqlebError {
    if matches!(error, EpubWriteError::Cancelled) {
        return crate::cancel::cancelled(output, "epub-write");
    }
    IqlebError::DocumentRefused {
        path: output.display().to_string(),
        code: error.kind(),
        stage: "epub-write",
        message: error.to_string(),
    }
}

pub(crate) fn map_odt_read_error(error: OdtReadError) -> IqlebError {
    match error {
        OdtReadError::Io { path, source } => IqlebError::Io { path, source },
        OdtReadError::Refused {
            path,
            code,
            stage,
            message,
        } => IqlebError::DocumentRefused {
            path,
            code,
            stage,
            message,
        },
    }
}

pub(super) fn map_odt_write_error(output: &Path, error: OdtWriteError) -> IqlebError {
    if matches!(error, OdtWriteError::Cancelled) {
        return crate::cancel::cancelled(output, "odt-write");
    }
    IqlebError::DocumentRefused {
        path: output.display().to_string(),
        code: error.kind(),
        stage: "odt-write",
        message: error.to_string(),
    }
}
