#[path = "common/peak_alloc.rs"]
mod peak_alloc;

use peak_alloc::{TrackingAllocator, LIVE, PEAK};
use std::sync::atomic::Ordering;

#[global_allocator]
static ALLOCATOR: TrackingAllocator = TrackingAllocator;

#[test]
fn one_giant_row_group_reads_with_bounded_memory() {
    use std::io::Write;

    let dir = tempfile::tempdir().unwrap();

    const ROWS: usize = 1_500_000;
    let csv = dir.path().join("source.csv");
    {
        let file = std::fs::File::create(&csv).unwrap();
        let mut writer = std::io::BufWriter::new(file);
        writeln!(writer, "id,name,score,note").unwrap();
        for i in 0..ROWS {
            writeln!(
                writer,
                "{i},user_{i},{}.5,padding-padding-padding-padding-{i}",
                i % 1000,
            )
            .unwrap();
        }
        writer.flush().unwrap();
    }

    let fixture = dir.path().join("one_row_group.parquet");
    {
        use arrow::datatypes::{DataType, Field, Schema};
        use parquet::arrow::ArrowWriter;
        use parquet::file::properties::WriterProperties;
        use std::sync::Arc;

        let schema = Arc::new(Schema::new(vec![
            Field::new("id", DataType::Int64, false),
            Field::new("name", DataType::Utf8, false),
            Field::new("score", DataType::Float64, false),
            Field::new("note", DataType::Utf8, false),
        ]));
        let reader = arrow::csv::ReaderBuilder::new(schema.clone())
            .with_header(true)
            .build(std::fs::File::open(&csv).unwrap())
            .unwrap();
        let props = WriterProperties::builder()
            .set_max_row_group_row_count(Some(ROWS + 1))
            .build();
        let mut writer = ArrowWriter::try_new(
            std::fs::File::create(&fixture).unwrap(),
            schema,
            Some(props),
        )
        .unwrap();
        for batch in reader {
            writer.write(&batch.unwrap()).unwrap();
        }
        assert_eq!(writer.close().unwrap().num_row_groups(), 1);
    }

    PEAK.store(LIVE.load(Ordering::Relaxed), Ordering::Relaxed);
    let baseline = PEAK.load(Ordering::Relaxed);
    let output = dir.path().join("roundtrip.csv");
    let read_options = iqleb_core::ConvertOptions {
        to: iqleb_core::OutputFormat::Csv,
        ..Default::default()
    };
    let report = iqleb_core::convert(&fixture, &output, &read_options, |_| {})
        .expect("large-row-group conversion succeeds");
    let peak = PEAK.load(Ordering::Relaxed);

    assert_eq!(report.rows, ROWS as u64);

    let peak_during = peak.saturating_sub(baseline.min(peak)) + baseline;
    let cap = 48 * 1024 * 1024;
    assert!(
        peak_during < cap,
        "peak heap {} MB exceeded cap {} MB while reading a single {}-row row group",
        peak_during / (1024 * 1024),
        cap / (1024 * 1024),
        ROWS,
    );
}
