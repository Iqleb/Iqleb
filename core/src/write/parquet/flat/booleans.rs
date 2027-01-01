use arrow::array::{Array, BooleanArray};
use parquet::basic::Encoding;

use super::chunk::{ChunkPages, FlatChunk, PageValues};
use super::{hybrid, steps, PAGE_ROWS};

fn end_page(pages: &mut ChunkPages<bool>, values: &mut Vec<u32>) -> Option<()> {
    let mut bytes = vec![0; 4];
    hybrid::append(&mut bytes, 1, values);
    let length = bytes.len() as u32 - 4;
    bytes[..4].copy_from_slice(&length.to_le_bytes());
    let range = (!values.is_empty()).then(|| (!values.contains(&0), values.contains(&1)));
    values.clear();
    pages.add_page(PageValues {
        bytes,
        encoding: Encoding::RLE,
        range,
        text_bytes: None,
    })
}

pub(super) fn encode<'a>(
    mut pages: ChunkPages<bool>,
    arrays: impl Iterator<Item = &'a BooleanArray>,
) -> Option<FlatChunk> {
    let mut pending = Vec::new();
    for array in arrays {
        for (rows, nulls) in steps(array.len(), array.nulls()) {
            let values = array.values().slice(rows.start, rows.len());
            match nulls {
                None => {
                    pages.add_present(rows.len());
                    pending.extend(values.iter().map(u32::from));
                }
                Some(nulls) => {
                    pages.add_levels(rows.len(), nulls.valid_indices());
                    pending.extend(nulls.valid_indices().map(|at| u32::from(values.value(at))));
                }
            }
            if pages.page_rows() >= PAGE_ROWS {
                end_page(&mut pages, &mut pending)?;
            }
        }
    }
    if pages.page_rows() > 0 {
        end_page(&mut pages, &mut pending)?;
    }
    pages.finish(None)
}
