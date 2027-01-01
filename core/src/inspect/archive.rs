use std::path::Path;

use super::Inspection;
use crate::archive::{self, ArchiveLimits};
use crate::cancel::ConversionCancellation;
use crate::convert::{archive_input_format, comic_input_format};
use crate::format::{Family, InputFormat};
use crate::IqlebError;

pub(super) fn inspect_archive_file(
    input: &Path,
    format: InputFormat,
) -> Result<Inspection, IqlebError> {
    let source = match format {
        InputFormat::Cbz | InputFormat::Cb7 => comic_input_format(input, format)?,
        _ => archive_input_format(input, format)?,
    };
    let limits = ArchiveLimits::default();
    let cancellation = ConversionCancellation::new();
    let mut reader = archive::open_reader_with(source, input, &limits, &cancellation)
        .map_err(|error| archive::read_failure(input, error))?;
    let inspection = archive::inspect_archive(input, &mut reader, &limits, &cancellation)?;
    Ok(Inspection {
        archive: Some(inspection),
        ..Inspection::empty(format, Family::Archive)
    })
}
