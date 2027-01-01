use arrow::buffer::NullBuffer;
use parquet::basic::Encoding;

use super::chunk::{ChunkPages, FlatChunk, PageValues, Value};
use super::dictionary::Numbers;
use super::hybrid::{self, width_of};
use super::{steps, DICTIONARY_BYTES, PAGE_ROWS};

const LANES: usize = 8;

pub(super) trait Fixed: Value + Copy {
    fn bits(self) -> u64;
    fn plain(values: &[u64]) -> Vec<u8> {
        values
            .iter()
            .flat_map(|value| value.to_le_bytes())
            .collect()
    }
    fn bounds(range: (Self, Self)) -> (Self, Self) {
        range
    }
    fn follows(self, _: Self) -> bool {
        false
    }
}

impl Fixed for i64 {
    fn bits(self) -> u64 {
        self as u64
    }
    fn follows(self, before: Self) -> bool {
        self > before
    }
}

impl Fixed for i32 {
    fn bits(self) -> u64 {
        u64::from(self as u32)
    }
    fn plain(values: &[u64]) -> Vec<u8> {
        values
            .iter()
            .flat_map(|&value| (value as u32).to_le_bytes())
            .collect()
    }
    fn follows(self, before: Self) -> bool {
        self > before
    }
}

impl Fixed for f64 {
    fn bits(self) -> u64 {
        self.to_bits()
    }
    fn bounds((low, high): (Self, Self)) -> (Self, Self) {
        (
            if low == 0.0 { -0.0 } else { low },
            if high == 0.0 { 0.0 } else { high },
        )
    }
}

fn lower<T: PartialOrd>(a: T, b: T) -> T {
    if b < a {
        b
    } else {
        a
    }
}

fn higher<T: PartialOrd>(a: T, b: T) -> T {
    if b > a {
        b
    } else {
        a
    }
}

fn widen<T: Fixed>(range: &mut Option<(T, T)>, values: &[T]) -> Option<()> {
    let Some(&first) = values.first() else {
        return Some(());
    };
    let (mut lows, mut highs) = ([first; LANES], [first; LANES]);
    let (chunks, rest) = values.as_chunks::<LANES>();
    let mut ordered = true;
    for chunk in chunks {
        for (lane, value) in chunk.iter().enumerate() {
            lows[lane] = lower(lows[lane], *value);
            highs[lane] = higher(highs[lane], *value);
            ordered &= *value == chunk[lane];
        }
    }
    for (&value, same) in rest.iter().zip(rest) {
        lows[0] = lower(lows[0], value);
        highs[0] = higher(highs[0], value);
        ordered &= value == *same;
    }
    let low = lows.into_iter().fold(first, lower);
    let high = highs.into_iter().fold(first, higher);
    let (low, high) = T::bounds((low, high));
    *range = Some(match *range {
        None => (low, high),
        Some((lowest, highest)) => (lower(lowest, low), higher(highest, high)),
    });
    ordered.then_some(())
}

struct FixedPages<'a, T> {
    pages: ChunkPages<'a, T>,
    dictionary: &'a mut Numbers,
    newest: Option<T>,
    indices: &'a mut Vec<u32>,
    range: Option<(T, T)>,
}

impl<T: Fixed> FixedPages<'_, T> {
    fn step(&mut self, values: &[T]) -> Option<()> {
        widen(&mut self.range, values)?;
        let rising = self.dictionary.only_appended()
            && values.first().is_none_or(|first| {
                self.newest.is_none_or(|newest| first.follows(newest))
                    && values.windows(2).all(|pair| pair[1].follows(pair[0]))
            });
        let bits = values.iter().map(|value| value.bits());
        if rising {
            self.newest = values.last().copied().or(self.newest);
            self.dictionary.append_new(bits, self.indices);
        } else {
            self.dictionary.intern(bits, self.indices);
        }
        if self.pages.page_rows() >= PAGE_ROWS {
            self.end_page()?;
        }
        (self.dictionary.values.len() * size_of::<T>() < DICTIONARY_BYTES).then_some(())
    }

    fn end_page(&mut self) -> Option<()> {
        let width = width_of(self.dictionary.values.len().saturating_sub(1) as u32);
        let mut bytes = vec![width as u8];
        hybrid::append(&mut bytes, width, self.indices);
        self.indices.clear();
        self.pages.add_page(PageValues {
            bytes,
            encoding: Encoding::RLE_DICTIONARY,
            range: self.range.take(),
            text_bytes: None,
        })
    }
}

pub(super) fn encode<'a, T: Fixed + 'a>(
    pages: ChunkPages<'a, T>,
    dictionary: &'a mut Numbers,
    indices: &'a mut Vec<u32>,
    arrays: impl Iterator<Item = (&'a [T], Option<&'a NullBuffer>)>,
) -> Option<FlatChunk> {
    let mut column = FixedPages {
        pages,
        dictionary,
        newest: None,
        indices,
        range: None,
    };
    let mut present = Vec::new();
    for (values, nulls) in arrays {
        for (rows, nulls) in steps(values.len(), nulls) {
            let values = &values[rows];
            match nulls {
                None => {
                    column.pages.add_present(values.len());
                    column.step(values)?;
                }
                Some(nulls) => {
                    present.clear();
                    present.extend(nulls.valid_indices().map(|at| values[at]));
                    column.pages.add_levels(values.len(), nulls.valid_indices());
                    column.step(&present)?;
                }
            }
        }
    }
    if column.pages.page_rows() > 0 {
        column.end_page()?;
    }
    let bytes = T::plain(&column.dictionary.values);
    column
        .pages
        .finish(Some((&bytes, column.dictionary.values.len())))
}
