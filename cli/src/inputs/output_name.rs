use std::path::{Path, PathBuf};

use iqleb_cli::OutputCompression;
use iqleb_core::video::{preview_remux, Container, UnknownDiskSpace, VideoOptions};
use iqleb_core::{default_output_path, Compression, OutputFormat};

use crate::batch::PlanError;

use super::compression::{apply_output_compression, compressed_example};

pub(crate) fn default_output_for(
    input: &Path,
    to: OutputFormat,
    output_dir: Option<&Path>,
    compression: Option<OutputCompression>,
    batch: bool,
) -> Result<PathBuf, PlanError> {
    let sibling = default_output_path(&super::source_of(input), to);
    let output = match output_dir {
        Some(dir) => dir.join(sibling.file_name().unwrap_or_else(|| sibling.as_os_str())),
        None => sibling,
    };
    let output = apply_output_compression(output, to, compression)?;
    if output == input || rewrites_input_format(input, &output, to, output_dir) {
        if let Some(target) = Container::for_output(to) {
            preview_remux(
                input,
                &output,
                target,
                &VideoOptions::default(),
                &UnknownDiskSpace,
            )
            .map_err(PlanError::Core)?;
            return Err(PlanError::Message(format!(
                "The default output would replace '{}'. Choose a different destination with {}.",
                input.display(),
                if batch { "--output-dir" } else { "-o" },
            )));
        }
        let planned = default_output_path(input, to);
        let stem = planned
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("output");
        let hint = match output_dir {
            Some(_) if batch => "Pick a different --output-dir.".to_string(),
            None if batch => {
                "Choose another format with --to, or give --output-dir to write it into another folder."
                    .to_string()
            }
            Some(_) => format!(
                "Pick a different --output-dir, or convert it with -o {}",
                compressed_example(
                    &format!("{stem}-recompressed.{}", to.extension()),
                    compression
                )
            ),
            None => format!(
                "Add -o, for example: -o {}",
                compressed_example(
                    &format!("{stem}-recompressed.{}", to.extension()),
                    compression
                )
            ),
        };
        return Err(PlanError::Message(format!(
            "'{}' is already {}, so re-encoding it writes a second file and needs an explicit destination. {hint}",
            input.display(),
            to,
        )));
    }
    Ok(output)
}

fn rewrites_input_format(
    input: &Path,
    output: &Path,
    to: OutputFormat,
    output_dir: Option<&Path>,
) -> bool {
    output_dir.is_none()
        && Compression::from_path(input) == Compression::from_path(output)
        && input
            .extension()
            .and_then(|ext| ext.to_str())
            .and_then(OutputFormat::from_extension)
            == Some(to)
}
