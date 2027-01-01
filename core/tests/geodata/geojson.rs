use iqleb_core::{NoteKind, OutputFormat};

use super::support::{convert_file, csv_of, dropped_count, stage, staged_bytes, text_of};

#[test]
fn a_gis_export_with_arabic_names_converts_to_csv_with_a_wkt_geometry_column() {
    assert_eq!(
        csv_of("gis_export.geojson", None),
        "geometry,id,name,population,capital,area_km2,tags\n\
         POINT (31.2357116 30.0444196),1,القاهرة,9539000,true,3085.12,\n\
         \"POLYGON ((35.9 31.9, 36 31.9, 36 32, 35.9 31.9))\",2,عمّان,4007526,true,,\"[\"\"city\"\",\"\"jordan\"\"]\"\n\
         ,,بلا موقع,,,,\n"
    );
}

#[test]
fn the_report_counts_features_vertices_and_features_without_geometry() {
    let staged = stage("gis_export.geojson");
    let (_, report) = convert_file(&staged.input, OutputFormat::Csv).unwrap();
    let text = report.notes.join("\n");
    assert!(text.contains("3 features with 5 vertices"), "{text}");
    assert!(text.contains("OGC:CRS84"), "{text}");
    assert!(text.contains("1 feature has no geometry"), "{text}");
    let detail = report
        .note_details
        .iter()
        .find(|detail| detail.kind == NoteKind::GeodataReport)
        .unwrap();
    assert_eq!(detail.count, Some(1));
    assert!(!NoteKind::GeodataReport.is_loss());
}

#[test]
fn a_json_file_is_read_as_geojson_when_its_content_says_so() {
    let staged = staged_bytes(
        "places.json",
        br#"{"type":"FeatureCollection","features":[{"type":"Feature","geometry":{"type":"Point","coordinates":[1,2]},"properties":{"n":1}}]}"#,
    );
    assert_eq!(
        text_of(&staged.input, OutputFormat::Csv, None),
        "geometry,n\nPOINT (1 2),1\n"
    );
}

#[test]
fn a_json_file_that_is_not_geojson_keeps_its_own_reader() {
    let staged = staged_bytes("rows.json", br#"[{"type":"Feature2","a":1}]"#);
    assert_eq!(
        text_of(&staged.input, OutputFormat::Csv, None),
        "type,a\nFeature2,1\n"
    );
}

#[test]
fn a_bare_geometry_and_a_single_feature_are_one_row() {
    let bare = staged_bytes(
        "bare.geojson",
        br#"{"type":"LineString","coordinates":[[0,0],[1.5,2.5]]}"#,
    );
    assert_eq!(
        text_of(&bare.input, OutputFormat::Csv, None),
        "geometry\n\"LINESTRING (0 0, 1.5 2.5)\"\n"
    );
    let feature = staged_bytes(
        "one.geojson",
        br#"{"type":"Feature","id":"a-1","geometry":{"type":"Point","coordinates":[7,8,9]},"properties":{"k":"v"}}"#,
    );
    assert_eq!(
        text_of(&feature.input, OutputFormat::Csv, None),
        "geometry,id,k\nPOINT Z (7 8 9),a-1,v\n"
    );
}

#[test]
fn a_fourth_position_element_is_kept_as_m() {
    let staged = staged_bytes("m.geojson", br#"{"type":"Point","coordinates":[1,2,3,4]}"#);
    assert_eq!(
        text_of(&staged.input, OutputFormat::Csv, None),
        "geometry\nPOINT ZM (1 2 3 4)\n"
    );
}

#[test]
fn every_geometry_type_has_a_wkt_form() {
    let staged = staged_bytes(
        "all.geojson",
        br#"{"type":"GeometryCollection","geometries":[
            {"type":"MultiPoint","coordinates":[[1,2],[3,4]]},
            {"type":"MultiLineString","coordinates":[[[0,0],[1,1]],[[2,2],[3,3]]]},
            {"type":"MultiPolygon","coordinates":[[[[0,0],[1,0],[1,1],[0,0]]],[[[5,5],[6,5],[6,6],[5,5]]]]},
            {"type":"Point","coordinates":[]}
        ]}"#,
    );
    assert_eq!(
        text_of(&staged.input, OutputFormat::Csv, None).trim_end(),
        "geometry\n\"GEOMETRYCOLLECTION (MULTIPOINT ((1 2), (3 4)), MULTILINESTRING ((0 0, 1 1), (2 2, 3 3)), MULTIPOLYGON (((0 0, 1 0, 1 1, 0 0)), ((5 5, 6 5, 6 6, 5 5))), POINT EMPTY)\""
    );
}

#[test]
fn coordinate_precision_is_kept_and_nothing_is_repaired() {
    let staged = staged_bytes(
        "open.geojson",
        br#"{"type":"Polygon","coordinates":[[[0.1234567890123,0],[1,0],[1,1]]]}"#,
    );
    assert_eq!(
        text_of(&staged.input, OutputFormat::Csv, None),
        "geometry\n\"POLYGON ((0.1234567890123 0, 1 0, 1 1))\"\n"
    );
}

