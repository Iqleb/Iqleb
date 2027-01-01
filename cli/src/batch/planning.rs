use std::path::{Path, PathBuf};

use iqleb_cli::TargetFormat;
use iqleb_core::{
    Codec, ConvertOptions, CsvOptions, DelimitedOutputOptions, ImageOptions, SheetSelector,
};

use super::{BatchJob, PlanError};
use crate::existing::IfExists;
use crate::inputs::default_output_for;
use crate::single::{explicit_target, planned_target, self_conversion_refusal};

#[allow(clippy::too_many_arguments)]
pub(crate) fn plan_batch(
    inputs: &[PathBuf],
    output: Option<&Path>,
    to: Option<TargetFormat>,
    output_compression: Option<iqleb_cli::OutputCompression>,
    codec: Codec,
    row_group_size: usize,
    sheet: Option<&SheetSelector>,
    jobs: Option<usize>,
    verify: bool,
    csv: &CsvOptions,
    delimited: &DelimitedOutputOptions,
    image: ImageOptions,
    pdf: iqleb_core::PdfPageOptions,
    output_dir: Option<&Path>,
    source_root: Option<&Path>,
    batch: bool,
    if_exists: IfExists,
) -> Vec<(PathBuf, Result<BatchJob, PlanError>)> {
    inputs
        .iter()
        .map(|input| {
            let result = (|| {
                let addon = crate::addon::plan(
                    input,
                    &crate::addon::Wish {
                        to,
                        output,
                        output_dir,
                        source_root,
                        quality: image.quality(),
                        if_exists,
                    },
                );
                if let Some(plan) = addon {
                    return Err(PlanError::NeedsAddon(Box::new(plan?)));
                }
                let format = crate::inputs::input_format(input)?;
                let format =
                    crate::refine::refined_format(input, format, csv, explicit_target(to, output))
                        .map_err(PlanError::Core)?;
                if sheet.is_some() {
                    crate::fanout::check_selector(
                        input,
                        (format, explicit_target(to, output)),
                        crate::fanout::SELECTOR_FLAGS,
                    )?;
                }
                iqleb_cli::column_types::refuse_unless_delimited(input, format, csv)?;
                let to = planned_target(format, to, output)?;
                self_conversion_refusal(input, format, to)?;
                crate::inputs::reject_max_size_off_jpeg_image(
                    format,
                    to,
                    image.max_bytes().is_some(),
                )
                .map_err(|message| format!("{}: {message}", input.display()))?;
                crate::inputs::reject_svg_size_off_svg(format, image.svg_size().is_some())
                    .map_err(|message| format!("{}: {message}", input.display()))?;
                crate::inputs::reject_fail_on_loss_document(
                    &input.display().to_string(),
                    format,
                    to,
                )?;
                crate::inputs::reject_stream_selection_off_video(format)
                    .map_err(|message| format!("{}: {message}", input.display()))?;
                let destination = crate::inputs::destination_dir(input, source_root, output_dir)?;
                let output = match output {
                    Some(path) => crate::inputs::apply_output_compression(
                        path.to_path_buf(),
                        to,
                        output_compression,
                    )?,
                    None => default_output_for(
                        input,
                        to,
                        destination.as_deref(),
                        output_compression,
                        batch,
                    )?,
                };
                Ok(BatchJob {
                    input: input.clone(),
                    output,
                    options: ConvertOptions {
                        to,
                        codec,
                        row_group_size,
                        parquet_jobs: jobs,
                        sheet: sheet.cloned(),
                        csv: csv.clone(),
                        delimited: delimited.clone(),
                        image: image.with_verify(verify),
                        audio: crate::convert::audio_options(),
                        video: crate::convert::video_selection(),
                        frame_rate: crate::convert::frame_rate(),
                        split: crate::convert::split(),
                        archive_level: crate::convert::archive_level(),
                        pdf,
                        fail_on_loss: crate::convert::fail_on_loss(),
                        slide_dpi: crate::convert::slide_dpi(),
                        verify_values: crate::verify_level::values(),
                        verify_structure: iqleb_core::structural_output(format, to) && verify,
                        input_stands_alone: false,
                    },
                    format,
                    skip_empty_sheet: false,
                    fanout: false,
                    mirror_root: source_root.and(output_dir).map(Path::to_path_buf),
                })
            })();
            (input.clone(), result)
        })
        .collect()
}
