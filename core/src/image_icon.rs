use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};

use iqleb_image::DecodedImage;

use crate::cancel::{self, ConversionCancellation};
use crate::convert::{
    check_output_compression, output_len, output_path_has_trailing_separator,
    preflight_output_directory, process_resources, resolves_to_same_file, validate_output_path,
    ConvertOptions, ConvertReport, OnExisting, TempOutput,
};
use crate::format::{Family, InputFormat, SheetSelector};
use crate::note::split_notes;
use crate::progress::Progress;
use crate::{IqlebError, Note};

pub fn convert_images_to_icon(
    inputs: &[PathBuf],
    output: &Path,
    options: &ConvertOptions,
    on_existing: OnExisting,
    cancellation: &ConversionCancellation,
    progress: impl FnMut(Progress),
) -> Result<ConvertReport, IqlebError> {
    let inputs: Vec<&Path> = inputs.iter().map(PathBuf::as_path).collect();
    if output_path_has_trailing_separator(output) {
        validate_output_path(output)?;
    }
    let Some(largest) = crate::convert::resources::largest_decode(&inputs, options.to) else {
        return Err(IqlebError::write_image_refused(
            output,
            "no images to put in the icon",
        ));
    };
    let resources = process_resources();
    let _permit = resources.acquire(largest, options.to, cancellation)?;
    let mut progress = resources.progress(progress);
    write_icon(
        &inputs,
        output,
        options,
        on_existing,
        cancellation,
        &mut progress,
    )
}

fn write_icon(
    inputs: &[&Path],
    output: &Path,
    options: &ConvertOptions,
    on_existing: OnExisting,
    cancellation: &ConversionCancellation,
    progress: &mut dyn FnMut(Progress),
) -> Result<ConvertReport, IqlebError> {
    let first = inputs[0];
    let format = crate::image::encode_format(options.to);
    cancellation.checkpoint(first, cancel::DISCOVERY)?;
    if options.image.max_bytes().is_some() {
        return Err(crate::image::max_bytes_needs_image(output));
    }
    if options.image.verify() {
        return Err(IqlebError::write_image_refused(
            output,
            "verification is not available when combining images into an icon",
        ));
    }
    check_output_compression(output, options.to)?;
    let mut total_bytes = 0u64;
    for &input in inputs {
        let input_format = InputFormat::from_path(input)?;
        if input_format.family() != Family::Image {
            return Err(IqlebError::UnsupportedConversion {
                from: input_format,
                to: options.to,
            });
        }
        crate::read::refuse_empty_file(input)?;
        if resolves_to_same_file(input, output) {
            return Err(IqlebError::OutputIsInput {
                path: input.display().to_string(),
            });
        }
        total_bytes += std::fs::metadata(input)
            .map_err(|e| IqlebError::io(input, e))?
            .len();
    }
    preflight_output_directory(output)?;
    let report = |bytes_read| Progress {
        rows: 0,
        bytes_read: Some(bytes_read),
        total_bytes,
        total_rows: None,
    };
    progress(report(0));

    let mut notes: Vec<Note> = Vec::new();
    let mut images: Vec<DecodedImage> = Vec::new();
    for &input in inputs {
        cancellation.checkpoint(input, cancel::DECODE)?;
        let indices: Box<dyn Iterator<Item = usize>> = match options.sheet.as_ref() {
            Some(SheetSelector::All) => {
                let count = iqleb_image::frame_count(input)
                    .map_err(|e| crate::image::map_error(input, output, e))?;
                Box::new(0..count)
            }
            selector => {
                let (index, frame_notes) = crate::image::frame_selection(input, output, selector)?;
                notes.extend(frame_notes);
                Box::new(std::iter::once(index))
            }
        };
        let mut profile_noted = false;
        let mut colour = None;
        let mut raw = Vec::new();
        let mut gif = None;
        for index in indices {
            cancellation.checkpoint(input, cancel::DECODE)?;
            if index == 0 {
                crate::image::check_target_dimensions(input, output, options.to)?;
            }
            let image = if InputFormat::from_path(input)? == InputFormat::Svg {
                crate::image::decode_svg(input, output, options.image.svg_size(), cancellation)?
            } else {
                crate::image::decode_frame(input, output, index)?
            };
            iqleb_image::check_target_dimensions(format, image.width(), image.height())
                .map_err(|e| crate::image::map_error(input, output, e))?;
            let repeated = images
                .iter()
                .any(|seen| (seen.width(), seen.height()) == (image.width(), image.height()));
            if repeated || images.len() >= iqleb_image::MAX_ICON_ENTRIES {
                let error = if repeated {
                    iqleb_image::ImageError::IconSizeRepeated {
                        format: format.label(),
                        width: image.width(),
                        height: image.height(),
                    }
                } else {
                    iqleb_image::ImageError::IconTooManyImages {
                        format: format.label(),
                        count: images.len() + 1,
                        limit: iqleb_image::MAX_ICON_ENTRIES,
                    }
                };
                return Err(crate::image::map_error(output, output, error));
            }
            notes.extend(crate::image::svg_note(&image));
            if !profile_noted {
                if let Some(note) = crate::image::profile_note(input, options.to, &image) {
                    notes.push(note);
                    profile_noted = true;
                }
            }
            colour = colour.or_else(|| crate::image::colour_mode_note(&image));
            if raw.is_empty() {
                raw = crate::image::raw_preview_notes(&image);
            }
            gif = crate::image::gif_bytes_note(&image).or(gif);
            images.push(image);
        }
        notes.extend(colour);
        notes.extend(raw);
        notes.extend(gif);
    }
    notes.extend(crate::image::camera_data_note(
        images.iter().any(DecodedImage::holds_camera_data),
    ));

    let temp = TempOutput::reserve(output).map_err(|e| IqlebError::write_error(output, e))?;
    let file = std::fs::OpenOptions::new()
        .write(true)
        .open(temp.path())
        .map_err(|e| IqlebError::write_foreign(output, e))?;
    let mut writer = BufWriter::new(file);
    iqleb_image::encode_icon_set(format, &images.iter().collect::<Vec<_>>(), &mut writer)
        .map_err(|e| crate::image::map_error(output, output, e))?;
    writer
        .flush()
        .map_err(|e| IqlebError::write_foreign(output, e))?;
    drop(writer);

    if options.fail_on_loss {
        crate::note::refuse_loss(&notes, output)?;
    }
    cancellation.checkpoint(output, cancel::COMMIT)?;
    temp.commit_with(output, on_existing)?;
    let output_bytes = output_len(output)?;
    progress(report(total_bytes));
    let (notes, note_details) = split_notes(notes);
    Ok(ConvertReport {
        sheets: Vec::new(),
        rows: 0,
        input_bytes: total_bytes,
        output_bytes,
        notes,
        note_details,
        document: None,
        verification: None,
        image: None,
    })
}
