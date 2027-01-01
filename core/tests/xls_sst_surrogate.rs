#[path = "xls_sst_surrogate/continue_records.rs"]
mod continue_records;
#[path = "xls_sst_surrogate/excel_95_text.rs"]
mod excel_95_text;
#[path = "xls_sst_surrogate/format_records.rs"]
mod format_records;
#[path = "xls_sst_surrogate/serial_dates.rs"]
mod serial_dates;
#[path = "xls_sst_surrogate/sheet_restore.rs"]
mod sheet_restore;
#[path = "xls_sst_surrogate/support.rs"]
mod support;

pub(crate) use support::{
    assert_round_trip, biff5_workbook, converted, directory_entry, plain, record, text_column,
    workbook, Entry,
};
