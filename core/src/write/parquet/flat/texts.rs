use arrow::array::{Array, StringArray};
use parquet::basic::Encoding;
use parquet::data_type::ByteArray;
use std::ops::Range;

use super::chunk::{ChunkPages, FlatChunk, PageValues};
use super::deltas::Deltas;
use super::dictionary::Texts;
use super::hybrid::{self, width_of};
use super::{steps, DICTIONARY_BYTES, PAGE_BYTES, PAGE_ROWS};

const LENGTH_BYTES: usize = 4;

#[derive(Clone, Copy)]
struct Cells<'a> {
    offsets: &'a [i32],
    bytes: &'a [u8],
}

impl<'a> Cells<'a> {
    fn span(&self, at: usize) -> Range<usize> {
        self.offsets[at] as usize..self.offsets[at + 1] as usize
    }

    fn cell(&self, at: usize) -> &'a [u8] {
        &self.bytes[self.span(at)]
    }

    fn within(&self, present: impl Iterator<Item = usize> + Clone, budget: usize) -> usize {
        let count = present.clone().count();
        let (Some(first), Some(last)) = (present.clone().next(), present.clone().last()) else {
            return count;
        };
        let bytes = (self.offsets[last + 1] - self.offsets[first]) as usize;
        if bytes + count * LENGTH_BYTES <= budget {
            return count;
        }
        let mut stored = 0;
        for (before, at) in present.enumerate() {
            stored += self.span(at).len() + LENGTH_BYTES;
            if stored > budget {
                return before + 1;
            }
        }
        count
    }
}

struct DeltaTexts {
    prefixes: Deltas,
    suffixes: Deltas,
    bytes: Vec<u8>,
    last: Vec<u8>,
    range: Option<(Vec<u8>, Vec<u8>)>,
    spare_bytes: usize,
}

fn shared_prefix(a: &[u8], b: &[u8]) -> usize {
    let mut at = 0;
    while let (Some(a), Some(b)) = (a[at..].first_chunk::<8>(), b[at..].first_chunk::<8>()) {
        let difference = u64::from_le_bytes(*a) ^ u64::from_le_bytes(*b);
        if difference != 0 {
            return at + difference.trailing_zeros() as usize / 8;
        }
        at += 8;
    }
    at + a[at..]
        .iter()
        .zip(&b[at..])
        .take_while(|(a, b)| a == b)
        .count()
}

impl DeltaTexts {
    fn new() -> Self {
        Self {
            prefixes: Deltas::new(),
            suffixes: Deltas::new(),
            bytes: Vec::new(),
            last: Vec::new(),
            range: None,
            spare_bytes: 0,
        }
    }

    fn page_bytes(&self) -> usize {
        self.bytes.len() + self.prefixes.block_bytes() + self.suffixes.block_bytes()
    }

    fn add(&mut self, cells: Cells, present: impl Iterator<Item = usize> + Clone) -> i64 {
        let Some(first) = present.clone().next() else {
            return 0;
        };
        let last = std::mem::take(&mut self.last);
        let mut before: &[u8] = &last;
        let (mut low, mut high) = (cells.cell(first), cells.cell(first));
        let mut text_bytes = 0;
        for at in present {
            let cell = cells.cell(at);
            let shared = shared_prefix(before, cell);
            self.prefixes.push(shared as i32);
            self.suffixes.push((cell.len() - shared) as i32);
            self.bytes.extend_from_slice(&cell[shared..]);
            text_bytes += cell.len() as i64;
            low = low.min(cell);
            high = high.max(cell);
            before = cell;
        }
        self.last.extend_from_slice(before);
        match &mut self.range {
            None => self.range = Some((low.to_vec(), high.to_vec())),
            Some((lowest, highest)) => {
                if low < lowest.as_slice() {
                    *lowest = low.to_vec();
                }
                if high > highest.as_slice() {
                    *highest = high.to_vec();
                }
            }
        }
        text_bytes
    }
}

struct TextPages<'a> {
    pages: ChunkPages<'a, ByteArray>,
    dictionary: &'a mut Texts,
    indices: &'a mut Vec<u32>,
    dictionary_only: bool,
    plain: Option<DeltaTexts>,
    text_bytes: i64,
}

