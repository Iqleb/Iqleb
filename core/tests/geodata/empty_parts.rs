use iqleb_core::OutputFormat;

use super::support::{convert_table, staged_bytes, text_of, Staged};

const TRACK: &str = r#"<gpx version="1.1" xmlns="http://www.topografix.com/GPX/1/1"><trk><name>T</name><trkseg><trkpt lat="1" lon="2"/><trkpt lat="3" lon="4"/></trkseg><trkseg></trkseg></trk></gpx>"#;

fn feature(kind: &str, coordinates: &str) -> Staged {
    let json = format!(r#"{{"type":"{kind}","coordinates":{coordinates}}}"#);
    staged_bytes("a.geojson", json.as_bytes())
}

fn geometry(staged: &Staged) -> String {
    let row = text_of(&staged.input, OutputFormat::Jsonl, None);
    let row: serde_json::Value = serde_json::from_str(&row).unwrap();
    row["geometry"].as_str().unwrap().to_owned()
}

#[test]
fn a_track_with_an_empty_segment_keeps_it_except_in_kml() {
    let staged = staged_bytes("a.gpx", TRACK.as_bytes());
    for (to, expected) in [
        (
            OutputFormat::Geojson,
            r#""coordinates":[[[2.0,1.0],[4.0,3.0]],[]]"#,
        ),
        (
            OutputFormat::Kml,
            "<MultiGeometry><LineString><coordinates>2,1 4,3</coordinates></LineString></MultiGeometry>",
        ),
        (OutputFormat::Gpx, "</trkseg><trkseg></trkseg></trk>"),
    ] {
        let (output, _) = convert_table(&staged.input, to, Some("tracks")).unwrap();
        let text = std::fs::read_to_string(output).unwrap();
        assert!(text.contains(expected), "{text}");
    }
}

#[test]
fn an_empty_part_is_written_as_empty_and_reads_back() {
    for (kind, coordinates, expected) in [
        (
            "MultiLineString",
            "[[[2,1],[4,3]],[]]",
            "MULTILINESTRING ((2 1, 4 3), EMPTY)",
        ),
        ("MultiLineString", "[[]]", "MULTILINESTRING (EMPTY)"),
        (
            "MultiLineString",
            "[[],[[2,1,9],[4,3,8]]]",
            "MULTILINESTRING Z (EMPTY, (2 1 9, 4 3 8))",
        ),
        ("Polygon", "[[]]", "POLYGON (EMPTY)"),
        (
            "MultiPolygon",
            "[[],[[[0,0],[1,0],[1,1],[0,0]]]]",
            "MULTIPOLYGON (EMPTY, ((0 0, 1 0, 1 1, 0 0)))",
        ),
    ] {
        let staged = feature(kind, coordinates);
        assert_eq!(geometry(&staged), expected);
        let (again, _) = convert_table(&staged.input, OutputFormat::Geojson, None).unwrap();
        let again = staged_bytes("b.geojson", &std::fs::read(again).unwrap());
        assert_eq!(geometry(&again), expected);
    }
}