#[test]
fn a_legacy_crs_member_naming_crs84_is_accepted() {
    let staged = staged_bytes(
        "legacy.geojson",
        br#"{"type":"Point","coordinates":[1,2],"crs":{"type":"name","properties":{"name":"urn:ogc:def:crs:OGC:1.3:CRS84"}}}"#,
    );
    assert_eq!(
        text_of(&staged.input, OutputFormat::Csv, None),
        "geometry\nPOINT (1 2)\n"
    );
}

#[test]
fn a_property_beyond_the_signed_integer_range_stays_exact_as_text() {
    let staged = staged_bytes(
        "big.geojson",
        br#"{"type":"Feature","geometry":null,"properties":{"n":18446744073709551615}}"#,
    );
    assert_eq!(
        text_of(&staged.input, OutputFormat::Csv, None),
        "geometry,n\n,18446744073709551615\n"
    );
}

#[test]
fn mixed_property_types_widen_without_losing_values() {
    let staged = staged_bytes(
        "mixed.geojson",
        br#"{"type":"FeatureCollection","features":[
            {"type":"Feature","geometry":null,"properties":{"a":1,"b":true,"c":1}},
            {"type":"Feature","geometry":null,"properties":{"a":2.5,"b":"x","c":2}}
        ]}"#,
    );
    assert_eq!(
        text_of(&staged.input, OutputFormat::Csv, None),
        "geometry,a,b,c\n,1.0,true,1\n,2.5,x,2\n"
    );
}

#[test]
fn geojson_converts_to_every_tabular_output() {
    let staged = stage("gis_export.geojson");
    for to in [
        OutputFormat::Parquet,
        OutputFormat::Arrow,
        OutputFormat::Tsv,
        OutputFormat::Psv,
        OutputFormat::DelimitedText,
        OutputFormat::Json,
        OutputFormat::Jsonl,
        OutputFormat::Msgpack,
        OutputFormat::Bson,
        OutputFormat::Cbor,
        OutputFormat::Xlsx,
        OutputFormat::Ods,
    ] {
        let (output, report) = convert_file(&staged.input, to).unwrap();
        assert_eq!(report.rows, 3, "{to:?}");
        assert!(output.metadata().unwrap().len() > 0, "{to:?}");
    }
}

#[test]
fn positions_with_and_without_elevation_in_one_geometry_lose_it_and_are_counted() {
    let staged = staged_bytes(
        "partial.geojson",
        br#"{"type":"LineString","coordinates":[[0,0],[1,1,5],[2,2,6]]}"#,
    );
    let (output, report) = convert_file(&staged.input, OutputFormat::Csv).unwrap();
    assert_eq!(
        std::fs::read_to_string(output).unwrap(),
        "geometry\n\"LINESTRING (0 0, 1 1, 2 2)\"\n"
    );
    assert_eq!(dropped_count(&report), Some(2));
}

#[test]
fn collection_members_keep_their_own_dimensions_when_they_differ() {
    let staged = staged_bytes(
        "mixed.geojson",
        br#"{"type":"GeometryCollection","geometries":[{"type":"Point","coordinates":[1,2]},{"type":"LineString","coordinates":[[0,0,1],[1,1,2]]}]}"#,
    );
    assert_eq!(
        text_of(&staged.input, OutputFormat::Csv, None),
        "geometry\n\"GEOMETRYCOLLECTION (POINT (1 2), LINESTRING Z (0 0 1, 1 1 2))\"\n"
    );
}

#[test]
fn a_large_integer_beside_a_fraction_keeps_its_digits() {
    for (integer, expected) in [
        ("9007199254740993", "9007199254740993"),
        ("-9007199254740993", "-9007199254740993"),
        ("9007199254740992", "9007199254740992.0"),
        ("3", "3.0"),
    ] {
        let feature = |value: &str| {
            format!(r#"{{"type":"Feature","geometry":null,"properties":{{"v":{value}}}}}"#)
        };
        for values in [[integer, "0.5"], ["0.5", integer]] {
            let json = format!(
                r#"{{"type":"FeatureCollection","features":[{},{}]}}"#,
                feature(values[0]),
                feature(values[1])
            );
            let staged = staged_bytes("a.geojson", json.as_bytes());
            assert_eq!(
                text_of(&staged.input, OutputFormat::Csv, None),
                format!("geometry,v\n,{}\n,{}\n", values[0], values[1]).replace(integer, expected)
            );
        }
    }
}

#[test]
fn a_column_of_whole_numbers_stays_numeric_when_one_is_large() {
    let staged = staged_bytes(
        "a.geojson",
        br#"{"type":"FeatureCollection","features":[
            {"type":"Feature","geometry":null,"properties":{"v":9007199254740993}},
            {"type":"Feature","geometry":null,"properties":{"v":5}}
        ]}"#,
    );
    let rows = text_of(&staged.input, OutputFormat::Jsonl, None);
    assert!(
        rows.contains(r#""v":9007199254740993"#) && rows.contains(r#""v":5"#),
        "{rows}"
    );
}