impl TextPages<'_> {
    fn budget(&self) -> usize {
        match &self.plain {
            None => DICTIONARY_BYTES - self.dictionary.bytes.len(),
            Some(_) => PAGE_BYTES,
        }
    }

    fn step(
        &mut self,
        cells: Cells,
        present: impl Iterator<Item = usize> + Clone,
        opens_page: bool,
    ) -> Option<()> {
        match &mut self.plain {
            None => {
                let spans = present.map(|at| cells.span(at));
                self.text_bytes += self.dictionary.intern(cells.bytes, spans, self.indices);
                if self.pages.page_rows() >= PAGE_ROWS {
                    self.end_page()?;
                }
                if self.dictionary.bytes.len() >= DICTIONARY_BYTES {
                    if self.dictionary_only {
                        return None;
                    }
                    if self.pages.page_rows() > 0 {
                        self.end_page()?;
                    }
                    self.plain = Some(DeltaTexts::new());
                }
            }
            Some(plain) => {
                let single = opens_page && present.clone().take(2).count() == 1;
                self.text_bytes += plain.add(cells, present);
                let bytes = plain.page_bytes();
                if single && bytes >= PAGE_BYTES {
                    plain.spare_bytes = bytes;
                }
                if self.pages.page_rows() >= PAGE_ROWS || bytes - plain.spare_bytes >= PAGE_BYTES {
                    self.end_page()?;
                }
            }
        }
        Some(())
    }

    fn end_page(&mut self) -> Option<()> {
        let mut bytes = Vec::new();
        let (encoding, range) = match &mut self.plain {
            None => {
                let width = width_of(self.dictionary.len().saturating_sub(1) as u32);
                bytes.push(width as u8);
                hybrid::append(&mut bytes, width, self.indices);
                let range = self.dictionary.range(self.indices);
                self.indices.clear();
                (Encoding::RLE_DICTIONARY, range)
            }
            Some(plain) => {
                plain.prefixes.finish(&mut bytes);
                plain.suffixes.finish(&mut bytes);
                bytes.append(&mut plain.bytes);
                plain.last.clear();
                plain.spare_bytes = 0;
                (Encoding::DELTA_BYTE_ARRAY, plain.range.take())
            }
        };
        self.pages.add_page(PageValues {
            bytes,
            encoding,
            range: range.map(|(low, high)| (low.into(), high.into())),
            text_bytes: Some(std::mem::take(&mut self.text_bytes)),
        })
    }

    fn sized_steps(
        &mut self,
        cells: Cells,
        rows: Range<usize>,
        present: Option<Vec<u32>>,
    ) -> Option<()> {
        let count = rows.len();
        let (fits, values) = match &present {
            None => (cells.within(rows.clone(), self.budget()), count),
            Some(present) => {
                let present = present.iter().map(|&at| at as usize);
                (
                    cells.within(present.clone(), self.budget()),
                    present.count(),
                )
            }
        };
        let size = if values == 0 || values == fits {
            count
        } else {
            (fits * count).div_ceil(values).clamp(1, count)
        };
        let mut present = present.as_deref();
        for start in rows.clone().step_by(size) {
            let part = start..rows.end.min(start + size);
            let opens_page = self.pages.page_rows() == 0;
            match &mut present {
                None => {
                    self.pages.add_present(part.len());
                    self.step(cells, part, opens_page)?;
                }
                Some(present) => {
                    let inside = present.partition_point(|&at| (at as usize) < part.end);
                    let (here, after) = present.split_at(inside);
                    *present = after;
                    let here = here.iter().map(|&at| at as usize);
                    self.pages
                        .add_levels(part.len(), here.clone().map(|at| at - start));
                    self.step(cells, here, opens_page)?;
                }
            }
        }
        Some(())
    }
}

pub(super) fn encode<'a>(
    pages: ChunkPages<'a, ByteArray>,
    dictionary: &'a mut Texts,
    indices: &'a mut Vec<u32>,
    arrays: impl Iterator<Item = &'a StringArray>,
    dictionary_only: bool,
) -> Option<FlatChunk> {
    let mut column = TextPages {
        pages,
        dictionary,
        indices,
        dictionary_only,
        plain: None,
        text_bytes: 0,
    };
    for array in arrays {
        let cells = Cells {
            offsets: array.value_offsets(),
            bytes: array.value_data(),
        };
        for (rows, nulls) in steps(array.len(), array.nulls()) {
            let present = nulls.map(|nulls| {
                nulls
                    .valid_indices()
                    .map(|at| (rows.start + at) as u32)
                    .collect()
            });
            column.sized_steps(cells, rows, present)?;
        }
    }
    if column.pages.page_rows() > 0 {
        column.end_page()?;
    }
    let entries = column.dictionary.len();
    column
        .pages
        .finish(Some((&column.dictionary.bytes, entries)))
}
