use iqleb_core::{NoteKind, OutputFormat};

use super::support::{
    convert_file, convert_table, csv_of, dropped_count, stage, staged_bytes, text_of,
};

#[test]
fn a_gps_watch_file_lists_its_tables_and_defaults_to_the_first_with_data() {
    let staged = stage("watch.gpx");
    let tables = iqleb_core::sheets(&staged.input).unwrap();
    let names: Vec<&str> = tables.iter().map(|table| table.name.as_str()).collect();
    assert_eq!(names, ["waypoints", "tracks", "track_points"]);
    assert_eq!(
        text_of(&staged.input, OutputFormat::Csv, None),
        "geometry,name,sym,ele\nPOINT Z (31.2357116 30.0444196 23.5),Start,Flag,23.5\n"
    );
}

#[test]
fn track_points_carry_track_segment_time_and_extension_columns() {
    assert_eq!(
        csv_of("watch.gpx", Some("track_points")),
        "geometry,track,segment,ele,time,hr,cad\n\
         POINT Z (31.2357116 30.0444196 23.5),0,0,23.5,2026-10-01T06:00:00Z,121,80\n\
         POINT Z (31.2358 30.0445 23.7),0,0,23.7,2026-10-01T06:00:05Z,124,\n\
         POINT Z (31.236 30.045 24),0,1,24.0,2026-10-01T06:10:00Z,,\n"
    );
}

#[test]
fn a_track_is_one_multi_line_row_with_a_line_per_segment() {
    assert_eq!(
        csv_of("watch.gpx", Some("tracks")),
        "geometry,name,type\n\"MULTILINESTRING Z ((31.2357116 30.0444196 23.5, 31.2358 30.0445 23.7), (31.236 30.045 24))\",Morning run,running\n"
    );
}

#[test]
fn a_phone_file_in_gpx_1_0_reads_routes_and_tracks() {
    let staged = stage("phone.gpx");
    let names: Vec<String> = iqleb_core::sheets(&staged.input)
        .unwrap()
        .into_iter()
        .map(|table| table.name)
        .collect();
    assert_eq!(names, ["routes", "tracks", "track_points"]);
    assert_eq!(
        text_of(&staged.input, OutputFormat::Csv, Some("routes")),
        "geometry,name\n\"LINESTRING (35.9106 31.9539, 35.9304 31.9632)\",Commute\n"
    );
    assert_eq!(
        text_of(&staged.input, OutputFormat::Csv, Some("track_points")),
        "geometry,track,segment,ele,time,speed\nPOINT Z (35.9106 31.9539 780),0,0,780.0,2026-10-02T08:00:00Z,1.2\n"
    );
}

#[test]
fn a_table_that_the_file_lacks_is_refused_naming_the_tables_it_has() {
    let staged = stage("phone.gpx");
    let message = convert_table(&staged.input, OutputFormat::Csv, Some("waypoints"))
        .unwrap_err()
        .to_string();
    assert!(message.contains("waypoints"), "{message}");
    assert!(message.contains("routes"), "{message}");
}

#[test]
fn elevation_is_dropped_and_counted_when_only_some_vertices_have_one() {
    let staged = staged_bytes(
        "partial.gpx",
        br#"<gpx version="1.1"><rte><name>r</name><rtept lat="1" lon="2"><ele>5</ele></rtept><rtept lat="3" lon="4"/></rte></gpx>"#,
    );
    let (output, report) = convert_file(&staged.input, OutputFormat::Csv).unwrap();
    assert_eq!(
        std::fs::read_to_string(output).unwrap(),
        "geometry,name\n\"LINESTRING (2 1, 4 3)\",r\n"
    );
    assert_eq!(dropped_count(&report), Some(1));
    assert!(NoteKind::GeodataDropped.is_loss());
}

#[test]
fn a_file_with_nothing_in_it_is_reported_as_empty() {
    let staged = staged_bytes("none.gpx", br#"<gpx version="1.1"></gpx>"#);
    let message = convert_file(&staged.input, OutputFormat::Csv)
        .unwrap_err()
        .to_string();
    assert!(message.contains("no data"), "{message}");
}
