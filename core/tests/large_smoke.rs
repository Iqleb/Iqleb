#[path = "common/peak_alloc.rs"]
mod peak_alloc;

use peak_alloc::{peak_of, TrackingAllocator};
use std::io::Write;

#[global_allocator]
static ALLOCATOR: TrackingAllocator = TrackingAllocator;

#[test]
fn six_hundred_thousand_rows_convert_with_bounded_memory() {
    let _serial = serial();
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("large.csv");

    const ROWS: usize = 600_000;
    {
        let file = std::fs::File::create(&input).unwrap();
        let mut writer = std::io::BufWriter::new(file);
        writeln!(writer, "id,name,score,active,note").unwrap();
        for i in 0..ROWS {
            writeln!(
                writer,
                "{i},user_{i},{}.25,{},padding-padding-padding-{i}",
                i % 1000,
                i % 2 == 0
            )
            .unwrap();
        }
        writer.flush().unwrap();
    }
    let input_size = std::fs::metadata(&input).unwrap().len();

    let output = dir.path().join("large.parquet");
    let mut last_progress: Option<iqleb_core::Progress> = None;
    let (report, peak) = peak_of(|| {
        iqleb_core::convert(
            &input,
            &output,
            &iqleb_core::ConvertOptions::default(),
            |progress| last_progress = Some(progress),
        )
        .expect("large conversion succeeds")
    });

    assert_eq!(report.rows, ROWS as u64);
    let last = last_progress.expect("progress reported at least once");
    assert_eq!(last.rows, ROWS as u64, "progress reports final total");
    assert_eq!(last.bytes_read, Some(input_size));
    assert_eq!(last.total_bytes, input_size);
    assert_eq!(last.fraction(), Some(1.0));
    assert!(report.output_bytes > 0);

    let jobs = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(1);
    let cap = 24 * 1024 * 1024 + jobs * 6 * 1024 * 1024;
    assert!(
        peak < cap,
        "peak heap {} MB exceeded cap {} MB (input {} MB, {jobs} jobs)",
        peak / (1024 * 1024),
        cap / (1024 * 1024),
        input_size / (1024 * 1024),
    );
}

static SERIAL: std::sync::Mutex<()> = std::sync::Mutex::new(());
const WIDE_PEAK_CAP: usize = 128 * 1024 * 1024;
const SEVENTY_THOUSAND_COLUMNS_PEAK_CAP: usize = 160 * 1024 * 1024;

fn serial() -> std::sync::MutexGuard<'static, ()> {
    SERIAL.lock().unwrap_or_else(|e| e.into_inner())
}

fn write_wide(path: &std::path::Path, columns: usize, rows: usize, cell: impl Fn(usize) -> String) {
    let mut writer = std::io::BufWriter::new(std::fs::File::create(path).unwrap());
    write!(writer, "id").unwrap();
    for c in 0..columns {
        write!(writer, ",c{c}").unwrap();
    }
    writeln!(writer).unwrap();
    for r in 0..rows {
        write!(writer, "r{r}").unwrap();
        for c in 0..columns {
            write!(writer, ",{}", cell(r * columns + c)).unwrap();
        }
        writeln!(writer).unwrap();
    }
    writer.flush().unwrap();
}

fn convert_peak(
    input: &std::path::Path,
    output: &std::path::Path,
    to: iqleb_core::OutputFormat,
) -> (u64, usize) {
    let (report, peak) = peak_of(|| {
        iqleb_core::convert(
            input,
            output,
            &iqleb_core::ConvertOptions {
                to,
                ..Default::default()
            },
            |_| {},
        )
        .expect("wide conversion succeeds")
    });
    (report.rows, peak)
}

fn assert_under_cap(peak: usize) {
    assert_peak_under(peak, WIDE_PEAK_CAP);
}

fn assert_peak_under(peak: usize, cap: usize) {
    assert!(
        peak < cap,
        "peak heap {} MiB exceeded {} MiB",
        peak / (1024 * 1024),
        cap / (1024 * 1024)
    );
}

#[test]
fn one_row_sixteen_thousand_columns_convert_to_arrow_within_cap() {
    let _serial = serial();
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("w16384.csv");
    write_wide(&input, 16_384, 1, |_| "1".to_string());
    let (rows, peak) = convert_peak(
        &input,
        &dir.path().join("w16384-out.arrow"),
        iqleb_core::OutputFormat::Arrow,
    );
    assert_eq!(rows, 1);
    assert_under_cap(peak);
}

#[test]
fn one_row_seventy_thousand_columns_convert_to_arrow_within_cap() {
    let _serial = serial();
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("w70000.csv");
    write_wide(&input, 70_000, 1, |_| "1".to_string());
    let (rows, peak) = convert_peak(
        &input,
        &dir.path().join("w70000-out.arrow"),
        iqleb_core::OutputFormat::Arrow,
    );
    assert_eq!(rows, 1);
    assert_peak_under(peak, SEVENTY_THOUSAND_COLUMNS_PEAK_CAP);
}

#[test]
fn gzip_wide_csv_converts_to_arrow_within_cap() {
    let _serial = serial();
    let dir = tempfile::tempdir().unwrap();
    let plain = dir.path().join("floats.csv");
    write_wide(&plain, 20_000, 20, |i| {
        format!("{}.{:03}", i % 10, i % 1000)
    });
    let input = dir.path().join("floats.csv.gz");
    let mut encoder = flate2::write::GzEncoder::new(
        std::fs::File::create(&input).unwrap(),
        flate2::Compression::fast(),
    );
    encoder.write_all(&std::fs::read(&plain).unwrap()).unwrap();
    encoder.finish().unwrap();
    let (rows, peak) = convert_peak(
        &input,
        &dir.path().join("floats-gz-out.arrow"),
        iqleb_core::OutputFormat::Arrow,
    );
    assert_eq!(rows, 20);
    assert_under_cap(peak);
}

#[test]
fn wide_csv_converts_to_parquet_within_cap() {
    let _serial = serial();
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("scores.csv");
    write_wide(&input, 1_000, 200, |i| {
        format!("{}.{:03}", i % 10, i % 1000)
    });
    let (rows, peak) = convert_peak(
        &input,
        &dir.path().join("scores.parquet"),
        iqleb_core::OutputFormat::Parquet,
    );
    assert_eq!(rows, 200);
    assert_under_cap(peak);
}

#[test]
fn twenty_thousand_integer_columns_inspect_and_convert_within_cap() {
    let _serial = serial();
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("counts.csv");
    write_wide(&input, 20_000, 30, |i| (i % 1000).to_string());
    let (info, inspect_peak) = peak_of(|| iqleb_core::inspect(&input, None).expect("inspect"));
    assert_eq!(info.columns.len(), 20_001);
    assert_under_cap(inspect_peak);
    let (rows, peak) = convert_peak(
        &input,
        &dir.path().join("counts-out.arrow"),
        iqleb_core::OutputFormat::Arrow,
    );
    assert_eq!(rows, 30);
    assert_under_cap(peak);
}
