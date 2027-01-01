use std::path::{Path, PathBuf};

use iqleb_core::OutputFormat;

use super::saving::Saving;
use super::{Reservation, ReservedOutput};
use crate::error::AppError;

pub(crate) fn unique_output_path(
    input: &Path,
    to: OutputFormat,
) -> Result<ReservedOutput, AppError> {
    Saving::default().single(input, to)
}

pub(crate) fn plan_file_outputs(
    inputs: Vec<PathBuf>,
    to: OutputFormat,
) -> Result<Vec<(PathBuf, Reservation)>, AppError> {
    Saving::default().files(inputs, to)
}

pub(crate) fn plan_sheet_outputs(
    input: &Path,
    sheets: &[String],
    to: OutputFormat,
) -> Result<Vec<(String, Reservation)>, AppError> {
    Saving::default().sheets(input, sheets, to)
}
