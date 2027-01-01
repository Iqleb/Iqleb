use super::support::{converted, every_route_round_trips, to, write};
use iqleb_core::{InputFormat, OutputFormat};

const ROWS: &str = concat!(
    r#"{"id":1,"name":"Amina","score":87.5,"ok":true}"#,
    "\n",
    r#"{"id":2,"name":"Omar","score":63.25,"ok":false}"#,
    "\n",
);

#[test]
fn every_msgpack_bson_and_cbor_route_round_trips() {
    for (input, written_as) in [
        (InputFormat::Msgpack, OutputFormat::Msgpack),
        (InputFormat::Bson, OutputFormat::Bson),
        (InputFormat::Cbor, OutputFormat::Cbor),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let jsonl = write(dir.path(), "people.jsonl", ROWS.as_bytes());
        let source = converted(&jsonl, &to(written_as), "source");
        every_route_round_trips(input, &source, &to(OutputFormat::Jsonl));
    }
}
