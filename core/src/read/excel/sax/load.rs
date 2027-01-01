use std::path::Path;

use super::super::super::guard::{Budget, ReaderPrices};
use crate::IqlebError;

#[derive(Clone, Copy, Default)]
pub(in crate::read::excel) struct RowLoad {
    pub(in crate::read::excel) cells: u64,
    pub(in crate::read::excel) formulas: u64,
    pub(in crate::read::excel) strings: u64,
    pub(in crate::read::excel) text: u64,
}

#[derive(Clone)]
pub(in crate::read::excel) struct ConversionLoad {
    budget: Budget,
    prices: ReaderPrices,
}

impl ConversionLoad {
    pub(in crate::read::excel) fn new(path: &Path, prices: ReaderPrices, limit: u64) -> Self {
        Self {
            budget: Budget::new(path, limit),
            prices,
        }
    }

    pub(in crate::read::excel) fn charge_row(
        &self,
        sheet: &str,
        row: u32,
        load: RowLoad,
    ) -> Result<(), IqlebError> {
        let prices = self.prices;
        let bytes = load
            .cells
            .saturating_mul(prices.cell)
            .saturating_add(load.formulas.saturating_mul(prices.formula))
            .saturating_add(load.strings.saturating_mul(prices.string))
            .saturating_add(load.text.saturating_mul(prices.text_copies));
        self.budget
            .keep(&format!("sheet '{sheet}' row {row}"), bytes)
    }

    pub(in crate::read::excel) fn charge_table(&self, entries: u64) -> Result<(), IqlebError> {
        if entries == 0 {
            return Ok(());
        }
        let bytes = entries
            .saturating_mul(self.prices.table_entry)
            .saturating_add(self.prices.table_cache);
        self.budget.keep("the shared strings table", bytes)
    }
}
