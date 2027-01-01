use iqleb_core::{NoteKind, OutputFormat};
use serde_json::{json, Value};

use super::geopackage_support::{blob, wkb_point, Gpkg};
use super::support::{convert_file, staged_bytes, text_of};

fn collection(features: &[&str]) -> String {
    let features: Vec<String> = features
        .iter()
        .map(|members| format!(r#"{{"type":"Feature","geometry":null,{members}}}"#))
        .collect();
    format!(
        r#"{{"type":"FeatureCollection","features":[{}]}}"#,
        features.join(",")
    )
}

fn converted(features: &[&str], to: OutputFormat) -> String {
    let staged = staged_bytes("a.geojson", collection(features).as_bytes());
    text_of(&staged.input, to, None)
}

fn header(features: &[&str]) -> String {
    let csv = converted(features, OutputFormat::Csv);
    csv.lines().next().unwrap().to_owned()
}

fn written(text: &str) -> Vec<(Option<Value>, Value)> {
    let root: Value = serde_json::from_str(text).unwrap();
    root["features"]
        .as_array()
        .unwrap()
        .iter()
        .map(|feature| (feature.get("id").cloned(), feature["properties"].clone()))
        .collect()
}

#[test]
fn a_feature_id_alone_keeps_the_column_id_and_returns_to_the_feature() {
    let features = [
        r#""id":"f1","properties":{"n":"A"}"#,
        r#""properties":{"n":"B","id":null}"#,
    ];
    assert_eq!(
        converted(&features, OutputFormat::Csv),
        "geometry,id,n\n,f1,A\n,,B\n"
    );
    assert_eq!(
        written(&converted(&features, OutputFormat::Geojson)),
        [
            (Some(json!("f1")), json!({"n":"A"})),
            (None, json!({"n":"B"}))
        ]
    );
}

#[test]
fn an_id_property_without_feature_ids_stays_a_property() {
    assert_eq!(
        written(&converted(
            &[r#""properties":{"id":7}"#, r#""properties":{"id":null}"#],
            OutputFormat::Geojson
        )),
        [(None, json!({"id":7})), (None, json!({"id":null}))]
    );
}

#[test]
fn a_file_with_both_kinds_keeps_both() {
    let features = [
        r#""id":1,"properties":{"n":"A"}"#,
        r#""id":2,"properties":{"id":7}"#,
        r#""properties":{"id":8}"#,
    ];
    assert_eq!(
        converted(&features, OutputFormat::Csv),
        "geometry,feature_id,n,id\n,1,A,\n,2,,7\n,,,8\n"
    );
    assert_eq!(
        written(&converted(&features, OutputFormat::Geojson)),
        [
            (Some(json!(1)), json!({"n":"A"})),
            (Some(json!(2)), json!({"id":7})),
            (None, json!({"id":8})),
        ]
    );
}

#[test]
fn the_feature_id_column_takes_a_name_no_property_has() {
    assert_eq!(
        header(&[
            r#""id":1,"properties":{"id":7,"feature_id":"x"}"#,
            r#""id":2,"properties":{"feature_id_":null}"#,
        ]),
        "geometry,feature_id__,id,feature_id,feature_id_"
    );
    assert_eq!(
        header(&[r#""id":1,"properties":{"feature_id":"x"}"#]),
        "geometry,id,feature_id"
    );
}

#[test]
fn a_property_named_feature_id_stays_a_property() {
    assert_eq!(
        written(&converted(
            &[r#""properties":{"feature_id":"x"}"#],
            OutputFormat::Geojson
        )),
        [(None, json!({"feature_id":"x"}))]
    );
}

#[test]
fn a_feature_id_that_is_no_text_or_number_stays_in_properties() {
    assert_eq!(
        written(&converted(
            &[r#""id":true,"properties":{}"#],
            OutputFormat::Geojson
        )),
        [(None, json!({"id":true}))]
    );
}

#[test]
fn a_geopackage_attribute_named_id_stays_a_property() {
    let gpkg = Gpkg::simple(4326, vec![Some(blob(4326, &wkb_point(1.0, 2.0)))]);
    gpkg.conn
        .execute_batch("ALTER TABLE places ADD COLUMN id INTEGER DEFAULT 7")
        .unwrap();
    let (_dir, path) = gpkg.close();
    assert_eq!(
        written(&text_of(&path, OutputFormat::Geojson, None)),
        [(None, json!({"fid":1,"name":"p1","id":7}))]
    );
}

#[test]
fn kml_and_gpx_write_feature_id_as_any_other_attribute() {
    let staged = staged_bytes(
        "a.geojson",
        br#"{"type":"Feature","id":"f1","geometry":{"type":"Point","coordinates":[1,2]},"properties":{"id":7}}"#,
    );
    for (to, kept) in [
        (
            OutputFormat::Kml,
            [
                r#"<Data name="feature_id"><value>f1</value></Data>"#,
                r#"<Data name="id"><value>7</value></Data>"#,
            ],
        ),
        (OutputFormat::Gpx, [">f1</feature_id>", ">7</id>"]),
    ] {
        let text = text_of(&staged.input, to, None);
        for kept in kept {
            assert!(text.contains(kept), "{kept}: {text}");
        }
    }
}

#[test]
fn only_the_feature_id_field_is_marked_in_arrow_output() {
    let staged = staged_bytes(
        "a.geojson",
        collection(&[r#""id":1,"properties":{"id":7}"#]).as_bytes(),
    );
    let (output, report) = convert_file(&staged.input, OutputFormat::Arrow).unwrap();
    let reader =
        arrow::ipc::reader::FileReader::try_new(std::fs::File::open(output).unwrap(), None)
            .unwrap();
    let schema = reader.schema();
    let mark = |name: &str| {
        schema
            .field_with_name(name)
            .unwrap()
            .metadata()
            .get("iqleb.geojson.feature_id")
            .cloned()
    };
    assert_eq!(mark("feature_id").as_deref(), Some("true"));
    assert_eq!(mark("id"), None);
    assert!(report
        .note_details
        .iter()
        .all(|detail| detail.kind != NoteKind::GeodataDropped));
}
