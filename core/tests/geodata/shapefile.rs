use iqleb_core::{convert, ConvertOptions, CsvOptions, InputEncoding, NoteKind, OutputFormat};

use super::shapefile_support::*;

fn csv(bundle: &Bundle) -> String {
    convert_text(&bundle.shp, OutputFormat::Csv).unwrap()
}

fn bundle(kind: i32, shapes: &[Shape]) -> Bundle {
    Bundle::new(&files(kind, shapes), &simple_dbf(shapes.len()))
}

#[test]
fn points_become_wkt_rows_beside_their_attributes() {
    let bundle = bundle(1, &[point(31.2, 30.1), point(-1.5, 2.0)]);
    assert_eq!(
        csv(&bundle),
        "geometry,NAME,ID\nPOINT (31.2 30.1),f1,1\nPOINT (-1.5 2),f2,2\n"
    );
}

#[test]
fn one_part_lines_and_many_part_lines_differ_in_type() {
    let bundle = bundle(
        3,
        &[
            polyline(&[vec![(0.0, 0.0), (1.0, 1.0)]]),
            polyline(&[vec![(0.0, 0.0), (1.0, 1.0)], vec![(5.0, 5.0), (6.0, 7.0)]]),
        ],
    );
    assert_eq!(
        csv(&bundle),
        "geometry,NAME,ID\n\"LINESTRING (0 0, 1 1)\",f1,1\n\"MULTILINESTRING ((0 0, 1 1), (5 5, 6 7))\",f2,2\n"
    );
}

#[test]
fn a_counter_clockwise_ring_is_a_hole_of_the_clockwise_ring_before_it() {
    let bundle = bundle(
        5,
        &[polygon(&[
            clockwise_square(0.0, 0.0, 10.0),
            counter_clockwise_square(2.0, 2.0, 6.0),
        ])],
    );
    assert_eq!(
        csv(&bundle),
        "geometry,NAME,ID\n\"POLYGON ((0 0, 0 10, 10 10, 10 0, 0 0), (2 2, 8 2, 8 8, 2 8, 2 2))\",f1,1\n"
    );
}

#[test]
fn two_outer_rings_are_a_multipolygon_with_holes_kept_with_their_outer_ring() {
    let bundle = bundle(
        5,
        &[polygon(&[
            clockwise_square(0.0, 0.0, 4.0),
            counter_clockwise_square(1.0, 1.0, 1.0),
            clockwise_square(10.0, 10.0, 2.0),
        ])],
    );
    assert_eq!(
        csv(&bundle),
        "geometry,NAME,ID\n\"MULTIPOLYGON (((0 0, 0 4, 4 4, 4 0, 0 0), (1 1, 2 1, 2 2, 1 2, 1 1)), ((10 10, 10 12, 12 12, 12 10, 10 10)))\",f1,1\n"
    );
}

#[test]
fn a_hole_with_no_outer_ring_stays_a_polygon_and_is_reported() {
    let bundle = bundle(5, &[polygon(&[counter_clockwise_square(0.0, 0.0, 2.0)])]);
    let (_, report) = super::support::convert_file(&bundle.shp, OutputFormat::Csv).unwrap();
    assert!(report
        .notes
        .join("\n")
        .contains("1 ring without an outer ring"));
}

#[test]
fn z_and_m_values_are_kept_in_the_wkt() {
    let bundle = bundle(
        13,
        &[polyline_z(&[vec![(0.0, 0.0), (1.0, 1.0)]], &[5.0, 6.5])],
    );
    assert_eq!(
        csv(&bundle),
        "geometry,NAME,ID\n\"LINESTRING Z (0 0 5, 1 1 6.5)\",f1,1\n"
    );
    let measured = Bundle::new(
        &files(
            23,
            &[polyline_m(&[vec![(0.0, 0.0), (1.0, 1.0)]], &[1.0, 2.0])],
        ),
        &simple_dbf(1),
    );
    assert_eq!(
        csv(&measured),
        "geometry,NAME,ID\n\"LINESTRING M (0 0 1, 1 1 2)\",f1,1\n"
    );
    let zm = Bundle::new(
        &files(
            11,
            &[
                point_z(1.0, 2.0, 3.0, Some(4.0)),
                point_z(5.0, 6.0, 7.0, None),
            ],
        ),
        &simple_dbf(2),
    );
    assert_eq!(
        csv(&zm),
        "geometry,NAME,ID\nPOINT ZM (1 2 3 4),f1,1\nPOINT Z (5 6 7),f2,2\n"
    );
}

#[test]
fn multipoints_and_measured_points_read() {
    let bundle = bundle(8, &[multipoint(&[(1.0, 2.0), (3.0, 4.0)])]);
    assert_eq!(
        csv(&bundle),
        "geometry,NAME,ID\n\"MULTIPOINT ((1 2), (3 4))\",f1,1\n"
    );
    let measured = Bundle::new(&files(21, &[point_m(1.0, 2.0, 9.0)]), &simple_dbf(1));
    assert_eq!(csv(&measured), "geometry,NAME,ID\nPOINT M (1 2 9),f1,1\n");
}

