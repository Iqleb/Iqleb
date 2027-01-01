use iqleb_core::OutputFormat;

use super::support::{convert_file, convert_table, dropped_count, staged_bytes, text_of};

const ZM: &[u8] = br#"{"type":"FeatureCollection","features":[{"type":"Feature","geometry":{"type":"LineString","coordinates":[[1,2,3,4],[5,6,7,8]]},"properties":{"name":"line"}}]}"#;

#[test]
fn geojson_to_kml_keeps_attributes_as_extended_data_and_places_a_geometry() {
    let staged = staged_bytes(
        "a.geojson",
        r#"{"type":"FeatureCollection","features":[{"type":"Feature","id":7,"geometry":{"type":"Point","coordinates":[31.2,30.0]},"properties":{"name":"القاهرة","pop":9}}]}"#
            .as_bytes(),
    );
    let (output, _) = convert_file(&staged.input, OutputFormat::Kml).unwrap();
    let kml = std::fs::read_to_string(output).unwrap();
    assert!(kml.contains("<name>القاهرة</name>"), "{kml}");
    assert!(
        kml.contains(r#"<Data name="pop"><value>9</value></Data>"#),
        "{kml}"
    );
    assert!(
        kml.contains("<Point><coordinates>31.2,30</coordinates></Point>"),
        "{kml}"
    );
}

#[test]
fn m_values_are_dropped_and_counted_when_the_target_cannot_hold_them() {
    let staged = staged_bytes("m.geojson", ZM);
    for to in [OutputFormat::Kml, OutputFormat::Kmz] {
        let (_, report) = convert_file(&staged.input, to).unwrap();
        assert_eq!(dropped_count(&report), Some(2), "{to:?}");
        assert!(report.notes.join("\n").contains("2 M values"));
    }
}

#[test]
fn a_polygon_cannot_be_written_to_gpx_and_is_named() {
    let staged = staged_bytes(
        "p.geojson",
        br#"{"type":"Polygon","coordinates":[[[0,0],[1,0],[1,1],[0,0]]]}"#,
    );
    let message = convert_file(&staged.input, OutputFormat::Gpx)
        .unwrap_err()
        .to_string();
    assert!(message.contains("POLYGON"), "{message}");
    assert!(
        message.contains("waypoints, routes and tracks"),
        "{message}"
    );
}

#[test]
fn kml_timestamps_reach_gpx_waypoint_times() {
    let staged = staged_bytes(
        "stamps.kml",
        br#"<kml><Placemark><name>a</name><TimeStamp><when>2026-10-03T10:00:00Z</when></TimeStamp><Point><coordinates>35.2,31.7,700</coordinates></Point></Placemark></kml>"#,
    );
    let (gpx, _) = convert_file(&staged.input, OutputFormat::Gpx).unwrap();
    let text = std::fs::read_to_string(&gpx).unwrap();
    assert!(
        text.contains(r#"<wpt lat="31.7" lon="35.2"><ele>700</ele><time>2026-10-03T10:00:00Z</time><name>a</name></wpt>"#),
        "{text}"
    );
}

#[test]
fn a_gpx_file_survives_a_write_and_read() {
    let staged = super::support::stage("watch.gpx");
    let expected = text_of(&staged.input, OutputFormat::Csv, Some("track_points"));
    let (middle, _) =
        convert_table(&staged.input, OutputFormat::Gpx, Some("track_points")).unwrap();
    let again = staged.dir.path().join("again.gpx");
    std::fs::rename(middle, &again).unwrap();
    assert_eq!(
        text_of(&again, OutputFormat::Csv, Some("track_points")),
        expected
    );
}

#[test]
fn characters_xml_cannot_hold_are_dropped_and_counted() {
    let staged = staged_bytes(
        "ctl.geojson",
        br#"{"type":"Feature","geometry":null,"properties":{"name":"a\u0001b"}}"#,
    );
    let (output, report) = convert_file(&staged.input, OutputFormat::Kml).unwrap();
    assert!(std::fs::read_to_string(output)
        .unwrap()
        .contains("<name>ab</name>"));
    assert!(report
        .notes
        .join("\n")
        .contains("1 characters that XML cannot hold"));
}

#[test]
fn a_gpx_position_outside_wgs_84_degrees_is_refused() {
    let staged = staged_bytes("far.geojson", br#"{"type":"Point","coordinates":[200,10]}"#);
    let message = convert_file(&staged.input, OutputFormat::Gpx)
        .unwrap_err()
        .to_string();
    assert!(message.contains("outside WGS 84 degrees"), "{message}");
}

#[test]
fn geojson_output_is_valid_json_with_a_null_geometry_for_a_feature_without_one() {
    let staged = staged_bytes(
        "n.geojson",
        br#"{"type":"FeatureCollection","features":[{"type":"Feature","geometry":null,"properties":{"k":1}}]}"#,
    );
    let (output, _) = convert_file(&staged.input, OutputFormat::Geojson).unwrap();
    let value: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(output).unwrap()).unwrap();
    assert_eq!(value["features"][0]["geometry"], serde_json::Value::Null);
    assert_eq!(value["features"][0]["properties"]["k"], 1);
}

#[test]
fn a_compressed_name_is_refused_for_geodata_output() {
    let staged = staged_bytes("c.geojson", br#"{"type":"Point","coordinates":[1,2]}"#);
    let output = staged.dir.path().join("out.kml.gz");
    let options = iqleb_core::ConvertOptions {
        to: OutputFormat::Kml,
        ..Default::default()
    };
    let error = iqleb_core::convert(&staged.input, &output, &options, |_| {}).unwrap_err();
    assert_eq!(error.kind(), "unsupported-compressed-output");
    assert!(!output.exists());
}

#[test]
fn a_small_kmz_has_plain_zip_sizes_that_older_readers_accept() {
    let staged = staged_bytes("m.geojson", ZM);
    let (output, _) = convert_file(&staged.input, OutputFormat::Kmz).unwrap();
    let bytes = std::fs::read(output).unwrap();
    let field =
        |at: usize| u32::from_le_bytes(bytes[at..at + 4].try_into().expect("four bytes")) as usize;
    let (compressed, whole, names) = (field(18), field(22), field(26));
    let central = 30 + "doc.kml".len() + compressed;
    assert_eq!(&bytes[..4], b"PK\x03\x04");
    assert_eq!(names, "doc.kml".len(), "no extra field");
    assert_eq!(&bytes[central..central + 4], b"PK\x01\x02");
    assert_eq!(
        (field(central + 20), field(central + 24)),
        (compressed, whole)
    );
}
