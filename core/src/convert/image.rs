use std::io::Write;
use std::path::Path;

use iqleb_image::{DecodedImage, JpegFit};

use crate::cancel::ConversionCancellation;
use crate::format::{allowed_outputs, InputFormat};
use crate::progress::Progress;
use crate::{cancel, IqlebError};

use super::entry::plain_report;
use super::{
    check_output_compression, check_output_is_not_input, output_len, preflight_output_directory,
    ConvertOptions, ConvertReport, ImageReport, OnExisting, TempOutput,
};

pub(super) fn convert_image(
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
    check_output_is_not_input(input, output, format)?;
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

    let (frame, mut notes) = crate::image::frame_selection(input, output, options.sheet.as_ref())?;

    crate::image::check_target_dimensions(input, output, options.to)?;
    let image = if format == InputFormat::Svg {
        crate::image::decode_svg(input, output, options.image.svg_size(), cancellation)?
    } else {
        crate::image::decode_frame(input, output, frame)?
    };
    notes.extend(crate::image::svg_note(&image));
    notes.extend(crate::image::colour_mode_note(&image));
    notes.extend(crate::image::raw_preview_notes(&image));
    notes.extend(crate::image::gif_bytes_note(&image));
    notes.extend(crate::image::flattening_note(options.to, &image));
    notes.extend(crate::image::profile_note(input, options.to, &image));
    notes.extend(crate::image::camera_data_note(image.holds_camera_data()));
    if options.fail_on_loss {
        crate::note::refuse_loss(&notes, output)?;
    }

    let (fit, verification) =
        write_image(input, output, &image, options, on_existing, cancellation)?;

    let output_bytes = output_len(output)?;

    progress(Progress {
        rows: 0,
        bytes_read: Some(input_bytes),
        total_bytes: input_bytes,
        total_rows: None,
    });

    Ok(ConvertReport {
        verification,
        image: fit
            .zip(options.image.max_bytes())
            .map(|(fit, max_bytes)| ImageReport {
                width: image.width(),
                height: image.height(),
                quality: fit.quality,
                max_bytes,
            }),
        ..plain_report(input_bytes, output_bytes, notes)
    })
}

pub(super) fn write_image(
    input: &Path,
    output: &Path,
    image: &DecodedImage,
    options: &ConvertOptions,
    on_existing: OnExisting,
    cancellation: &ConversionCancellation,
) -> Result<(Option<JpegFit>, Option<&'static str>), IqlebError> {
    let temp = TempOutput::reserve(output).map_err(|e| IqlebError::write_error(output, e))?;

    let file = std::fs::OpenOptions::new()
        .write(true)
        .open(temp.path())
        .map_err(|e| IqlebError::write_foreign(output, e))?;
    let mut writer = std::io::BufWriter::new(file);
    let fit = iqleb_image::encode_reporting(
        crate::image::encode_format(options.to),
        image,
        options.image,
        &mut writer,
        || cancellation.is_cancelled(),
    )
    .map_err(|e| crate::image::map_error(input, output, e))?;
    writer
        .flush()
        .map_err(|e| IqlebError::write_foreign(output, e))?;
    drop(writer);

    let verification = if options.image.verify() {
        cancellation.checkpoint(output, cancel::VERIFY)?;
        let format = crate::image::encode_format(options.to);
        Some(
            iqleb_image::verify_encoded(format, image, temp.path(), || cancellation.is_cancelled())
                .map_err(|e| crate::image::map_error(input, output, e))?
                .label(),
        )
    } else {
        None
    };

    cancellation.checkpoint(output, cancel::COMMIT)?;
    temp.commit_with(output, on_existing)?;
    Ok((fit, verification))
}
