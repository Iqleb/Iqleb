use super::avro_support::{append_avro_long, write_raw_ocf};
use crate::common::damage_sweep::sweep_flips_and_cuts;
use iqleb_core::OutputFormat;

fn avro_file() -> Vec<u8> {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("valid.avro");
    let mut payload = Vec::new();
    for id in 0..3 {
        append_avro_long(&mut payload, id);
        append_avro_long(&mut payload, 2);
        payload.extend(b"hi");
    }
    write_raw_ocf(
        &path,
        r#"{"type":"record","name":"$Row","fields":[{"name":"id","type":"long"},{"name":"name","type":"string"}]}"#,
        3,
        &payload,
    );
    std::fs::read(path).unwrap()
}

#[test]
fn seeded_byte_flips_and_cuts_of_a_small_avro_file_never_get_library_text() {
    sweep_flips_and_cuts(
        "avro_schema_damage_wording::seeded_byte_flips_and_cuts_of_a_small_avro_file_never_get_library_text",
        "damaged.avro",
        &avro_file(),
        OutputFormat::Csv,
        false,
    );
}
