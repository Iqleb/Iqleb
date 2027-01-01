use serde::Serialize;

mod cell;
mod column;
mod order;
mod source_extremes;
mod table;
#[cfg(test)]
mod tests;

pub(crate) use cell::{marked_cell_string, OUT_OF_RANGE_MARKER};
pub(crate) use order::Order;
pub(crate) use source_extremes::source_extremes;
pub(crate) use table::{extremes_of, orders_of, StatsAccumulator};

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
pub struct ColumnStats {
    pub null_count: Option<u64>,
    pub min: Option<String>,
    pub max: Option<String>,
    pub distinct: Option<u64>,
    pub distinct_exact: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
pub enum StatsSource {
    Scan,
    Metadata,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
pub struct StatsScope {
    pub source: StatsSource,
    pub rows: u64,
    pub complete: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-export", ts(optional))]
    pub gaps: Option<StatsGaps>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
pub struct StatsGaps {
    pub scanned: Vec<String>,
    pub left_out: Vec<LeftOut>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
pub struct LeftOut {
    pub column: String,
    pub reason: LeftOutReason,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
pub enum LeftOutReason {
    ScanLimit,
    ScanFailed,
    FooterInexact,
}
