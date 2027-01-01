use iqleb_core::OutputFormat;

use super::support::{convert_file, staged_bytes};

fn waypoint(ele: &str, position: &str) -> String {
    let json = format!(
        r#"{{"type":"Feature","properties":{{"ele":{ele}}},"geometry":{{"type":"Point","coordinates":{position}}}}}"#
    );
    let staged = staged_bytes("e.geojson", json.as_bytes());
    let (gpx, _) = convert_file(&staged.input, OutputFormat::Gpx).unwrap();
    std::fs::read_to_string(gpx).unwrap()
}

#[test]
fn an_ele_column_that_differs_from_the_height_goes_into_the_extensions() {
    for (ele, kept) in [("700", "700"), (r#""5 m""#, "5 m")] {
        let gpx = waypoint(ele, "[1,2,5]");
        assert!(gpx.contains("<ele>5</ele><extensions><ele "), "{gpx}");
        assert!(
            gpx.contains(&format!(">{kept}</ele></extensions>")),
            "{gpx}"
        );
    }
}

#[test]
fn an_ele_column_that_equals_the_height_or_stands_alone_is_written_once() {
    for (ele, position) in [("5", "[1,2,5]"), ("5.0", "[1,2,5]"), (r#""5""#, "[1,2]")] {
        let gpx = waypoint(ele, position);
        assert_eq!(gpx.matches("ele>").count(), 2, "{gpx}");
        assert!(gpx.contains("<ele>5</ele>"), "{gpx}");
    }
}
