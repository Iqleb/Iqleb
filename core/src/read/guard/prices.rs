#[derive(Clone, Copy)]
pub(crate) struct ReaderPrices {
    pub(crate) cell: u64,
    pub(crate) formula: u64,
    pub(crate) string: u64,
    pub(crate) text_copies: u64,
    pub(crate) table_entry: u64,
    pub(crate) table_cache: u64,
    pub(crate) extent_ceiling: u64,
    pub(crate) conversion_ceiling: u64,
}

pub(crate) const XLSX_PRICES: ReaderPrices = ReaderPrices {
    cell: 32,
    formula: 32,
    string: 32,
    text_copies: 3,
    table_entry: 8,
    table_cache: 1024 * 1024,
    extent_ceiling: 32 * 1024 * 1024 * 1024,
    conversion_ceiling: 64 * 1024 * 1024 * 1024,
};
