use iqleb_core::OutputFormat;

use super::support::{convert_file, refusal, staged_bytes};

fn document(geometry: &str) -> String {
    format!("<kml><Placemark>{geometry}</Placemark></kml>")
}

fn converted(geometry: &str) -> (String, Option<String>) {
    let staged = staged_bytes("a.kml", document(geometry).as_bytes());
    let (output, report) = convert_file(&staged.input, OutputFormat::Csv).unwrap();
    let text = std::fs::read_to_string(output).unwrap();
    let wkt = text
        .trim_start_matches("geometry\n")
        .trim_end()
        .trim_matches('"')
        .to_owned();
    let lost = report.notes.into_iter().find_map(|note| {
        Some(
            note.strip_prefix("not carried into the table: ")?
                .to_owned(),
        )
    });
    (wkt, lost)
}

fn assert_converted(geometry: &str, wkt: &str, lost: Option<&str>) {
    let found = converted(geometry);
    assert_eq!(found, (wkt.to_owned(), lost.map(str::to_owned)));
}

fn coordinates(text: &str) -> String {
    format!("<coordinates>{text}</coordinates>")
}

fn ring(at: u32) -> String {
    let to = at + 1;
    let list = coordinates(&format!("{at},{at} {to},{at} {to},{to} {at},{at}"));
    format!("<LinearRing>{list}</LinearRing>")
}

fn outer(rings: &str) -> String {
    format!("<outerBoundaryIs>{rings}</outerBoundaryIs>")
}

fn inner(rings: &str) -> String {
    format!("<innerBoundaryIs>{rings}</innerBoundaryIs>")
}

#[test]
fn an_empty_track_position_is_left_out_of_the_line() {
    assert_converted(
        "<gx:Track><gx:coord>1 2 3</gx:coord><gx:coord/><gx:coord> \n </gx:coord><gx:coord>4 5 6</gx:coord></gx:Track>",
        "LINESTRING Z (1 2 3, 4 5 6)",
        None,
    );
    assert_converted(
        "<gx:MultiTrack><gx:Track><gx:coord/><gx:coord>1 2</gx:coord><gx:coord>3 4</gx:coord></gx:Track></gx:MultiTrack>",
        "MULTILINESTRING ((1 2, 3 4))",
        None,
    );
}

#[test]
fn a_track_without_any_position_is_an_empty_line() {
    assert_converted(
        "<gx:Track><gx:coord/><gx:coord/></gx:Track>",
        "LINESTRING EMPTY",
        None,
    );
}

#[test]
fn the_time_and_angles_of_an_empty_track_position_are_counted_with_the_others() {
    assert_converted(
        "<gx:Track><when>2020-01-01T00:00:00Z</when><when>2020-01-01T00:00:01Z</when><gx:coord/><gx:coord>2 3 4</gx:coord><gx:angles>1 0 0</gx:angles><gx:angles>2 0 0</gx:angles></gx:Track>",
        "LINESTRING Z (2 3 4)",
        Some("2 track timestamps, 2 track angles"),
    );
}

#[test]
fn a_track_position_with_one_or_four_values_is_refused() {
    for (values, count) in [("1", 1), ("1 2 3 4", 4)] {
        let track = format!("<gx:Track><gx:coord>{values}</gx:coord></gx:Track>");
        let message = refusal("a.kml", document(&track).as_bytes());
        assert!(
            message.contains(&format!("a gx:coord holds {count} values")),
            "{message}"
        );
    }
}

#[test]
fn every_ring_of_an_inner_boundary_is_a_hole() {
    let rings = [
        outer(&ring(0)),
        inner(&(ring(1) + &ring(3))),
        inner(&ring(5)),
    ]
    .concat();
    assert_converted(
        &format!("<Polygon>{rings}</Polygon>"),
        "POLYGON ((0 0, 1 0, 1 1, 0 0), (1 1, 2 1, 2 2, 1 1), (3 3, 4 3, 4 4, 3 3), (5 5, 6 5, 6 6, 5 5))",
        None,
    );
}

#[test]
fn outer_rings_after_the_first_are_counted() {
    let hole = inner(&ring(1));
    for boundaries in [
        outer(&(ring(0) + &ring(5) + &ring(7))) + &hole,
        outer(&ring(0)) + &outer(&ring(5)) + &hole + &outer(&ring(7)),
    ] {
        assert_converted(
            &format!("<Polygon>{boundaries}</Polygon>"),
            "POLYGON ((0 0, 1 0, 1 1, 0 0), (1 1, 2 1, 2 2, 1 1))",
            Some("2 further outer rings"),
        );
    }
}

#[test]
fn coordinate_lists_after_the_first_are_counted() {
    let two = coordinates("1,2") + &coordinates("3,4");
    for (geometry, wkt) in [
        (format!("<Point>{two}</Point>"), "POINT (1 2)"),
        (
            format!("<LineString>{two}</LineString>"),
            "LINESTRING (1 2)",
        ),
        (
            format!(
                "<Polygon>{}</Polygon>",
                outer(&format!("<LinearRing>{two}</LinearRing>"))
            ),
            "POLYGON ((1 2))",
        ),
    ] {
        assert_converted(&geometry, wkt, Some("1 further coordinate lists"));
    }
}

#[test]
fn further_rings_and_lists_without_coordinates_are_not_counted() {
    let empty = "<LinearRing><coordinates/></LinearRing>";
    let first = format!(
        "<LinearRing>{}<coordinates/></LinearRing>",
        coordinates("0,0 1,0 0,0")
    );
    let boundaries = outer(&(first + empty)) + &outer("");
    assert_converted(
        &format!("<Polygon>{boundaries}</Polygon>"),
        "POLYGON ((0 0, 1 0, 0 0))",
        None,
    );
}
