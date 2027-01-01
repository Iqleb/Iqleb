use iqleb_core::OutputFormat;

use super::support::{convert_file, dropped_count, staged_bytes, text_of};

const LINES: &str = r#"{"type":"Feature","geometry":{"type":"MultiLineString","coordinates":[[[31,30],[32,31]]]},"properties":{}}"#;

fn point(track: &str, segment: &str) -> String {
    format!(
        r#"{{"type":"Feature","geometry":{{"type":"Point","coordinates":[31,30]}},"properties":{{"track":{track},"segment":{segment}}}}}"#
    )
}

fn to_gpx(features: &[String]) -> (tempfile::TempDir, std::path::PathBuf, Option<u64>, String) {
    let json = format!(
        r#"{{"type":"FeatureCollection","features":[{}]}}"#,
        features.join(",")
    );
    let staged = staged_bytes("t.geojson", json.as_bytes());
    let (gpx, report) = convert_file(&staged.input, OutputFormat::Gpx).unwrap();
    let notes = report.notes.join("\n");
    (staged.dir, gpx, dropped_count(&report), notes)
}

fn lost(features: &[String]) -> Option<u64> {
    to_gpx(features).2
}

#[test]
fn track_and_segment_values_that_gpx_cannot_hold_are_counted() {
    let (_dir, _, count, notes) = to_gpx(&[
        point(r#""Morning ride""#, r#""north bank""#),
        point("99", "7"),
    ]);

    assert_eq!(count, Some(4));
    assert!(
        notes.contains(
            "4 track and segment values, which GPX holds only as positions counted from 0"
        ),
        "{notes}"
    );
}

#[test]
fn values_that_the_reader_numbers_the_same_way_lose_nothing() {
    let (_dir, gpx, count, notes) = to_gpx(&[
        point("0", "0"),
        point(r#""0""#, "0.0"),
        point("0.0", r#""1""#),
        point("1", "0"),
    ]);

    assert_eq!(count, None, "{notes}");
    assert_eq!(lost(&[point("0.0", "0.0"), point("1.0", "0.0")]), None);
    assert_eq!(
        text_of(&gpx, OutputFormat::Csv, Some("track_points")),
        "geometry,track,segment\nPOINT (31 30),0,0\nPOINT (31 30),0,0\nPOINT (31 30),0,1\nPOINT (31 30),1,0\n"
    );
}

#[test]
fn a_track_that_comes_back_or_skips_a_segment_is_counted() {
    assert_eq!(
        lost(&[point("0", "0"), point("1", "0"), point("0", "0")]),
        Some(1)
    );
    assert_eq!(lost(&[point("0", "0"), point("0", "2")]), Some(1));
    assert_eq!(
        lost(&[point("0", "0"), point("0", "1"), point("1", "1")]),
        Some(1)
    );
}

#[test]
fn a_multi_line_track_takes_a_track_number_of_its_own() {
    let lines = LINES.to_owned();

    assert_eq!(lost(&[lines.clone(), point("1", "0")]), None);
    assert_eq!(lost(&[point("0", "0"), lines, point("2", "0")]), None);
}