#[test]
fn a_no_data_measure_is_dropped_with_a_count_not_written_as_a_number() {
    let bundle = bundle(
        23,
        &[polyline_m(&[vec![(0.0, 0.0), (1.0, 1.0)]], &[1.0, -1.0e39])],
    );
    let (output, report) = super::support::convert_file(&bundle.shp, OutputFormat::Csv).unwrap();
    assert_eq!(
        std::fs::read_to_string(output).unwrap(),
        "geometry,NAME,ID\n\"LINESTRING (0 0, 1 1)\",f1,1\n"
    );
    assert_eq!(super::support::dropped_count(&report), Some(1));
}

#[test]
fn a_null_shape_leaves_an_empty_geometry_cell_and_is_counted() {
    let bundle = bundle(1, &[point(1.0, 2.0), null()]);
    let (output, report) = super::support::convert_file(&bundle.shp, OutputFormat::Csv).unwrap();
    assert_eq!(
        std::fs::read_to_string(output).unwrap(),
        "geometry,NAME,ID\nPOINT (1 2),f1,1\n,f2,2\n"
    );
    assert!(report
        .notes
        .join("\n")
        .contains("1 feature has no geometry"));
}

#[test]
fn a_record_flagged_deleted_in_the_dbf_takes_its_shape_with_it() {
    let rows = [
        live(&[b"a", b"1"]),
        deleted(&[b"b", b"2"]),
        live(&[b"c", b"3"]),
    ];
    let table = dbf(
        0x03,
        &[text_column("NAME", 4), number_column("ID", 2)],
        &rows,
    );
    let bundle = Bundle::new(
        &files(1, &[point(1.0, 1.0), point(2.0, 2.0), point(3.0, 3.0)]),
        &table,
    );
    assert_eq!(
        csv(&bundle),
        "geometry,NAME,ID\nPOINT (1 1),a,1\nPOINT (3 3),c,3\n"
    );
}

#[test]
fn a_cpg_file_selects_the_code_page_of_arabic_attribute_text() {
    let arabic = [0xC7u8, 0xE1, 0xE3];
    let table = dbf(0x00, &[text_column("NAME", 8)], &[live(&[&arabic])]);
    let bundle = Bundle::new(&files(1, &[point(1.0, 2.0)]), &table).with("cpg", b"1256\r\n");
    assert_eq!(csv(&bundle), "geometry,NAME\nPOINT (1 2),الم\n");
    let by_name = Bundle::new(&files(1, &[point(1.0, 2.0)]), &table).with("cpg", b"windows-1256");
    assert_eq!(csv(&by_name), "geometry,NAME\nPOINT (1 2),الم\n");
}

#[test]
fn the_language_driver_byte_serves_when_there_is_no_cpg_and_input_encoding_overrides_both() {
    let arabic = [0xC7u8, 0xE1, 0xE3];
    let table = dbf(0x7E, &[text_column("NAME", 8)], &[live(&[&arabic])]);
    let bundle = Bundle::new(&files(1, &[point(1.0, 2.0)]), &table);
    assert_eq!(csv(&bundle), "geometry,NAME\nPOINT (1 2),الم\n");
    let with_cpg = bundle.with("cpg", b"UTF-8");
    let options = ConvertOptions {
        to: OutputFormat::Csv,
        csv: CsvOptions {
            encoding: Some(InputEncoding::CodePage(iqleb_core::CodePage::Windows1256)),
            ..Default::default()
        },
        ..Default::default()
    };
    let output = with_cpg.dir.path().join("forced.csv");
    convert(&with_cpg.shp, &output, &options, |_| {}).unwrap();
    assert_eq!(
        std::fs::read_to_string(output).unwrap(),
        "geometry,NAME\nPOINT (1 2),الم\n"
    );
}

#[test]
fn the_prj_text_travels_as_the_crs_and_a_wgs84_prj_reaches_geojson() {
    let bundle = bundle(1, &[point(31.2, 30.1)]).with("prj", WGS84_PRJ.as_bytes());
    let text = convert_text(&bundle.shp, OutputFormat::Geojson).unwrap();
    assert!(text.contains("\"coordinates\":[31.2,30.1]"), "{text}");
    let (_, report) = super::support::convert_file(&bundle.shp, OutputFormat::Csv).unwrap();
    let detail = report
        .note_details
        .iter()
        .find(|detail| detail.kind == NoteKind::GeodataReport)
        .expect("report note");
    assert_eq!(detail.key.as_deref(), Some(WGS84_PRJ));
}

#[test]
fn a_projected_or_undeclared_crs_refuses_for_geojson_naming_it() {
    let projected = bundle(1, &[point(1.0, 2.0)]).with("prj", UTM_PRJ.as_bytes());
    let message = convert_text(&projected.shp, OutputFormat::Geojson)
        .unwrap_err()
        .to_string();
    assert!(message.contains("WGS_1984_UTM_Zone_37N"), "{message}");
    let undeclared = bundle(1, &[point(1.0, 2.0)]);
    let message = convert_text(&undeclared.shp, OutputFormat::Geojson)
        .unwrap_err()
        .to_string();
    assert!(message.contains("undefined"), "{message}");
    assert!(csv(&undeclared).starts_with("geometry,NAME,ID\n"));
}
