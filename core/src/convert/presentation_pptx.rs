use std::path::Path;

use super::pdf_pptx::map_pptx_write_error;
use super::presentation::{read_deck, slide_list};
use super::{
    check_output_compression, check_output_is_not_input, preflight_output_directory,
    ConvertOptions, ConvertReport, DocumentConversionFidelity, DocumentConversionReport,
    OnExisting,
};
use crate::cancel::{self, ConversionCancellation};
use crate::document_security::WorkControl;
use crate::format::{InputFormat, OutputFormat};
use crate::note::split_notes;
use crate::progress::Progress;
use crate::rich_content::{
    remove_photo_details, write_pptx_with_control, PptxWriteLimits, Presentation,
};
use crate::{IqlebError, Note, NoteDetail, NoteKind};

const OBJECT_TOKENS: [&str; 9] = [
    "chart",
    "smartart",
    "ole-object",
    "media",
    "ink",
    "3d-model",
    "metafile",
    "picture-format",
    "other",
];

pub(super) fn run_presentation_to_pptx(
    input: &Path,
    output: &Path,
    format: InputFormat,
    options: &ConvertOptions,
    on_existing: OnExisting,
    cancellation: &ConversionCancellation,
    progress: &mut dyn FnMut(Progress),
) -> Result<ConvertReport, IqlebError> {
    if options.verify_values {
        return Err(IqlebError::write_output_refused(
            output,
            "verification is not available for PPTX output",
        ));
    }
    check_output_compression(output, OutputFormat::Pptx)?;
    check_output_is_not_input(input, output, format)?;
    let input_bytes = std::fs::metadata(input)
        .map_err(|error| IqlebError::io(input, error))?
        .len();
    preflight_output_directory(output)?;
    cancellation.checkpoint(input, cancel::DISCOVERY)?;
    let control = WorkControl::with_default_deadline(cancellation.token().clone());
    let mut presentation = read_deck(input, format, &control)?;
    if options.image.strip_metadata() {
        remove_photo_details(&mut presentation.media);
    }
    cancellation.checkpoint(input, cancel::PLANNING)?;
    let slides = presentation.slides.len();
    let report_progress = |done: usize| Progress {
        rows: done as u64,
        bytes_read: None,
        total_bytes: input_bytes,
        total_rows: Some(slides as u64),
    };
    progress(report_progress(0));
    let notes = crate::note::settle(report_notes(&presentation));
    if options.fail_on_loss {
        crate::note::refuse_loss(&notes, output)?;
    }
    let written = write_pptx_with_control(
        &presentation,
        output,
        &control,
        on_existing,
        &PptxWriteLimits::default(),
        &mut |done| progress(report_progress(done)),
    )
    .map_err(|error| map_pptx_write_error(input, output, error))?;
    let (notes, note_details) = split_notes(notes);
    Ok(ConvertReport {
        sheets: Vec::new(),
        verification: None,
        image: None,
        rows: slides as u64,
        input_bytes,
        output_bytes: written.output_bytes,
        notes,
        note_details,
        document: Some(DocumentConversionReport {
            pages: Some(slides),
            fallback_pages: 0,
            fidelity: DocumentConversionFidelity::SlidePages,
            diagnostics: written.diagnostics,
        }),
    })
}

fn report_notes(presentation: &Presentation) -> Vec<Note> {
    let mut objects: Vec<(String, Vec<usize>)> = Vec::new();
    let mut other: Vec<(String, Vec<usize>)> = Vec::new();
    for diagnostic in &presentation.diagnostics {
        let Some(slide) = diagnostic.location.slide else {
            continue;
        };
        let target = if OBJECT_TOKENS.contains(&diagnostic.construct.as_str()) {
            &mut objects
        } else {
            &mut other
        };
        match target
            .iter_mut()
            .find(|(construct, _)| *construct == diagnostic.construct)
        {
            Some((_, slides)) => slides.push(slide as usize),
            None => target.push((diagnostic.construct.clone(), vec![slide as usize])),
        }
    }
    let notes_slides: Vec<usize> = presentation
        .slides
        .iter()
        .enumerate()
        .filter(|(_, slide)| !slide.notes.is_empty())
        .map(|(index, _)| index + 1)
        .collect();
    if !notes_slides.is_empty() {
        other.push(("speaker notes".to_owned(), notes_slides));
    }
    let listed = |entries: &[(String, Vec<usize>)]| {
        entries
            .iter()
            .map(|(construct, slides)| format!("{construct} on {}", slide_list(slides)))
            .collect::<Vec<_>>()
            .join("; ")
    };
    let mut notes = Vec::new();
    if !objects.is_empty() {
        notes.push(Note::new(
            format!(
                "Objects Iqleb cannot write were left out of the PPTX: {}.",
                listed(&objects)
            ),
            NoteDetail {
                count: Some(objects.len() as u64),
                ..NoteDetail::new(NoteKind::SlideObjectsUnsupported)
            },
        ));
    }
    if !other.is_empty() {
        notes.push(Note::new(
            format!("Not written to the PPTX: {}.", listed(&other)),
            NoteDetail {
                count: Some(other.len() as u64),
                ..NoteDetail::new(NoteKind::SlideContentNotDrawn)
            },
        ));
    }
    notes
}
