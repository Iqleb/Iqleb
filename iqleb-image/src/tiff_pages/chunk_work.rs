use std::collections::HashSet;
use std::io::{self, Read, Seek, SeekFrom};

use tiff::decoder::Decoder;
use tiff::tags::Tag;

const CHUNK_BYTES: u64 = 4096;
const PIXEL_BYTES: u64 = 16;

#[cfg(test)]
thread_local! {
    pub(super) static BYTES_READ: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

pub(super) fn note_read(_bytes: u64) {
    #[cfg(test)]
    BYTES_READ.set(BYTES_READ.get() + _bytes);
}

pub(super) fn distinct_chunks(
    offsets: &[u64],
    counts: &[u64],
    tables: u64,
    length: u64,
    pixels: u64,
) -> io::Result<Vec<(u64, u64)>> {
    let sum = |values: &mut dyn Iterator<Item = u64>| values.fold(0, u64::saturating_add);
    let mut seen = HashSet::new();
    let stored: Vec<(u64, u64)> = offsets
        .iter()
        .zip(counts)
        .map(|(start, count)| (*start, (*count).min(length.saturating_sub(*start))))
        .collect();
    let distinct: Vec<(u64, u64)> = stored
        .iter()
        .copied()
        .filter(|chunk| seen.insert(*chunk))
        .collect();
    let once = sum(&mut distinct.iter().map(|chunk| chunk.1));
    let repeated =
        sum(&mut stored.iter().map(|chunk| chunk.1.saturating_add(tables))).saturating_sub(once);
    let spare = (counts.len() as u64).saturating_mul(CHUNK_BYTES);
    if once > length.saturating_add(spare)
        || repeated > pixels.saturating_mul(PIXEL_BYTES).saturating_add(spare)
    {
        return Err(crate::own_io(
            io::ErrorKind::InvalidData,
            "TIFF JPEG data does not fit its page",
        ));
    }
    Ok(distinct)
}

pub(super) fn jpeg_chunks<R: Read + Seek>(
    locator: &mut Decoder<R>,
    source: &mut impl Seek,
) -> tiff::TiffResult<Vec<(u64, u64)>> {
    let tiled = locator.find_tag(Tag::TileOffsets)?.is_some();
    let (offsets, counts) = if tiled {
        (Tag::TileOffsets, Tag::TileByteCounts)
    } else {
        (Tag::StripOffsets, Tag::StripByteCounts)
    };
    let offsets = locator.get_tag_u64_vec(offsets)?;
    let counts = locator.get_tag_u64_vec(counts)?;
    let tables = locator
        .get_tag_u8_vec(Tag::JPEGTables)
        .map_or(0, |tables| tables.len() as u64);
    let (width, height) = locator.dimensions()?;
    let pixels = u64::from(width) * u64::from(height);
    let length = source.seek(SeekFrom::End(0))?;
    Ok(distinct_chunks(&offsets, &counts, tables, length, pixels)?)
}

pub(crate) fn jpeg_data_error<R: Read + Seek>(
    locator: &mut Decoder<R>,
    source: &mut impl Seek,
) -> Option<io::Error> {
    if !matches!(
        locator.find_tag_unsigned::<u16>(Tag::Compression),
        Ok(Some(7))
    ) {
        return None;
    }
    match jpeg_chunks(locator, source) {
        Err(tiff::TiffError::IoError(error)) if error.kind() == io::ErrorKind::InvalidData => {
            Some(error)
        }
        _ => None,
    }
}
