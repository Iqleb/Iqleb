pub(crate) mod images;
pub(crate) mod paged_tiff;
pub(crate) mod pdf_reader;

pub(crate) use crate::common::options::pdf_options;
use std::path::Path;

use iqleb_core::{ConvertOptions, ConvertReport};

pub(crate) fn convert_to_pdf(
    input: &Path,
    output: &Path,
    options: &ConvertOptions,
) -> ConvertReport {
    iqleb_core::convert(input, output, options, |_| {}).unwrap()
}
