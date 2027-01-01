use super::*;
use arrow::array::StringArray;
use arrow::datatypes::{DataType, Field, Schema};
use orc_rust::ArrowWriterBuilder;

#[test]
fn wide_text_opens_in_batches_below_the_default_size() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("wide.orc");
    let schema = Arc::new(Schema::new(vec![Field::new("t", DataType::Utf8, false)]));
    let wide = "x".repeat(10_240);
    let batch = RecordBatch::try_new(
        schema.clone(),
        vec![Arc::new(StringArray::from(vec![wide.as_str(); 4_000])) as _],
    )
    .unwrap();
    let mut writer = ArrowWriterBuilder::new(File::create(&path).unwrap(), schema)
        .try_build()
        .unwrap();
    writer.write(&batch).unwrap();
    writer.close().unwrap();
    add_text_statistics(&path, 4_000, 4_000 * 10_240);

    let mut source = open(&path).unwrap();
    let first = source.batches.next().unwrap().unwrap();
    assert!(first.num_rows() < 4_000, "{}", first.num_rows());
    assert!(first.num_rows() * 10_240 <= MAX_BATCH_BYTES / 2);
}

fn add_text_statistics(path: &Path, rows: u64, bytes: i64) {
    let data = std::fs::read(path).unwrap();
    let postscript_start = data.len() - 1 - *data.last().unwrap() as usize;
    let mut postscript =
        proto::PostScript::decode(&data[postscript_start..data.len() - 1]).unwrap();
    let footer_start = postscript_start - postscript.footer_length.unwrap() as usize;
    let mut footer = proto::Footer::decode(&data[footer_start..postscript_start]).unwrap();
    footer
        .statistics
        .resize_with(footer.types.len(), Default::default);
    footer.statistics[1] = proto::ColumnStatistics {
        number_of_values: Some(rows),
        string_statistics: Some(proto::StringStatistics {
            sum: Some(bytes),
            ..Default::default()
        }),
        ..Default::default()
    };
    let footer_bytes = footer.encode_to_vec();
    postscript.footer_length = Some(footer_bytes.len() as u64);
    let postscript_bytes = postscript.encode_to_vec();
    let mut packed = data[..footer_start].to_vec();
    packed.extend_from_slice(&footer_bytes);
    packed.extend_from_slice(&postscript_bytes);
    packed.push(postscript_bytes.len() as u8);
    std::fs::write(path, packed).unwrap();
}
