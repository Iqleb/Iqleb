use bytes::Bytes;
use parquet::basic::{BoundaryOrder, Encoding, EncodingMask, PageType};
use parquet::column::page::{CompressedPage, Page, PageWriter};
use parquet::column::writer::ColumnCloseResult;
use parquet::data_type::{AsBytes, ByteArray};
use parquet::file::metadata::{
    ColumnChunkMetaData, ColumnIndexBuilder, LevelHistogram, OffsetIndexBuilder, PageEncodingStats,
};
use parquet::file::statistics::{Statistics, ValueStatistics};
use parquet::file::writer::{SerializedPageWriter, TrackedWrite};
use parquet::schema::types::ColumnDescPtr;

use super::bounds::{bounded, lower, upper};
use super::compression::Compressor;
use super::{hybrid, PAGE_BYTES};

const GROUP_BYTES: usize = 32 * PAGE_BYTES;

pub(in super::super) struct FlatChunk {
    pub(in super::super) data: Bytes,
    pub(in super::super) close: ColumnCloseResult,
    pub(in super::super) blobs: usize,
}

pub(super) trait Value: AsBytes + PartialOrd + Clone {
    fn statistics(range: Option<(Self, Self)>, nulls: u64, signed: bool) -> Statistics;
}

macro_rules! values {
    ($($kind:ty),*) => {
        $(impl Value for $kind {
            fn statistics(range: Option<(Self, Self)>, nulls: u64, signed: bool) -> Statistics {
                let (low, high) = range.unzip();
                ValueStatistics::new(low, high, None, Some(nulls), false)
                    .with_backwards_compatible_min_max(signed)
                    .into()
            }
        })*
    };
}

values!(bool, i32, i64, f64, ByteArray);

pub(super) struct PageValues<T> {
    pub(super) bytes: Vec<u8>,
    pub(super) encoding: Encoding,
    pub(super) range: Option<(T, T)>,
    pub(super) text_bytes: Option<i64>,
}

#[derive(Default)]
struct PageLevels {
    rows: usize,
    nulls: usize,
    levels: Vec<u32>,
}

pub(super) struct ChunkPages<'a, T> {
    column: ColumnDescPtr,
    compressor: &'a mut Compressor,
    levels: PageLevels,
    rows: usize,
    nulls: usize,
    pages: Vec<(CompressedPage, usize, Option<i64>)>,
    index: ColumnIndexBuilder,
    order: (bool, bool),
    last: Option<(T, T)>,
    range: Option<(T, T)>,
    text_bytes: Option<i64>,
}

impl<'a, T: Value> ChunkPages<'a, T> {
    pub(super) fn new(column: ColumnDescPtr, compressor: &'a mut Compressor) -> Self {
        Self {
            index: ColumnIndexBuilder::new(column.physical_type()),
            column,
            compressor,
            levels: PageLevels::default(),
            rows: 0,
            nulls: 0,
            pages: Vec::new(),
            order: (true, true),
            last: None,
            range: None,
            text_bytes: None,
        }
    }

    pub(super) fn page_rows(&self) -> usize {
        self.levels.rows
    }

    pub(super) fn add_present(&mut self, rows: usize) {
        self.levels.rows += rows;
        if !self.levels.levels.is_empty() {
            self.levels.levels.resize(self.levels.rows, 1);
        }
    }

    pub(super) fn add_levels(
        &mut self,
        rows: usize,
        present: impl Iterator<Item = usize>,
    ) -> usize {
        let start = self.levels.rows;
        self.levels.levels.resize(start, 1);
        self.levels.levels.resize(start + rows, 0);
        let mut values = 0;
        for at in present {
            self.levels.levels[start + at] = 1;
            values += 1;
        }
        self.levels.rows += rows;
        self.levels.nulls += rows - values;
        values
    }

    pub(super) fn add_page(&mut self, values: PageValues<T>) -> Option<()> {
        let PageLevels {
            rows,
            nulls,
            levels,
        } = &mut self.levels;
        let (rows, nulls) = (std::mem::take(rows), std::mem::take(nulls));
        self.rows += rows;
        self.nulls += nulls;
        if rows == nulls {
            self.index.append(true, vec![], vec![], nulls as i64);
        } else {
            let (low, high) = values.range?;
            if let Some((last_low, last_high)) = &self.last {
                self.order.0 &= !(*last_low > low || *last_high > high);
                self.order.1 &= !(low > *last_low || high > *last_high);
            }
            self.index.append(
                false,
                lower(low.as_bytes()).0,
                upper(high.as_bytes()).0,
                nulls as i64,
            );
            match &mut self.range {
                None => self.range = Some((low.clone(), high.clone())),
                Some((lowest, highest)) => {
                    if *lowest > low {
                        *lowest = low.clone();
                    }
                    if high > *highest {
                        *highest = high.clone();
                    }
                }
            }
            self.last = Some((low, high));
        }
        self.index
            .append_histograms(&None, &Some(histogram(rows, nulls)?));
        if let Some(bytes) = values.text_bytes {
            *self.text_bytes.get_or_insert(0) += bytes;
        }
        let mut page = Vec::new();
        if levels.is_empty() {
            hybrid::repeated(&mut page, 1, 1, rows);
        } else {
            hybrid::append(&mut page, 1, levels);
            levels.clear();
        }
        let level_bytes = page.len();
        let uncompressed = level_bytes + values.bytes.len();
        let is_compressed = self.compressor.append(&values.bytes, &mut page)?
            && page.len() - level_bytes < uncompressed;
        if !is_compressed {
            page.truncate(level_bytes);
            page.extend_from_slice(&values.bytes);
        }
        let page = Page::DataPageV2 {
            buf: page.into(),
            num_values: rows as u32,
            encoding: values.encoding,
            num_nulls: nulls as u32,
            num_rows: rows as u32,
            def_levels_byte_len: level_bytes as u32,
            rep_levels_byte_len: 0,
            is_compressed,
            statistics: None,
        };
        let page = CompressedPage::new(page, uncompressed);
        self.pages.push((page, rows, values.text_bytes));
        Some(())
    }

