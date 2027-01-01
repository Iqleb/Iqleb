use std::fs::File;
use std::io::BufRead;
use std::path::Path;
use std::sync::atomic::AtomicU64;
use std::sync::Arc;

use super::decompress::{cap_expansion, decompress, len_on_disk, CountingReader};
use super::text_head::{skip_bom, TextSource};
use super::{encoding, guard};
use crate::format::Compression;
use crate::IqlebError;

pub(crate) type TextReader = Box<dyn BufRead + Send>;

pub(crate) struct TextInput {
    pub reader: TextReader,
    pub trip: guard::ExpansionTrip,
}

pub(crate) fn open_text_counted(
    path: &Path,
    source: TextSource,
) -> Result<(TextInput, Arc<AtomicU64>), IqlebError> {
    let file = File::open(path).map_err(|e| IqlebError::io(path, e))?;
    let compressed_len = len_on_disk(&file);
    let count = Arc::new(AtomicU64::new(0));
    let counting = CountingReader {
        inner: file,
        count: count.clone(),
    };
    let trip = guard::ExpansionTrip::default();
    let decoded = decompress(
        Compression::from_path(path),
        counting,
        compressed_len,
        path,
        &trip,
    )
    .map_err(|e| encoding::compression_mismatch(path).unwrap_or_else(|| IqlebError::io(path, e)))?;
    let capped = cap_expansion(path, compressed_len, decoded, trip.clone());
    let reader = skip_bom(capped, &source, path, &trip).map_err(|e| {
        encoding::compression_mismatch(path).unwrap_or_else(|| {
            trip.promote(encoding::text_io_error(path, source.is_delimited(), e))
        })
    })?;
    Ok((TextInput { reader, trip }, count))
}

pub(crate) fn open_text(path: &Path, source: TextSource) -> Result<TextInput, IqlebError> {
    open_text_counted(path, source).map(|(input, _)| input)
}

pub(crate) fn open_after_bom_counted(
    path: &Path,
) -> Result<(TextInput, Arc<AtomicU64>), IqlebError> {
    open_text_counted(path, TextSource::Json)
}

pub(crate) fn open_after_bom(path: &Path) -> Result<TextInput, IqlebError> {
    open_text(path, TextSource::Json)
}
