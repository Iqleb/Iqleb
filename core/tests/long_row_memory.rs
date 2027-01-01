use std::sync::Mutex;

#[path = "common/peak_alloc.rs"]
mod peak_alloc;

use peak_alloc::{peak_of, TrackingAllocator};

static SERIAL: Mutex<()> = Mutex::new(());

#[global_allocator]
static ALLOCATOR: TrackingAllocator = TrackingAllocator;

#[test]
fn long_csv_rows_convert_to_parquet_with_bounded_memory() {
    use std::io::Write;

    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());

    const ROWS: usize = 9_000;
    std::env::set_var("IQLEB_TEXT_PARALLEL_JOBS", "2");
    std::env::set_var("IQLEB_PARQUET_JOBS", "2");
    let dir = tempfile::tempdir().unwrap();
    let csv = dir.path().join("notes.csv");
    {
        let mut writer = std::io::BufWriter::new(std::fs::File::create(&csv).unwrap());
        writeln!(writer, "i,note").unwrap();
        let note = "0123456789abcdef".repeat(9_000 / 16);
        for i in 0..ROWS {
            writeln!(writer, "{i},{note}").unwrap();
        }
        writer.flush().unwrap();
    }

    let output = dir.path().join("notes.parquet");
    let options = iqleb_core::ConvertOptions {
        to: iqleb_core::OutputFormat::Parquet,
        ..Default::default()
    };
    let (result, peak) = peak_of(|| iqleb_core::convert(&csv, &output, &options, |_| {}));
    eprintln!(
        "long-row CSV to Parquet peak heap: {} MiB",
        peak / (1024 * 1024)
    );

    assert_eq!(
        result.expect("long-row conversion succeeds").rows,
        ROWS as u64
    );
    let cap = 400 * 1024 * 1024;
    assert!(
        peak < cap,
        "peak heap {} MiB exceeded cap {} MiB",
        peak / (1024 * 1024),
        cap / (1024 * 1024),
    );
}

#[test]
fn long_cell_csv_converts_to_jsonl_with_heap_independent_of_file_size() {
    use std::io::Write;

    const ROWS: usize = 2_000;
    const CELL_BYTES: usize = 60_000;
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let dir = tempfile::tempdir().unwrap();
    let csv = dir.path().join("long.csv");
    {
        let mut writer = std::io::BufWriter::new(std::fs::File::create(&csv).unwrap());
        writeln!(writer, "id,body").unwrap();
        let cell = "0123456789abcdef ".repeat(CELL_BYTES / 17);
        for i in 0..ROWS {
            writeln!(writer, "{i},\"{cell}{i}\"").unwrap();
        }
        writer.flush().unwrap();
    }
    let input_bytes = std::fs::metadata(&csv).unwrap().len() as usize;
    let options = iqleb_core::ConvertOptions {
        to: iqleb_core::OutputFormat::Jsonl,
        ..Default::default()
    };
    let cap = 100 * 1024 * 1024;
    assert!(input_bytes > 100 * 1024 * 1024);

    for (label, min_bytes) in [("parallel", "8388608"), ("sequential", "999999999999")] {
        std::env::set_var("IQLEB_TEXT_PARALLEL_MIN_BYTES", min_bytes);
        let output = dir.path().join(format!("{label}.jsonl"));
        let (result, peak) = peak_of(|| iqleb_core::convert(&csv, &output, &options, |_| {}));
        let report = result.unwrap();
        assert_eq!(report.rows, ROWS as u64, "{label}");
        assert!(
            peak < cap,
            "{label}: peak heap {} MiB exceeded {} MiB for a {} MiB input",
            peak / (1024 * 1024),
            cap / (1024 * 1024),
            input_bytes / (1024 * 1024),
        );
    }
}

#[test]
fn long_value_jsonl_converts_to_parquet_with_heap_independent_of_file_size() {
    use std::io::Write;

    const ROWS: usize = 1_800;
    const VALUE_BYTES: usize = 100_000;
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    std::env::set_var("IQLEB_PARQUET_JOBS", "2");
    let dir = tempfile::tempdir().unwrap();
    let jsonl = dir.path().join("long.jsonl");
    {
        let mut writer = std::io::BufWriter::new(std::fs::File::create(&jsonl).unwrap());
        let value = "0123456789abcdef ".repeat(VALUE_BYTES / 17);
        for i in 0..ROWS {
            writeln!(writer, "{{\"id\":{i},\"body\":\"{value}{i}\"}}").unwrap();
        }
        writer.flush().unwrap();
    }
    let input_bytes = std::fs::metadata(&jsonl).unwrap().len() as usize;
    let options = iqleb_core::ConvertOptions {
        to: iqleb_core::OutputFormat::Parquet,
        ..Default::default()
    };
    let cap = 150 * 1024 * 1024;
    assert!(input_bytes > cap);

    for (label, min_bytes) in [("parallel", "8388608"), ("sequential", "999999999999")] {
        std::env::set_var("IQLEB_TEXT_PARALLEL_MIN_BYTES", min_bytes);
        let output = dir.path().join(format!("{label}.parquet"));
        let (result, peak) = peak_of(|| iqleb_core::convert(&jsonl, &output, &options, |_| {}));
        let report = result.unwrap();
        eprintln!("{label}: peak heap {} MiB", peak / (1024 * 1024));
        assert_eq!(report.rows, ROWS as u64, "{label}");
        assert!(
            peak < cap,
            "{label}: peak heap {} MiB exceeded {} MiB for a {} MiB input",
            peak / (1024 * 1024),
            cap / (1024 * 1024),
            input_bytes / (1024 * 1024),
        );
    }
}

#[test]
fn a_long_struct_name_is_not_copied_for_every_date_below_it() {
    use arrow::array::{ArrayRef, Date32Array, RecordBatch, StructArray};
    use arrow::datatypes::{DataType, Field, Fields};
    use std::sync::Arc;

    const MEMBERS: usize = 1_000;
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("dates.arrow");
    let fields: Fields = (0..MEMBERS)
        .map(|n| Field::new(format!("d{n}"), DataType::Date32, true))
        .collect();
    let day: ArrayRef = Arc::new(Date32Array::from(vec![0]));
    let dates: ArrayRef = Arc::new(StructArray::new(fields, vec![day; MEMBERS], None));
    let name = "n".repeat(512 * 1024);
    let batch = RecordBatch::try_from_iter([(name.as_str(), dates)]).unwrap();
    let file = std::fs::File::create(&input).unwrap();
    let mut writer = arrow::ipc::writer::FileWriter::try_new(file, &batch.schema()).unwrap();
    writer.write(&batch).unwrap();
    writer.finish().unwrap();
    drop(writer);

    let output = dir.path().join("dates.jsonl");
    let options = iqleb_core::ConvertOptions {
        to: iqleb_core::OutputFormat::Jsonl,
        ..Default::default()
    };
    let (result, peak) = peak_of(|| iqleb_core::convert(&input, &output, &options, |_| {}));
    let report = result.unwrap();
    assert_eq!(report.rows, 1);
    let cap = 100 * 1024 * 1024;
    assert!(peak < cap, "peak heap {} MiB", peak / (1024 * 1024));
}
