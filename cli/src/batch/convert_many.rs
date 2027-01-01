use std::path::{Path, PathBuf};

use iqleb_cli::TargetFormat;
use iqleb_core::{Codec, CsvOptions, DelimitedOutputOptions, ImageOptions, SheetSelector};

use super::execute::execute_batch;
use super::planning::plan_batch;
use crate::existing::IfExists;
use crate::output::pluralize;

#[allow(clippy::too_many_arguments)]
pub(crate) fn convert_many(
    inputs: &[PathBuf],
    to: Option<TargetFormat>,
    output_compression: Option<iqleb_cli::OutputCompression>,
    codec: Codec,
    row_group_size: usize,
    sheet: Option<SheetSelector>,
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
    let planned = plan_batch(
        inputs,
        None,
        to,
        output_compression,
        codec,
        row_group_size,
        sheet.as_ref(),
        jobs,
        verify,
        &csv,
        &delimited,
        image,
        pdf,
        output_dir,
        source_root,
        true,
        if_exists,
    );

    execute_batch(
        planned,
        jobs,
        verify,
        if_exists,
        json,
        "files",
        |converted, skipped| {
            if skipped == 0 {
                format!(
                    "{converted} {} converted",
                    if converted == 1 { "file" } else { "files" }
                )
            } else {
                format!(
                    "{} converted, {skipped} skipped",
                    pluralize(converted as u64, "file", "files")
                )
            }
        },
    )
}
