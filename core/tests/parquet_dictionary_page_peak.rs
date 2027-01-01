#![cfg(target_os = "linux")]

use super::declared_size_preflight::{
    dictionary_page, flat_schema, parquet, sized_data_page, Chunk, FIXED_LEN_BYTE_ARRAY,
};
use crate::common::address_space::cap_address_space_above_current;
use crate::common::options::options_for;
use crate::common::parquet_footer::parquet_bytes;
use arrow::array::{RecordBatch, StringArray};
use iqleb_core::{convert, inspect, OutputFormat};
use parquet::basic::Compression;
use parquet::file::properties::{EnabledStatistics, WriterProperties};
use std::path::Path;
use std::process::Command;
use std::sync::Arc;

const CHILD_PATH: &str = "IQLEB_DICTIONARY_PEAK_PATH";
const CHILD_COMMAND: &str = "IQLEB_DICTIONARY_PEAK_COMMAND";
const ENTRY_BYTES: usize = 128 * 1024 * 1024;
const BUDGET_MB: u64 = 192;
const FIXED_WIDTH: usize = 1024;
const FIXED_ENTRIES: usize = 60 * 1024;
const FIXED_PAGE_BYTES: usize = FIXED_WIDTH * FIXED_ENTRIES;
const FIXED_BUDGET_MB: u64 = 96;
const HEADROOM: u64 = 456 * 1024 * 1024;

fn one_entry_dictionary(codec: Compression) -> Vec<u8> {
    dictionary_of(codec, ENTRY_BYTES)
}

fn dictionary_of(codec: Compression, entry_bytes: usize) -> Vec<u8> {
    let text = String::from_utf8(vec![b'x'; entry_bytes - 4]).unwrap();
    let batch =
        RecordBatch::try_from_iter(vec![("s", Arc::new(StringArray::from(vec![text])) as _)])
            .unwrap();
    let properties = WriterProperties::builder()
        .set_compression(codec)
        .set_dictionary_page_size_limit(2 * entry_bytes)
        .set_data_page_size_limit(2 * entry_bytes)
        .set_statistics_enabled(EnabledStatistics::None)
        .build();
    parquet_bytes(&batch, Some(properties))
}

fn fixed_length_dictionary() -> Vec<u8> {
    let page = vec![0u8; FIXED_PAGE_BYTES];
    let compressed = zstd::encode_all(&page[..], 3).unwrap();
    let indices = zstd::encode_all(&[1u8, 16, 0][..], 3).unwrap();
    parquet(Chunk {
        schema: flat_schema(FIXED_LEN_BYTE_ARRAY, Some(FIXED_WIDTH as i32)),
        path: vec!["a"],
        physical: FIXED_LEN_BYTE_ARRAY,
        codec: 6,
        dictionary: Some(dictionary_page(
            FIXED_ENTRIES as i32,
            FIXED_PAGE_BYTES as i32,
            &compressed,
        )),
        data: sized_data_page(8, 8, 3, &indices),
        values: 8,
        rows: 8,
    })
}

fn refuse_in_child(path: &Path, command: &str) {
    if command == "fixed" {
        inspect(path, None).expect("a fixed-length dictionary is charged once");
        return;
    }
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
    .expect_err("the page needs twice its declared size");
    assert_eq!(error.kind(), "needs-memory", "{error}");
    assert!(
        error
            .to_string()
            .contains(&format!("limit is {BUDGET_MB} MiB")),
        "{error}"
    );
}

fn in_capped_child(name: &str, codec: Compression, command: &str) {
    if let Ok(path) = std::env::var(CHILD_PATH) {
        refuse_in_child(Path::new(&path), &std::env::var(CHILD_COMMAND).unwrap());
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("in.parquet");
    let fixed = command == "fixed";
    let bytes = if fixed {
        fixed_length_dictionary()
    } else {
        one_entry_dictionary(codec)
    };
    std::fs::write(&path, bytes).unwrap();
    let output = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", name, "--include-ignored", "--nocapture"])
        .env(CHILD_PATH, &path)
        .env(CHILD_COMMAND, command)
        .env(
            "IQLEB_MEMORY_BUDGET_MB",
            if fixed { FIXED_BUDGET_MB } else { BUDGET_MB }.to_string(),
        )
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
    ($test:ident, $codec:expr, $command:expr) => {
        #[test]
        fn $test() {
            in_capped_child(
                concat!("parquet_dictionary_page_peak::", stringify!($test)),
                $codec,
                $command,
            );
        }
    };
}

refused!(
    an_uncompressed_dictionary_page_is_refused_by_inspect,
    Compression::UNCOMPRESSED,
    "inspect"
);
refused!(
    an_uncompressed_dictionary_page_is_refused_by_convert,
    Compression::UNCOMPRESSED,
    "convert"
);
refused!(
    a_snappy_dictionary_page_is_refused_by_inspect,
    Compression::SNAPPY,
    "inspect"
);
refused!(
    a_snappy_dictionary_page_is_refused_by_convert,
    Compression::SNAPPY,
    "convert"
);
refused!(
    a_gzip_dictionary_page_is_refused_by_inspect,
    Compression::GZIP(Default::default()),
    "inspect"
);
refused!(
    a_gzip_dictionary_page_is_refused_by_convert,
    Compression::GZIP(Default::default()),
    "convert"
);
refused!(
    a_zstd_dictionary_page_is_refused_by_inspect,
    Compression::ZSTD(Default::default()),
    "inspect"
);
refused!(
    a_zstd_dictionary_page_is_refused_by_convert,
    Compression::ZSTD(Default::default()),
    "convert"
);
refused!(
    a_brotli_dictionary_page_is_refused_by_inspect,
    Compression::BROTLI(Default::default()),
    "inspect"
);
refused!(
    a_brotli_dictionary_page_is_refused_by_convert,
    Compression::BROTLI(Default::default()),
    "convert"
);
refused!(
    an_lz4_raw_dictionary_page_is_refused_by_inspect,
    Compression::LZ4_RAW,
    "inspect"
);
refused!(
    an_lz4_raw_dictionary_page_is_refused_by_convert,
    Compression::LZ4_RAW,
    "convert"
);

#[test]
fn a_dictionary_page_that_fits_twice_still_converts() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("in.parquet");
    for codec in [
        Compression::UNCOMPRESSED,
        Compression::ZSTD(Default::default()),
    ] {
        std::fs::write(&path, dictionary_of(codec, 8 * 1024 * 1024)).unwrap();
        let rows = inspect(&path, None).unwrap().row_count;
        assert_eq!(rows, Some(1));
        convert(
            &path,
            &dir.path().join("out.csv"),
            &options_for(OutputFormat::Csv),
            |_| {},
        )
        .unwrap();
    }
}

#[test]
fn a_fixed_length_dictionary_page_is_charged_once() {
    in_capped_child(
        "parquet_dictionary_page_peak::a_fixed_length_dictionary_page_is_charged_once",
        Compression::UNCOMPRESSED,
        "fixed",
    );
}
