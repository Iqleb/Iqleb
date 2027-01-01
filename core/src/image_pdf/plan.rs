use std::path::Path;

use super::PageName;
use crate::format::{InputFormat, SheetSelector};
use crate::{Detail, IqlebError, Note, NoteDetail, NoteKind, Ours};

const MAX_PREALLOCATED_PARTS: usize = 1_024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Frames {
    Every(usize),
    One(usize),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Part<'a> {
    pub(crate) input: &'a Path,
    pub(crate) frames: Frames,
}

impl Part<'_> {
    pub(crate) fn pages(&self) -> usize {
        match self.frames {
            Frames::Every(count) => count,
            Frames::One(_) => 1,
        }
    }
}

pub(crate) fn plan<'a>(
    inputs: &[&'a Path],
    output: &Path,
    selector: Option<&SheetSelector>,
    page_name: Option<PageName>,
    ceiling: usize,
    frame_count: fn(&Path) -> Result<usize, iqleb_image::ImageError>,
) -> Result<(Vec<Part<'a>>, Vec<Note>), IqlebError> {
    let mut parts = Vec::with_capacity(inputs.len().min(MAX_PREALLOCATED_PARTS));
    let mut notes = Vec::new();
    let mut pages = 0usize;
    for (index, &input) in inputs.iter().enumerate() {
        let count = || frame_count(input).map_err(|e| crate::image::map_error(input, output, e));
        let frames = match selector {
            Some(SheetSelector::Index(frame) | SheetSelector::Numeric { index: frame, .. }) => {
                let count = count()?;
                if *frame >= count {
                    return Err(IqlebError::FrameIndexOutOfRange {
                        path: input.display().to_string(),
                        index: *frame,
                        count,
                    });
                }
                Frames::One(*frame)
            }
            Some(SheetSelector::Name(name)) => {
                return Err(IqlebError::InvalidPageSelector {
                    given: name.clone(),
                })
            }
            Some(SheetSelector::All) => Frames::Every(count()?),
            None if InputFormat::from_path(input)? == InputFormat::Tiff => Frames::Every(count()?),
            None => {
                let count = count()?;
                if count > 1 {
                    notes.push(first_frame_note(
                        input,
                        page_name.map(|name| name(index)),
                        count,
                    ));
                }
                Frames::One(0)
            }
        };
        let part = Part { input, frames };
        pages = pages.saturating_add(part.pages());
        if pages > ceiling {
            return Err(IqlebError::WriteFailed {
                path: output.display().to_string(),
                detail: Detail::ours(Ours::PdfTooManyPages {
                    limit: iqleb_image::grouped(u32::try_from(ceiling).unwrap_or(u32::MAX)),
                }),
            });
        }
        parts.push(part);
    }
    Ok((parts, notes))
}

fn first_frame_note(input: &Path, page_name: Option<String>, count: usize) -> Note {
    let text = match page_name {
        Some(name) => format!("'{name}' holds {count} frames; put the first in the PDF."),
        None => format!(
            "'{}' holds {count} frames; put the first in the PDF. Another frame can be chosen by \
             number (--page N for one of them or --page all for a page per frame on the command \
             line).",
            input.display()
        ),
    };
    Note::new(
        text,
        NoteDetail {
            count: Some(count as u64),
            ..NoteDetail::new(NoteKind::FrameChosen)
        },
    )
}
