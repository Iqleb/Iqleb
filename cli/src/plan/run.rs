use std::path::{Path, PathBuf};

use iqleb_cli::{OutputCompression, TargetFormat};
use iqleb_core::{
    Codec, CsvOptions, DelimitedOutputOptions, Detail, ImageOptions, InputFormat, IqlebError,
    SheetSelector,
};

use super::judge::{judge, refused, single_input_refusal};
use super::render::{emit, report};
use crate::batch::{plan_batch, BatchJob, PlanError};
use crate::existing::IfExists;
use crate::output::path_text;
use crate::single::{conversion_failure, trailing_separator_refusal};

pub(crate) fn refuse_unsupported(piped: bool) -> Result<(), String> {
    if piped {
        return Err(
            "--dry-run can't plan stdin or stdout conversions yet; plan named input files converted one-to-one."
                .to_string(),
        );
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn run(
    inputs: &[PathBuf],
    output: Option<&Path>,
    to: Option<TargetFormat>,
    output_compression: Option<OutputCompression>,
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
    if_exists: IfExists,
    json: bool,
) -> Result<(), String> {
    if output.is_some() && inputs.len() != 1 {
        return Err(
            "-o/--output needs a single input; with several inputs each output is written next to its input"
                .to_string(),
        );
    }
    let batch = source_root.is_some() || inputs.len() != 1;
    let mut planned = plan_batch(
        inputs,
        output,
        to,
        output_compression,
        codec,
        row_group_size,
        sheet,
        jobs,
        verify,
        csv,
        delimited,
        image,
        pdf,
        output_dir,
        source_root,
        batch,
        if_exists,
    );
    let wish = crate::addon::Wish {
        to,
        output,
        output_dir,
        source_root,
        quality: image.quality(),
        if_exists,
    };
    let refused_here = !batch
        && matches!(
            planned[0].1,
            Err(PlanError::Message(_) | PlanError::Core(_))
        )
        && crate::addon::plan(&inputs[0], &wish).is_none();
    if refused_here {
        if let Err(error) = single_input_refusal(&inputs[0], output, to, sheet, verify, csv, image)
        {
            planned[0].1 = Err(error);
        }
    }
    report(
        planned, batch, inputs, output, to, verify, csv, output_dir, if_exists, json,
    )
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn run_fanout(
    inputs: &[PathBuf],
    to: Option<TargetFormat>,
    output_compression: Option<OutputCompression>,
    codec: Codec,
    row_group_size: usize,
    jobs: Option<usize>,
    verify: bool,
    csv: CsvOptions,
    delimited: DelimitedOutputOptions,
    image: ImageOptions,
    pdf: iqleb_core::PdfPageOptions,
    output_dir: Option<&Path>,
    source_root: Option<&Path>,
    if_exists: IfExists,
    json: bool,
) -> Result<(), String> {
    let planned = crate::fanout::plan_fanout(
        inputs,
        to,
        output_compression,
        codec,
        row_group_size,
        jobs,
        verify,
        csv.clone(),
        delimited,
        image,
        pdf,
        output_dir,
        source_root,
        true,
    )?;
    report(
        planned, true, inputs, None, to, verify, &csv, output_dir, if_exists, json,
    )
}

pub(crate) fn combine_refusal(
    inputs: &[PathBuf],
    output: &Path,
    to: iqleb_core::OutputFormat,
    image: ImageOptions,
) -> Option<String> {
    if let Some((_, message)) = crate::combine::input_refusal(inputs, output, to, image) {
        return Some(message);
    }
    inputs.iter().find_map(|input| {
        let format = match InputFormat::from_path(input) {
            Ok(format) => format,
            Err(error) => return Some(conversion_failure(&error.into())),
        };
        match std::fs::metadata(input) {
            Err(error) => Some(format!("Could not read '{}': {error}", input.display())),
            Ok(metadata) if metadata.is_file() && metadata.len() == 0 => {
                Some(conversion_failure(&IqlebError::EmptyInput {
                    path: input.display().to_string(),
                    detail: Detail::None,
                }))
            }
            Ok(_) => crate::inputs::check_output_is_not_source(input, output, format)
                .err()
                .map(|error| conversion_failure(&error)),
        }
    })
}

pub(crate) fn run_combine(
    inputs: &[PathBuf],
    output: &Path,
    to: iqleb_core::OutputFormat,
    image: ImageOptions,
    if_exists: IfExists,
    json: bool,
) -> Result<(), String> {
    let first = inputs.first().cloned().unwrap_or_default();
    let mut result = match trailing_separator_refusal(output) {
        Some((_, message)) => refused(&first, None, message),
        None => {
            let format = InputFormat::from_path(&first).unwrap_or(InputFormat::Png);
            let job = BatchJob {
                input: first.clone(),
                output: output.to_path_buf(),
                options: iqleb_core::ConvertOptions {
                    to,
                    ..iqleb_core::ConvertOptions::default()
                },
                format,
                skip_empty_sheet: false,
                fanout: false,
                mirror_root: None,
            };
            let early = (!(if_exists == IfExists::Skip && iqleb_core::output_path_exists(output)))
                .then(|| combine_refusal(inputs, output, to, image))
                .flatten();
            match early {
                Some(error) => refused(&first, Some(&job), error),
                None => judge(&first, &Ok(job), None, None, true, if_exists),
            }
        }
    };
    result.inputs = Some(inputs.iter().map(|input| path_text(input)).collect());
    emit(vec![result], json)
}
