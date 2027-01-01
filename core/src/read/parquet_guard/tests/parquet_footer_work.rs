use super::super::footer::{footer_metadata_region, MAGIC};
use super::super::row_groups::{
    decode_oversized_footer, footer_with_row_groups, row_group_list, FOOTER_STEPS,
};
use arrow::array::{ArrayRef, RecordBatch};
use parquet::arrow::ArrowWriter;
use parquet::file::metadata::KeyValue;
use parquet::file::properties::WriterProperties;
use std::fs::File;
use std::path::Path;
use std::sync::Arc;

fn seeded_parquet_footer_family(dir: &Path, scale: usize) -> File {
    let groups = 33_000 * scale;
    let batch = RecordBatch::try_from_iter([(
        "a",
        Arc::new(arrow::array::Int64Array::from_iter_values(0..1)) as ArrayRef,
    )])
    .unwrap();
    let props = WriterProperties::builder()
        .set_key_value_metadata(Some(vec![KeyValue::new(
            "k".to_owned(),
            "v".repeat(groups * 100),
        )]))
        .build();
    let source = dir.join("source.parquet");
    let mut writer =
        ArrowWriter::try_new(File::create(&source).unwrap(), batch.schema(), Some(props)).unwrap();
    writer.write(&batch).unwrap();
    writer.close().unwrap();
    let bytes = std::fs::read(&source).unwrap();
    let region = footer_metadata_region(&bytes).unwrap();
    let list = row_group_list(region).unwrap().unwrap();
    let elements: Vec<_> = (0..groups).map(|_| list.elements[0].clone()).collect();
    let footer = footer_with_row_groups(region, &list, &elements);
    let mut out = bytes[..bytes.len() - 8 - region.len()].to_vec();
    out.extend_from_slice(&footer);
    out.extend_from_slice(&(footer.len() as u32).to_le_bytes());
    out.extend_from_slice(&MAGIC);
    let path = dir.join("family.parquet");
    std::fs::write(&path, out).unwrap();
    File::open(path).unwrap()
}

fn steps_at(scale: usize) -> usize {
    let dir = tempfile::tempdir().unwrap();
    let mut file = seeded_parquet_footer_family(dir.path(), scale);
    FOOTER_STEPS.with(|steps| steps.set(0));
    decode_oversized_footer(&mut file).unwrap().unwrap();
    FOOTER_STEPS.with(|steps| steps.get())
}

#[test]
fn parquet_footer_work_is_linear_at_n_and_8n() {
    let n = steps_at(1);
    let eight_n = steps_at(8);
    assert!(eight_n <= 8 * n + 4096, "steps(8N)={eight_n} steps(N)={n}");
}
