use super::*;
use arrow::datatypes::{Field, Schema};

pub(super) fn write_temp(content: &[u8]) -> (tempfile::TempDir, std::path::PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("input.csv");
    std::fs::write(&path, content).unwrap();
    (dir, path)
}

pub(super) fn schema_of(columns: usize, data_type: DataType) -> Schema {
    Schema::new(
        (0..columns)
            .map(|i| Field::new(format!("c{i}"), data_type.clone(), true))
            .collect::<Vec<_>>(),
    )
}

pub(super) fn ends(
    content: &[u8],
    targets: &[u64],
    delimiter: Option<u8>,
    start: u64,
) -> Option<Vec<(u64, usize)>> {
    let (_dir, path) = write_temp(content);
    let file = File::open(&path).unwrap();
    scan_record_ends(&file, targets, delimiter, start, usize::MAX).unwrap()
}
