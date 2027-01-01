#![cfg(target_os = "linux")]

use crate::common::address_space::cap_address_space_above_current;
use crate::common::options::options_for;
use crate::common::parquet_footer::parquet_bytes;
use arrow::array::{RecordBatch, StringArray};
use iqleb_core::{convert, inspect, OutputFormat};
use parquet::basic::{Compression, Encoding};
use parquet::file::properties::{EnabledStatistics, WriterProperties};
use parquet::schema::types::ColumnPath;
use std::path::Path;
use std::process::Command;
use std::sync::Arc;

const CHILD_PATH: &str = "IQLEB_DATA_PAGE_PEAK_PATH";
const CHILD_COMMAND: &str = "IQLEB_DATA_PAGE_PEAK_COMMAND";
const VALUE_BYTES: usize = 40 * 1024 * 1024;
const VALUES: usize = 3;
const BUDGET_MB: u64 = 192;
const HEADROOM: u64 = 456 * 1024 * 1024;

fn data_page_of(encoding: Encoding, value_bytes: usize, values: usize) -> Vec<u8> {
    let texts: Vec<String> = (0..values)
        .map(|i| {
            let mut text = vec![b'a' + i as u8; value_bytes];
            text[value_bytes / 2] = b'z';
            String::from_utf8(text).unwrap()
        })
        .collect();
    let batch =
        RecordBatch::try_from_iter(vec![("s", Arc::new(StringArray::from(texts)) as _)]).unwrap();
    let properties = WriterProperties::builder()
        .set_dictionary_enabled(false)
        .set_column_encoding(ColumnPath::from("s"), encoding)
        .set_data_page_size_limit(usize::MAX / 2)
        .set_data_page_row_count_limit(usize::MAX / 2)
        .set_write_batch_size(values)
        .set_compression(Compression::UNCOMPRESSED)
        .set_statistics_enabled(EnabledStatistics::None)
        .build();
    parquet_bytes(&batch, Some(properties))
}

fn encoding_named(name: &str) -> Encoding {
    match name {
        "plain" => Encoding::PLAIN,
        "delta-length" => Encoding::DELTA_LENGTH_BYTE_ARRAY,
        _ => Encoding::DELTA_BYTE_ARRAY,
    }
}

fn refuse_in_child(path: &Path, command: &str) {
    cap_address_space_above_current(HEADROOM);
    let error = match command {
        "inspect" => inspect(path, None).map(|_| ()),
        _ => convert(
            path,
            &path.with_extension("csv"),
            &options_for(OutputFormat::Csv),
            |_| {},
        )
        .map(|_| ()),
    }
    .expect_err("the page holds its decoded copies beside its buffer");
    assert_eq!(error.kind(), "needs-memory", "{error}");
    assert!(
        error
            .to_string()
            .contains(&format!("limit is {BUDGET_MB} MiB")),
        "{error}"
    );
}

fn in_capped_child(name: &str, command: &str, file: impl FnOnce() -> Vec<u8>) {
    if let Ok(path) = std::env::var(CHILD_PATH) {
        refuse_in_child(Path::new(&path), &std::env::var(CHILD_COMMAND).unwrap());
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("in.parquet");
    std::fs::write(&path, file()).unwrap();
    let output = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", name, "--include-ignored", "--nocapture"])
        .env(CHILD_PATH, &path)
        .env(CHILD_COMMAND, command)
        .env("IQLEB_MEMORY_BUDGET_MB", BUDGET_MB.to_string())
        .env("MALLOC_ARENA_MAX", "1")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{name} did not finish cleanly ({:?}):\n{}{}",
        output.status,
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

macro_rules! refused {
    ($test:ident, $encoding:expr, $command:expr) => {
        #[test]
        fn $test() {
            in_capped_child(
                concat!("parquet_data_page_peak::", stringify!($test)),
                $command,
                || data_page_of(encoding_named($encoding), VALUE_BYTES, VALUES),
            );
        }
    };
}

refused!(a_plain_data_page_is_refused_by_inspect, "plain", "inspect");
refused!(a_plain_data_page_is_refused_by_convert, "plain", "convert");
refused!(
    a_delta_length_data_page_is_refused_by_inspect,
    "delta-length",
    "inspect"
);
refused!(
    a_delta_length_data_page_is_refused_by_convert,
    "delta-length",
    "convert"
);
refused!(
    a_delta_byte_array_data_page_is_refused_by_inspect,
    "delta-byte-array",
    "inspect"
);
refused!(
    a_delta_byte_array_data_page_is_refused_by_convert,
    "delta-byte-array",
    "convert"
);

#[test]
fn a_data_page_that_fits_with_its_copies_still_converts() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("in.parquet");
    for encoding in ["plain", "delta-length", "delta-byte-array"] {
        std::fs::write(
            &path,
            data_page_of(encoding_named(encoding), 2 * 1024 * 1024, VALUES),
        )
        .unwrap();
        assert_eq!(inspect(&path, None).unwrap().row_count, Some(VALUES as u64));
        convert(
            &path,
            &dir.path().join("out.csv"),
            &options_for(OutputFormat::Csv),
            |_| {},
        )
        .unwrap();
    }
}

fn row_dictionary() -> Vec<u8> {
    let batch = RecordBatch::try_from_iter(vec![(
        "s",
        Arc::new(StringArray::from(vec!["x".repeat(VALUE_BYTES)])) as _,
    )])
    .unwrap();
    let properties = WriterProperties::builder()
        .set_dictionary_page_size_limit(2 * VALUE_BYTES)
        .set_data_page_size_limit(2 * VALUE_BYTES)
        .set_compression(Compression::UNCOMPRESSED)
        .set_statistics_enabled(EnabledStatistics::None)
        .build();
    parquet_bytes(&batch, Some(properties))
}

#[test]
fn a_dictionary_page_row_is_refused_by_inspect() {
    in_capped_child(
        "parquet_data_page_peak::a_dictionary_page_row_is_refused_by_inspect",
        "inspect",
        row_dictionary,
    );
}

#[test]
fn a_dictionary_page_row_is_refused_by_convert() {
    in_capped_child(
        "parquet_data_page_peak::a_dictionary_page_row_is_refused_by_convert",
        "convert",
        row_dictionary,
    );
}
