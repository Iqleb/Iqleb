use iqleb_core::{NoteKind, OutputFormat};

use super::geopackage_support::{blob, wkb_point, Gpkg};
use super::support::{convert_file, staged_bytes, text_of};

const SPARSE: &str = r#"{"type":"FeatureCollection","features":[
{"type":"Feature","id":1,"geometry":{"type":"Point","coordinates":[1,2]},"properties":{"depth":null,"n":"A","late":null}},
{"type":"Feature","geometry":{"type":"Point","coordinates":[3,4]},"properties":{"n":null,"late":5}}
]}"#;

fn converted(to: OutputFormat) -> String {
    text_of(
        &staged_bytes("a.geojson", SPARSE.as_bytes()).input,
        to,
        None,
    )
}

fn features(text: &str) -> Vec<serde_json::Value> {
    let root: serde_json::Value = serde_json::from_str(text).unwrap();
    root["features"].as_array().unwrap().clone()
}

#[test]
fn a_property_that_is_null_in_every_feature_is_an_empty_column_in_its_own_place() {
    assert_eq!(
        converted(OutputFormat::Csv),
        "geometry,id,depth,n,late\nPOINT (1 2),1,,A,\nPOINT (3 4),,,,5\n"
    );
}

#[test]
fn geojson_output_writes_null_only_in_columns_every_feature_names() {
    let features = features(&text_of(
        &staged_bytes(
            "b.geojson",
            br#"{"type":"FeatureCollection","features":[
{"type":"Feature","id":1,"geometry":null,"properties":{"depth":null,"n":"A","late":null}},
{"type":"Feature","geometry":null,"properties":{"depth":null,"n":null}},
{"type":"Feature","geometry":null,"properties":{"late":5,"n":"C","depth":null}}
]}"#,
        )
        .input,
        OutputFormat::Geojson,
        None,
    ));
    let properties: Vec<_> = features.iter().map(|f| f["properties"].clone()).collect();
    assert_eq!(
        properties,
        [
            serde_json::json!({"depth":null,"n":"A"}),
            serde_json::json!({"depth":null,"n":null}),
            serde_json::json!({"depth":null,"n":"C","late":5}),
        ]
    );
    assert_eq!(features[0]["id"], 1);
    assert!(features[1].get("id").is_none());
}

#[test]
fn elements_a_kml_placemark_lacks_stay_out_of_geojson() {
    let features = features(&text_of(
        &staged_bytes(
            "a.kml",
            br#"<kml xmlns="http://www.opengis.net/kml/2.2"><Placemark><name>P</name></Placemark><Placemark><description>d</description></Placemark></kml>"#,
        )
        .input,
        OutputFormat::Geojson,
        None,
    ));
    assert_eq!(features[0]["properties"], serde_json::json!({"name":"P"}));
    assert_eq!(
        features[1]["properties"],
        serde_json::json!({"description":"d"})
    );
}

#[test]
fn a_null_geopackage_value_is_null_in_geojson() {
    let gpkg = Gpkg::simple(4326, vec![Some(blob(4326, &wkb_point(1.0, 2.0)))]);
    gpkg.conn
        .execute_batch("ALTER TABLE places ADD COLUMN depth REAL")
        .unwrap();
    let (_dir, path) = gpkg.close();
    let features = features(&text_of(&path, OutputFormat::Geojson, None));
    assert_eq!(
        features[0]["properties"],
        serde_json::json!({"fid":1,"name":"p1","depth":null})
    );
}

#[test]
fn kml_and_gpx_outputs_leave_empty_cells_out() {
    for (to, late) in [
        (OutputFormat::Kml, r#"<Data name="late">"#),
        (OutputFormat::Gpx, "</late>"),
    ] {
        let text = converted(to);
        assert!(!text.contains("depth"), "{text}");
        assert_eq!(text.matches(late).count(), 1, "{text}");
    }
}

#[test]
fn a_null_property_named_geometry_is_ignored() {
    let staged = staged_bytes(
        "a.geojson",
        br#"{"type":"Feature","geometry":null,"properties":{"geometry":null,"n":1}}"#,
    );
    let (output, report) = convert_file(&staged.input, OutputFormat::Csv).unwrap();
    assert_eq!(std::fs::read_to_string(output).unwrap(), "geometry,n\n,1\n");
    assert!(report
        .note_details
        .iter()
        .all(|detail| detail.kind != NoteKind::GeodataDropped));
}