    pub(super) fn finish(mut self, dictionary: Option<(&[u8], usize)>) -> Option<FlatChunk> {
        let mut encodings = vec![Encoding::RLE];
        let mut stats: Vec<PageEncodingStats> = Vec::new();
        let page_bytes: usize = self.pages.iter().map(|(page, ..)| page.data().len()).sum();
        let expected =
            page_bytes + dictionary.map_or(0, |(values, _)| values.len()) + PAGE_BYTES / 16;
        let mut sink = TrackedWrite::new(Vec::with_capacity(expected.min(GROUP_BYTES)));
        let mut sizes = (0, 0);
        let blobs = 2 * (self.pages.len() + usize::from(dictionary.is_some()));
        let mut offsets = OffsetIndexBuilder::new();
        let mut data_offset = None;
        let has_dictionary = dictionary.is_some();
        let mut writer = SerializedPageWriter::new(&mut sink);
        if let Some((values, entries)) = dictionary {
            let mut page = Vec::new();
            self.compressor.append(values, &mut page)?;
            let page = Page::DictionaryPage {
                buf: page.into(),
                num_values: entries as u32,
                encoding: Encoding::PLAIN,
                is_sorted: false,
            };
            let spec = writer
                .write_page(CompressedPage::new(page, values.len()))
                .ok()?;
            sizes = (spec.uncompressed_size, spec.compressed_size);
            encodings.push(Encoding::PLAIN);
            stats.push(PageEncodingStats {
                page_type: PageType::DICTIONARY_PAGE,
                encoding: Encoding::PLAIN,
                count: 1,
            });
        }
        for (page, rows, text_bytes) in self.pages {
            let encoding = page.encoding();
            match stats.last_mut() {
                Some(last)
                    if last.page_type == PageType::DATA_PAGE_V2 && last.encoding == encoding =>
                {
                    last.count += 1;
                }
                _ => {
                    encodings.push(encoding);
                    stats.push(PageEncodingStats {
                        page_type: PageType::DATA_PAGE_V2,
                        encoding,
                        count: 1,
                    });
                }
            }
            let spec = writer.write_page(page).ok()?;
            sizes.0 += spec.uncompressed_size;
            sizes.1 += spec.compressed_size;
            data_offset.get_or_insert(spec.offset as i64);
            offsets.append_row_count(rows as i64);
            offsets.append_unencoded_byte_array_data_bytes(text_bytes);
            offsets.append_offset_and_size(spec.offset as i64, spec.compressed_size as i32);
        }
        self.index.set_boundary_order(match self.order {
            (true, _) => BoundaryOrder::ASCENDING,
            (false, true) => BoundaryOrder::DESCENDING,
            (false, false) => BoundaryOrder::UNORDERED,
        });
        let signed = self.column.sort_order().is_signed();
        let statistics = T::statistics(self.range, self.nulls as u64, signed);
        let metadata = ColumnChunkMetaData::builder(self.column.clone())
            .set_compression(self.compressor.compression())
            .set_encodings_mask(EncodingMask::new_from_encodings(encodings.iter()))
            .set_page_encoding_stats(stats)
            .set_total_compressed_size(sizes.1 as i64)
            .set_total_uncompressed_size(sizes.0 as i64)
            .set_num_values(self.rows as i64)
            .set_data_page_offset(data_offset?)
            .set_dictionary_page_offset(has_dictionary.then_some(0))
            .set_statistics(bounded(statistics))
            .set_unencoded_byte_array_data_bytes(self.text_bytes)
            .set_definition_level_histogram(Some(histogram(self.rows, self.nulls)?))
            .build()
            .ok()?;
        let data = Bytes::from(sink.into_inner().ok()?);
        Some(FlatChunk {
            close: ColumnCloseResult {
                bytes_written: data.len() as u64,
                rows_written: self.rows as u64,
                metadata,
                bloom_filter: None,
                column_index: Some(self.index.build().ok()?),
                offset_index: Some(offsets.build()),
            },
            data,
            blobs,
        })
    }
}

fn histogram(rows: usize, nulls: usize) -> Option<LevelHistogram> {
    let mut histogram = LevelHistogram::try_new(1)?;
    histogram.increment_by(0, nulls as i64);
    histogram.increment_by(1, (rows - nulls) as i64);
    Some(histogram)
}
