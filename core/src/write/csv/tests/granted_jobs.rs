use super::super::batch::SHARED;
use super::*;
use crate::cancel::ConversionCancellation;
use crate::convert::resources::ResourceArbiter;
use crate::OutputFormat;

const MIB: usize = 1 << 20;

fn written(name: &str, first_column: &str, slots: usize) -> (Vec<u8>, usize) {
    let arbiter = ResourceArbiter::new(slots, 2048 * MIB);
    let _permit = arbiter
        .acquire(
            Path::new("data.parquet"),
            OutputFormat::Csv,
            &ConversionCancellation::new(),
        )
        .unwrap();
    let names = [first_column, "b", "c", "d", "e", "f"];
    let schema = Schema::new(
        names
            .map(|name| Field::new(name, DataType::Int64, true))
            .to_vec(),
    );
    let ids = Arc::new(Int64Array::from_iter_values(0..8192));
    let batch = RecordBatch::try_new(Arc::new(schema.clone()), vec![ids; 6]).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(name);
    let mut progress = ProgressThrottle::new(|_| {}, None, 0, None);
    SHARED.set(0);
    write(
        source(schema, vec![batch.clone(), batch]),
        Path::new("test input"),
        Destination {
            path: &path,
            display: &path,
        },
        b',',
        false,
        true,
        LineEnding::Lf,
        &mut progress,
    )
    .unwrap();
    (std::fs::read(path).unwrap(), SHARED.get())
}

#[test]
fn the_granted_jobs_format_each_batch_and_keep_the_bytes() {
    for first_column in ["a", "sep=;", "\u{feff}a", "\u{feff}"] {
        let (single, unshared) = written("out.csv", first_column, 1);
        let (shared, slices) = written("out.csv", first_column, 4);
        assert_eq!((unshared, slices), (0, 6));
        assert!(single == shared, "{first_column:?}");
        let lines = shared.iter().filter(|&&byte| byte == b'\n').count();
        assert_eq!(lines, 1 + 2 * 8192, "{first_column:?}");
    }
}

#[test]
fn compressed_output_has_the_same_bytes_with_any_number_of_slots() {
    for extension in ["gz", "zst", "bz2", "xz", "lzma"] {
        let name = format!("out.csv.{extension}");
        let (single, _) = written(&name, "a", 1);
        let (several, slices) = written(&name, "a", 4);
        assert_eq!(slices, 0, "{extension}");
        assert!(single == several, "{extension}");
    }
}
