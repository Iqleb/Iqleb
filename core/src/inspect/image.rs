use super::{ImageInspection, Inspection};
use crate::format::{InputFormat, SheetSelector};
use crate::note::{split_notes, Note, NoteDetail, NoteKind};
use crate::IqlebError;
use std::path::Path;

pub(super) fn inspect_image(
    input: &Path,
    format: InputFormat,
    sheet: Option<&SheetSelector>,
) -> Result<Inspection, IqlebError> {
    let frame = match sheet {
        Some(SheetSelector::Index(i) | SheetSelector::Numeric { index: i, .. }) => Some(*i),
        _ => None,
    };
    crate::image::bind_decode_budget();
    let summary = iqleb_image::inspect_summary(input, frame)
        .map_err(|e| crate::image::map_error(input, input, e))?;
    let width = summary.width;
    let height = summary.height;
    let color_type = summary.color_type.label().to_string();
    let frames = summary.frames;

    let (notes, note_details) = split_notes((frames > 1).then(|| multi_frame_note(frames, format)));

    Ok(Inspection {
        inspected_sheet: frame.map(|index| index.to_string()),
        notes,
        note_details,
        image: Some(ImageInspection {
            width,
            height,
            color_type,
            frames,
            transparent: summary.transparent,
        }),
        ..Inspection::empty(format, crate::format::Family::Image)
    })
}

pub(super) fn multi_frame_note(frames: usize, format: InputFormat) -> Note {
    let text = if format == InputFormat::Tiff {
        format!(
            "{frames} frames — a conversion to anything but PDF keeps the first unless \
             another is chosen (--page N for one of them or --page all for a file per frame on \
             the command line); a conversion to PDF writes every page."
        )
    } else {
        format!(
            "{frames} frames — a conversion keeps the first unless another is chosen (--page N for \
             one of them or --page all for a file per frame on the command line)."
        )
    };
    Note::new(
        text,
        NoteDetail {
            count: Some(frames as u64),
            ..NoteDetail::new(NoteKind::MultiFrame)
        },
    )
}
