use iqleb_core::{NoteKind, OutputFormat};

use super::support::{convert_table, staged_bytes};

const TIMED: &str = r#"<trk><trkseg><trkpt lat="1" lon="2"><ele>5</ele><time>2026-04-09T10:00:00Z</time></trkpt><trkpt lat="3" lon="4"><ele>6</ele><time>2026-04-09T10:01:00Z</time></trkpt></trkseg></trk>"#;
const PULSE: &str = r#"<trk><trkseg><trkpt lat="1" lon="2"><extensions><x><hr>121</hr><cad>80</cad></x></extensions></trkpt></trkseg><trkseg><trkpt lat="3" lon="4"><name>end</name></trkpt></trkseg></trk>"#;
const PLAIN: &str = r#"<trk><name>T</name><trkseg><trkpt lat="1" lon="2"><ele>5</ele></trkpt><trkpt lat="3" lon="4"><ele>6</ele></trkpt></trkseg></trk>"#;
const WAYPOINT: &str = r#"<wpt lat="1" lon="2"/>"#;

fn lost(body: &str, table: Option<&str>) -> Option<(Option<u64>, String)> {
    let xml =
        format!(r#"<gpx version="1.1" xmlns="http://www.topografix.com/GPX/1/1">{body}</gpx>"#);
    let staged = staged_bytes("in.gpx", xml.as_bytes());
    let (_, report) = convert_table(&staged.input, OutputFormat::Geojson, table).unwrap();
    report
        .note_details
        .iter()
        .find(|detail| detail.kind == NoteKind::GeodataDropped)
        .map(|detail| (detail.count, report.notes.join("\n")))
}

#[test]
fn values_on_track_points_are_counted_as_lost_with_the_table_that_has_them() {
    for (body, count) in [
        (TIMED.to_owned(), 2),
        (PULSE.to_owned(), 3),
        ([TIMED, PULSE].concat(), 5),
    ] {
        let (counted, text) = lost(&body, None).expect(&body);
        assert_eq!(counted, Some(count), "{body}");
        assert!(
            text.contains(&format!(
                "{count} track point values (the track_points table gives each point a row of its own; --table track_points on the command line)"
            )),
            "{text}"
        );
    }
}

#[test]
fn track_points_of_position_and_elevation_alone_lose_nothing() {
    assert_eq!(lost(PLAIN, None), None);
}

#[test]
fn a_chosen_table_or_another_default_does_not_count_track_points() {
    for table in ["tracks", "track_points"] {
        assert_eq!(lost(TIMED, Some(table)), None, "{table}");
    }
    assert_eq!(lost(&[WAYPOINT, TIMED].concat(), None), None);
}
