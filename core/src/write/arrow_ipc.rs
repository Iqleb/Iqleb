use arrow::ipc::writer::FileWriter;
use std::io::BufWriter;

use super::{schema_text, Destination};
use crate::convert::resources::memory_share;
use crate::progress::{Progress, ProgressThrottle};
use crate::read::BatchSource;
use crate::IqlebError;

pub(crate) fn write<F: FnMut(Progress)>(
    source: BatchSource,
    dest: Destination<'_>,
    progress: &mut ProgressThrottle<F>,
) -> Result<(), IqlebError> {
    schema_text::admit(&source.schema, dest.display, memory_share())?;
    let file = crate::claim::create_staged(dest.path)
        .map_err(|e| IqlebError::write_error(dest.display, e))?;
    let mut writer = FileWriter::try_new(BufWriter::new(file), &source.schema)
        .map_err(|e| IqlebError::write_error(dest.display, e))?;

    for batch in source.batches {
        let batch = batch?;
        writer
            .write(&batch)
            .map_err(|e| IqlebError::write_error(dest.display, e))?;
        progress.add(batch.num_rows() as u64);
    }
    writer
        .finish()
        .map_err(|e| IqlebError::write_error(dest.display, e))?;
    Ok(())
}

#[cfg(test)]
mod tests;
