use super::{text, Destination};
use crate::format::LineEnding;
use crate::progress::{Progress, ProgressThrottle};
use crate::read::BatchSource;
use crate::IqlebError;
use std::path::Path;

mod batch;
mod directive;
mod marked;
mod slices;
mod temporal;
#[cfg(test)]
mod tests;

pub(crate) use batch::write_to;
pub(crate) use slices::{FORMAT_MEMORY_BYTES, MAX_FORMAT_JOBS};

#[allow(clippy::too_many_arguments)]
pub(crate) fn write<F: FnMut(Progress)>(
    source: BatchSource,
    input: &Path,
    dest: Destination<'_>,
    delimiter: u8,
    sniffed: bool,
    header: bool,
    line_ending: LineEnding,
    progress: &mut ProgressThrottle<F>,
) -> Result<(), IqlebError> {
    text::write(dest, |out| {
        write_to(
            source,
            out,
            input,
            dest.display,
            delimiter,
            sniffed,
            header,
            line_ending,
            progress,
        )
    })
}
