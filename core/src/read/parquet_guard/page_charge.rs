use std::path::Path;

use parquet::basic::PageType;

use super::column_charge::LEAF_BYTES;
use super::page_header::PageHeaderLite;
use crate::read::dimensions::group_digits;
use crate::read::guard::Budget;
use crate::IqlebError;

const DICTIONARY_OFFSET_BYTES: u64 = 8;

#[derive(Default)]
pub(super) struct Held {
    dictionary: u64,
    retained: u64,
    data: u64,
}

impl Held {
    pub(super) fn page(&mut self, header: &PageHeaderLite, bytes: u64) {
        if header.type_ == PageType::DICTIONARY_PAGE as i32 {
            self.dictionary = self.dictionary.max(bytes);
            let values = header.num_values.map_or(0, |n| u64::from(n.max(0) as u32));
            self.retained = self.retained.max(
                (header.uncompressed_page_size.max(0) as u64)
                    .saturating_add(values.saturating_mul(DICTIONARY_OFFSET_BYTES)),
            );
        } else {
            self.data = self.data.max(bytes);
        }
    }

    fn bytes(&self) -> u64 {
        self.dictionary
            .max(self.retained.saturating_add(self.data))
            .saturating_sub(LEAF_BYTES)
    }
}

pub(super) struct PageCharge {
    group: u64,
    widest: u64,
    columns: u64,
}

impl PageCharge {
    pub(super) fn new(columns: usize) -> Self {
        Self {
            group: 0,
            widest: 0,
            columns: columns as u64,
        }
    }

    pub(super) fn column(&mut self, held: &Held) {
        self.group = self.group.saturating_add(held.bytes());
    }

    pub(super) fn end_group(&mut self) {
        self.widest = self.widest.max(self.group);
        self.group = 0;
    }

    pub(super) fn admit(self, path: &Path) -> Result<(), IqlebError> {
        let stage = format!(
            "{} Parquet columns of page buffers",
            group_digits(self.columns)
        );
        Budget::for_conversion(path)
            .reserve(&stage, self.widest)
            .map(drop)
    }
}
