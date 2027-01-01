#[path = "common/peak_alloc.rs"]
mod peak_alloc;

use peak_alloc::{peak_of, TrackingAllocator};
use std::fs::File;
use std::path::Path;
use std::sync::Arc;

use arrow::array::{Array, ArrayRef, FixedSizeBinaryArray, ListArray, RecordBatch};
use arrow::buffer::OffsetBuffer;
use arrow::datatypes::{Field, Schema};
use iqleb_core::{ConvertOptions, OutputFormat};
use parquet::arrow::arrow_reader::ParquetRecordBatchReaderBuilder;
use parquet::arrow::ArrowWriter;
use parquet::basic::Compression;
use parquet::file::properties::WriterProperties;

#[global_allocator]
static ALLOCATOR: TrackingAllocator = TrackingAllocator;

const MIB: usize = 1024 * 1024;
const ELEMENTS: usize = 900_000;
const WIDTH: usize = 48;

struct ParquetReaderSeed(u64);

impl ParquetReaderSeed {
    fn next(&mut self) -> i32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 16) as i32
    }
}

fn one_list_row(dir: &Path, elements: usize) -> std::path::PathBuf {
    let mut seeded = ParquetReaderSeed(3);
    let bytes: Vec<u8> = (0..elements * WIDTH).map(|_| seeded.next() as u8).collect();
    let values: ArrayRef =
        Arc::new(FixedSizeBinaryArray::try_new(WIDTH as i32, bytes.into(), None).unwrap());
    let field = Arc::new(Field::new("item", values.data_type().clone(), true));
    let column = ListArray::new(field, OffsetBuffer::from_lengths([elements]), values, None);
    let schema = Arc::new(Schema::new(vec![Field::new(
        "c",
        column.data_type().clone(),
        true,
    )]));
    let batch = RecordBatch::try_new(schema.clone(), vec![Arc::new(column)]).unwrap();
    let path = dir.join(format!("row_{elements}.parquet"));
    let properties = WriterProperties::builder()
        .set_dictionary_enabled(false)
        .set_compression(Compression::UNCOMPRESSED)
        .build();
    let mut writer =
        ArrowWriter::try_new(File::create(&path).unwrap(), schema, Some(properties)).unwrap();
    writer.write(&batch).unwrap();
    writer.close().unwrap();
    path
}

fn decoder_peak(path: &Path) -> usize {
    let reader = ParquetRecordBatchReaderBuilder::try_new(File::open(path).unwrap()).unwrap();
    peak_of(|| {
        let rows: usize = reader.build().unwrap().map(|b| b.unwrap().num_rows()).sum();
        assert_eq!(rows, 1);
    })
    .1
}

fn charged_bytes(path: &Path, budget_mb: u64) -> usize {
    std::env::set_var("IQLEB_MEMORY_BUDGET_MB", budget_mb.to_string());
    let options = ConvertOptions {
        to: OutputFormat::Csv,
        ..Default::default()
    };
    let error = iqleb_core::convert(path, &path.with_extension("csv"), &options, |_| {})
        .expect_err("a budget below the charge refuses the file");
    assert_eq!(error.kind(), "needs-memory", "{error}");
    let message = error.to_string();
    let after = message
        .split("Parquet list row requires ")
        .nth(1)
        .unwrap_or_else(|| panic!("{message}"));
    let mib: usize = after
        .split(' ')
        .next()
        .unwrap()
        .replace(',', "")
        .parse()
        .unwrap();
    mib * MIB
}

#[test]
fn the_charged_figure_covers_the_decoders_peak_and_scales_with_the_row() {
    let dir = tempfile::tempdir().unwrap();
    let small = one_list_row(dir.path(), ELEMENTS);
    let large = one_list_row(dir.path(), 8 * ELEMENTS);
    let (small_peak, large_peak) = (decoder_peak(&small), decoder_peak(&large));
    let (small_charge, large_charge) = (charged_bytes(&small, 128), charged_bytes(&large, 128));
    assert!(small_charge >= small_peak, "{small_charge} < {small_peak}");
    assert!(large_charge >= large_peak, "{large_charge} < {large_peak}");
    assert!(
        large_charge >= 7 * small_charge && large_charge <= 9 * small_charge,
        "{small_charge} against {large_charge}"
    );
}
