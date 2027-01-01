// Delimited text reader.

mod cells;
mod codes;
mod columns;
mod cutter;
mod dialect;
mod early_rows;
mod encoding_guess;
mod errors;
mod fallback;
mod header;
mod late;
mod late_columns;
mod line_scan;
mod markers;
mod open;
mod padding;
mod plain;
mod plain_batch;
mod precision;
mod quotes;
mod reader;
mod sampled;
mod separators;
mod sequential;
mod strict;
mod strict_text;
mod title;

use std::collections::{HashMap, HashSet};
use std::hash::Hash;

pub(crate) use codes::code_columns;
pub(crate) use dialect::fixed_delimiter;
pub use dialect::{check_dialect, delimiter_in_use};
pub(crate) use early_rows::surely_holds_more_rows;
pub use encoding_guess::{detected_encoding, encoding_choices, encoding_in_use, EncodingChoice};
pub(crate) use encoding_guess::{guessed_encoding, text_encoding};
pub(crate) use errors::{cell_at_file_line, line_of_row};
pub(crate) use fallback::fallback_notes;
pub(crate) use header::declared_header_columns;
pub(crate) use late::later_failures;
pub(crate) use late_columns::LateColumns;
pub(crate) use open::open;
pub(super) use reader::BATCH_BYTES;
pub(crate) use strict::padded_number;

#[cfg(test)]
use errors::read_error;
#[cfg(test)]
use line_scan::start_lines_of_records;
#[cfg(test)]
use padding::QuotedPadding;
#[cfg(test)]
use precision::{delivered, plain_decimal, tallies, CHANGED_DIGITS, DROPPED_ZONES};
#[cfg(test)]
use strict_text::{strict_text, text_strict};

#[cfg(test)]
mod batching_tests;

#[cfg(test)]
mod cells_tests;

#[cfg(test)]
mod wide_batch_cost_tests;

#[cfg(test)]
mod early_rows_tests;
#[cfg(test)]
mod encoding_guess_tests;

#[cfg(test)]
mod error_tests;

#[cfg(test)]
mod header_tests;

#[cfg(test)]
mod late_recovery_tests;

#[cfg(test)]
mod limit_tests;

#[cfg(test)]
mod line_scan_tests;

#[cfg(test)]
mod plain_tests;

#[cfg(test)]
mod precision_tests;

#[cfg(test)]
mod quote_check_tests;

#[cfg(test)]
mod range_tests;

#[cfg(test)]
mod rejected_cells_tests;

#[cfg(test)]
mod snapshot_tests;

#[cfg(test)]
mod strict_value_tests;

#[cfg(test)]
mod test_support;

#[cfg(test)]
mod timestamp_tests;

#[cfg(test)]
thread_local! {
    pub(crate) static OPENS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    pub(crate) static NAME_PROBES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

pub(crate) fn lookup<'m, K: Hash + Eq, V>(map: &'m HashMap<K, V>, key: &K) -> Option<&'m V> {
    #[cfg(test)]
    NAME_PROBES.set(NAME_PROBES.get() + 1);
    map.get(key)
}

pub(crate) fn contains<K: Hash + Eq>(set: &HashSet<K>, key: &K) -> bool {
    #[cfg(test)]
    NAME_PROBES.set(NAME_PROBES.get() + 1);
    set.contains(key)
}
