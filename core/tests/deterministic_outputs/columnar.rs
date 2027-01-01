use crate::support::{assert_all_same_bytes, tabular_is_deterministic};
use iqleb_core::{Codec, ConvertOptions, OutputFormat};

#[test]
fn msgpack_writer_is_deterministic() {
    tabular_is_deterministic(OutputFormat::Msgpack);
}

#[test]
fn bson_writer_is_deterministic() {
    tabular_is_deterministic(OutputFormat::Bson);
}

#[test]
fn cbor_writer_is_deterministic() {
    tabular_is_deterministic(OutputFormat::Cbor);
}

#[test]
fn arrow_writer_is_deterministic() {
    tabular_is_deterministic(OutputFormat::Arrow);
}

#[test]
fn parquet_writer_is_deterministic() {
    tabular_is_deterministic(OutputFormat::Parquet);
}

#[test]
fn parquet_writer_is_deterministic_with_parallel_row_groups_and_every_codec() {
    let dir = tempfile::tempdir().unwrap();
    let mut text = String::from("id,name,group\n");
    for row in 0..20_000 {
        text += &format!("{row},name {row},{}\n", row % 13);
    }
    let input = crate::common::write_file(dir.path(), "many.csv", text);
    let cases = [
        Codec::Snappy,
        Codec::Zstd { level: 3 },
        Codec::Gzip,
        Codec::Lz4,
        Codec::None,
    ]
    .map(|codec| {
        let options = ConvertOptions {
            to: OutputFormat::Parquet,
            codec,
            row_group_size: 1_024,
            parquet_jobs: Some(4),
            ..Default::default()
        };
        (input.clone(), options)
    });
    assert_all_same_bytes(&cases);
}
