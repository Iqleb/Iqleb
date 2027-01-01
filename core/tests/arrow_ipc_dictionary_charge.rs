#[path = "common/peak_alloc.rs"]
mod peak_alloc;

use peak_alloc::{peak_of, TrackingAllocator};
use std::fs::File;
use std::path::Path;
use std::sync::Arc;

use arrow::array::{ArrayRef, DictionaryArray, Int32Array, Int64Array, RecordBatch};
use arrow::datatypes::{DataType, Field, Int32Type, Schema};
use arrow::ipc::reader::FileReader;
use arrow::ipc::writer::FileWriter;
use iqleb_core::{ConvertOptions, OutputFormat};

#[global_allocator]
static ALLOCATOR: TrackingAllocator = TrackingAllocator;

const MIB: usize = 1024 * 1024;
const ENTRIES: usize = 18_000_000;

struct ArrowIpcReaderSeed(u64);

impl ArrowIpcReaderSeed {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
}

fn dictionary_file(dir: &Path, entries: usize) -> std::path::PathBuf {
    let mut seed = ArrowIpcReaderSeed(11);
    let values: ArrayRef = Arc::new(Int64Array::from_iter_values(
        (0..entries).map(|_| seed.next() as i64),
    ));
    let keys = Int32Array::from(vec![0, (entries - 1) as i32]);
    let column = DictionaryArray::<Int32Type>::try_new(keys, values).unwrap();
    let kind = DataType::Dictionary(Box::new(DataType::Int32), Box::new(DataType::Int64));
    let schema = Arc::new(Schema::new(vec![Field::new("c", kind, false)]));
    let batch = RecordBatch::try_new(schema.clone(), vec![Arc::new(column)]).unwrap();
    let path = dir.join(format!("entries_{entries}.arrow"));
    let mut writer = FileWriter::try_new(File::create(&path).unwrap(), &schema).unwrap();
    writer.write(&batch).unwrap();
    writer.finish().unwrap();
    path
}

fn decoder_peak(path: &Path) -> usize {
    peak_of(|| {
        let reader = FileReader::try_new(File::open(path).unwrap(), None).unwrap();
        let rows: usize = reader.map(|batch| batch.unwrap().num_rows()).sum();
        assert_eq!(rows, 2);
    })
    .1
}

fn charged_bytes(path: &Path) -> usize {
    std::env::set_var("IQLEB_MEMORY_BUDGET_MB", "128");
    let options = ConvertOptions {
        to: OutputFormat::Csv,
        ..Default::default()
    };
    let error = iqleb_core::convert(path, &path.with_extension("csv"), &options, |_| {})
        .expect_err("a budget below the charge refuses the file");
    assert_eq!(error.kind(), "needs-memory", "{error}");
    let message = error.to_string();
    let after = message
        .split("Arrow IPC dictionaries requires ")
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
fn the_charged_figure_covers_the_decoders_peak() {
    let dir = tempfile::tempdir().unwrap();
    let path = dictionary_file(dir.path(), ENTRIES);
    let peak = decoder_peak(&path);
    let charge = charged_bytes(&path);
    println!("{peak} {charge}");
    assert!(charge >= peak, "{charge} < {peak}");
}
