#[path = "common/peak_alloc.rs"]
mod peak_alloc;

use peak_alloc::{peak_of, TrackingAllocator};
use std::fs::File;
use std::path::Path;
use std::sync::Arc;

use arrow::datatypes::{DataType, Field, Schema};
use arrow::ipc::reader::FileReader;
use arrow::ipc::writer::FileWriter;
use iqleb_core::{ConvertOptions, OutputFormat};

#[global_allocator]
static ALLOCATOR: TrackingAllocator = TrackingAllocator;

const MIB: usize = 1024 * 1024;
const COLUMNS: usize = 170_000;

fn columns_file(dir: &Path, columns: usize) -> std::path::PathBuf {
    let kind = DataType::Dictionary(Box::new(DataType::Int32), Box::new(DataType::Utf8));
    let fields: Vec<Field> = (0..columns)
        .map(|c| Field::new(format!("column_{c}"), kind.clone(), false))
        .collect();
    let schema = Arc::new(Schema::new(fields));
    let path = dir.join(format!("columns_{columns}.arrow"));
    let mut writer = FileWriter::try_new(File::create(&path).unwrap(), &schema).unwrap();
    writer.finish().unwrap();
    path
}

fn decoder_peak(path: &Path) -> usize {
    peak_of(|| {
        let reader = FileReader::try_new(File::open(path).unwrap(), None).unwrap();
        let columns = reader.schema().fields().len();
        assert!(columns > 0);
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
        .split("Arrow IPC schema requires ")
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
    let path = columns_file(dir.path(), COLUMNS);
    let peak = decoder_peak(&path);
    let charge = charged_bytes(&path);
    println!("{peak} {charge}");
    assert!(charge >= peak, "{charge} < {peak}");
}
