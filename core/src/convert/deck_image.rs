use std::path::Path;

use super::entry::plain_report;
use super::presentation::{render_error, report_notes};
use crate::cancel::{self, ConversionCancellation};
use crate::deck_image::{check_dpi, load, refuse_macro_spelling};
use crate::format::{allowed_outputs, InputFormat, SheetSelector};
use crate::note::{Note, NoteDetail, NoteKind};
use crate::progress::Progress;
use crate::slide_render::{layout_slide, RenderLimits};
use crate::IqlebError;

use super::{
    check_output_compression, output_len, preflight_output_directory, ConvertOptions,
    ConvertReport, OnExisting,
};

fn slide_index(
    input: &Path,
    selector: Option<&SheetSelector>,
    count: usize,
) -> Result<(usize, Option<Note>), IqlebError> {
    let (index, chosen) = match selector {
        Some(SheetSelector::Index(i) | SheetSelector::Numeric { index: i, .. }) => (*i, false),
        Some(SheetSelector::Name(name)) => {
            return Err(IqlebError::InvalidPageSelector {
                given: name.clone(),
            })
        }
        None | Some(SheetSelector::All) => (0, count > 1),
    };
    if index >= count {
        return Err(IqlebError::FrameIndexOutOfRange {
            path: input.display().to_string(),
            index,
            count,
        });
    }
    let note = chosen.then(|| {
        Note::new(
            format!(
                "'{}' holds {count} slides; converted the first. Another slide can be chosen by \
                 number (--page N for one of them or --page all for every slide on the \
                 command line).",
                input.display()
            ),
            NoteDetail {
                count: Some(count as u64),
                ..NoteDetail::new(NoteKind::SlideChosen)
            },
        )
    });
    Ok((index, note))
}

pub(super) fn convert_deck_image(
    input: &Path,
    output: &Path,
    format: InputFormat,
    options: &ConvertOptions,
    on_existing: OnExisting,
    cancellation: &ConversionCancellation,
    mut progress: impl FnMut(Progress),
) -> Result<ConvertReport, IqlebError> {
    if !allowed_outputs(format).contains(&options.to) {
        return Err(IqlebError::UnsupportedConversion {
            from: format,
            to: options.to,
        });
    }
    check_output_compression(output, options.to)?;
    refuse_macro_spelling(input)?;
    let dpi = check_dpi(input, output, options.slide_dpi)?;
    let input_bytes = std::fs::metadata(input)
        .map_err(|e| IqlebError::io(input, e))?
        .len();
    preflight_output_directory(output)?;
    progress(Progress {
        rows: 0,
        bytes_read: Some(0),
        total_bytes: input_bytes,
        total_rows: None,
    });
    cancellation.checkpoint(input, cancel::DECODE)?;

    let presentation = load(input, format, cancellation)?;
    let (index, chosen) = slide_index(input, options.sheet.as_ref(), presentation.slides.len())?;
    let scene = layout_slide(&presentation, index, &RenderLimits::default(), cancellation)
        .map_err(|error| render_error(input, output, error))?;
    cancellation.checkpoint(input, cancel::ENCODE)?;
    let raster = scene
        .rasterise(0, dpi, cancellation)
        .map_err(|error| render_error(input, output, error))?;
    let rgb: Vec<u8> = raster
        .rgba
        .as_chunks::<4>()
        .0
        .iter()
        .flat_map(|pixel| [pixel[0], pixel[1], pixel[2]])
        .collect();
    let image = iqleb_image::DecodedImage::from_srgb_rgb8(raster.width, raster.height, rgb)
        .map_err(|e| crate::image::map_error(input, output, e))?;
    let mut notes: Vec<Note> = chosen.into_iter().collect();
    notes.extend(report_notes(&scene.report, "image"));
    if options.fail_on_loss {
        crate::note::refuse_loss(&notes, output)?;
    }

    let (_, verification) =
        super::image::write_image(input, output, &image, options, on_existing, cancellation)?;
    let output_bytes = output_len(output)?;
    progress(Progress {
        rows: 0,
        bytes_read: Some(input_bytes),
        total_bytes: input_bytes,
        total_rows: None,
    });
    Ok(ConvertReport {
        verification,
        ..plain_report(input_bytes, output_bytes, notes)
    })
}
