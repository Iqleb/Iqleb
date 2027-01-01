use iqleb_core::{NoteKind, OutputFormat};

use super::support::{convert_table, staged_bytes};

const WAYPOINT: &str = r#"<wpt lat="1" lon="2"/>"#;
const ROUTE: &str = r#"<rte><rtept lat="1" lon="2"/><rtept lat="2" lon="3"/></rte>"#;
const TRACK: &str =
    r#"<trk><trkseg><trkpt lat="1" lon="2"/><trkpt lat="2" lon="3"/></trkseg></trk>"#;

fn left_out(parts: &[&str], table: Option<&str>) -> Vec<(Option<u64>, String)> {
    let body = parts.concat();
    let xml =
        format!(r#"<gpx version="1.1" xmlns="http://www.topografix.com/GPX/1/1">{body}</gpx>"#);
    let staged = staged_bytes("in.gpx", xml.as_bytes());
    let (_, report) = convert_table(&staged.input, OutputFormat::Csv, table).unwrap();
    let text = report.notes.join("\n");
    report
        .note_details
        .iter()
        .filter(|detail| detail.kind == NoteKind::SheetChosen)
        .map(|detail| (detail.count, text.clone()))
        .collect()
}

#[test]
fn kinds_left_out_of_a_gpx_file_are_counted_with_the_way_to_get_them() {
    for (parts, chosen, count) in [
        (vec![WAYPOINT, TRACK], "waypoints", 1),
        (vec![ROUTE, TRACK], "routes", 1),
        (vec![WAYPOINT, ROUTE], "waypoints", 1),
        (vec![WAYPOINT, ROUTE, TRACK], "waypoints", 2),
    ] {
        let notes = left_out(&parts, None);
        assert_eq!(notes.len(), 1, "{parts:?}");
        let (counted, text) = &notes[0];
        assert_eq!(*counted, Some(count), "{parts:?}");
        assert!(
            text.contains(&format!("Converted the table '{chosen}'")),
            "{text}"
        );
        assert!(text.contains("--table all"), "{text}");
    }
}

#[test]
fn a_gpx_file_of_one_kind_gives_no_note() {
    for part in [WAYPOINT, ROUTE, TRACK] {
        assert_eq!(left_out(&[part], None), [], "{part}");
    }
    assert_eq!(left_out(&[TRACK, TRACK], None), []);
}

#[test]
fn a_gpx_table_chosen_by_name_gives_no_note() {
    for table in ["waypoints", "tracks", "track_points"] {
        assert_eq!(left_out(&[WAYPOINT, TRACK], Some(table)), [], "{table}");
    }
}
