use super::support::{copy_fixture, every_route_round_trips, to};
use apache_avro::types::Value;
use apache_avro::{Codec, Schema, Writer};
use iqleb_core::{InputFormat, OutputFormat};

#[test]
fn every_avro_route_round_trips() {
    let dir = tempfile::tempdir().unwrap();
    let schema = Schema::parse_str(
        r#"{"type":"record","name":"R","fields":[{"name":"id","type":"long"},{"name":"name","type":"string"}]}"#,
    )
    .unwrap();
    let source = dir.path().join("people.avro");
    let mut writer = Writer::with_codec(
        &schema,
        std::fs::File::create(&source).unwrap(),
        Codec::Null,
    )
    .unwrap();
    for (id, name) in [(1, "Amina"), (2, "Omar")] {
        writer
            .append_value(Value::Record(vec![
                ("id".into(), Value::Long(id)),
                ("name".into(), Value::String(name.into())),
            ]))
            .unwrap();
    }
    writer.flush().unwrap();
    drop(writer);
    every_route_round_trips(InputFormat::Avro, &source, &to(OutputFormat::Jsonl));
}

#[test]
fn every_orc_route_round_trips() {
    let dir = tempfile::tempdir().unwrap();
    let source = copy_fixture(dir.path(), "orc-hardening/empty-struct/es.orc", "es.orc");
    every_route_round_trips(InputFormat::Orc, &source, &to(OutputFormat::Jsonl));
}
