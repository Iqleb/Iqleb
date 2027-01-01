use std::path::Path;

use super::Inspection;
use crate::format::{Family, InputFormat};
use crate::note::{split_notes, Note, NoteDetail, NoteKind};
use crate::rich_content::{inspect_odp, inspect_pptx, OdpReadError, PptxReadError};
use crate::IqlebError;

pub(super) fn inspect_presentation(
    input: &Path,
    format: InputFormat,
) -> Result<Inspection, IqlebError> {
    let refused = |path, code, stage, message| IqlebError::DocumentRefused {
        path,
        code,
        stage,
        message,
    };
    let presentation = if format == InputFormat::Odp {
        inspect_odp(input).map_err(|error| match error {
            OdpReadError::Io { path, source } => IqlebError::Io { path, source },
            OdpReadError::Refused {
                path,
                code,
                stage,
                message,
            } => refused(path, code, stage, message),
        })?
    } else {
        inspect_pptx(input).map_err(|error| match error {
            PptxReadError::Io { path, source } => IqlebError::Io { path, source },
            PptxReadError::Refused {
                path,
                code,
                stage,
                message,
            } => refused(path, code, stage, message),
        })?
    };
    let (notes, note_details) = split_notes([Note::new(
        if format == InputFormat::Odp {
            "Beta, read-only ODP inspection; convert the deck to PDF to render it (--to pdf on the command line)."
        } else {
            "Beta, read-only PPTX inspection; convert the deck to PDF to render it (--to pdf on the command line)."
        },
        NoteDetail::new(NoteKind::DocumentScope),
    )]);
    Ok(Inspection {
        notes,
        note_details,
        presentation: Some(presentation),
        ..Inspection::empty(format, Family::Presentation)
    })
}
