use iqleb_core::OutputFormat;

use super::support::{convert_file, staged_bytes};

fn feature(kind: &str, coordinates: &str, properties: &str) -> String {
    format!(
        r#"{{"type":"Feature","geometry":{{"type":"{kind}","coordinates":{coordinates}}},"properties":{{{properties}}}}}"#
    )
}

fn gpx(features: &[String]) -> String {
    let json = format!(
        r#"{{"type":"FeatureCollection","features":[{}]}}"#,
        features.join(",")
    );
    let staged = staged_bytes("mix.geojson", json.as_bytes());
    let (output, _) = convert_file(&staged.input, OutputFormat::Gpx).unwrap();
    std::fs::read_to_string(output).unwrap()
}

fn assert_in_order(text: &str, parts: &[&str]) {
    let mut from = 0;
    for part in parts {
        let at = text[from..].find(part);
        assert!(at.is_some(), "{part} after byte {from}: {text}");
        from += at.unwrap_or_default() + part.len();
    }
}

#[test]
fn waypoints_come_before_routes_and_routes_before_tracks() {
    let track = |name: &str| {
        let name = format!(r#""name":"{name}""#);
        feature("MultiLineString", "[[[1,2],[3,4]]]", &name)
    };
    let route = |name: &str| {
        let name = format!(r#""name":"{name}""#);
        feature("LineString", "[[1,2],[3,4]]", &name)
    };
    let point = |name: &str| feature("Point", "[1,2]", &format!(r#""name":"{name}""#));
    let text = gpx(&[
        track("T1"),
        point("P1"),
        route("R1"),
        track("T2"),
        point("P2"),
        route("R2"),
    ]);
    assert_in_order(
        &text,
        &[
            "<gpx", "<wpt", "P1", "<wpt", "P2", "<rte", "R1", "<rte", "R2", "<trk>", "T1", "<trk>",
            "T2", "</gpx>",
        ],
    );
}

#[test]
fn track_points_stay_in_one_track_when_other_rows_stand_between_them() {
    let step = |x: u8| feature("Point", &format!("[{x},2]"), r#""track":0,"segment":0"#);
    let text = gpx(&[
        step(1),
        feature("Point", "[7,8]", r#""name":"P""#),
        step(3),
        feature("MultiLineString", "[[[1,2],[3,4]]]", r#""name":"T""#),
    ]);
    assert_in_order(
        &text,
        &[
            "<wpt",
            "P",
            "<trk><trkseg>",
            "lon=\"1\"",
            "lon=\"3\"",
            "</trkseg></trk>",
            "<trk><name>T",
            "</trkseg></trk>",
            "</gpx>",
        ],
    );
    assert_eq!(text.matches("<trk>").count(), 2, "{text}");
    assert_in_order(
        &gpx(&[step(1)]),
        &["<trk><trkseg>", "lon=\"1\"", "</trkseg></trk>", "</gpx>"],
    );
}
