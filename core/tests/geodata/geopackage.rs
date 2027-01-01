use iqleb_core::{convert, ConvertOptions, NoteKind, OutputFormat};

use super::geopackage_support::*;
use super::support::{convert_file, convert_table, dropped_count};

fn csv_of(gpkg: Gpkg) -> String {
    let (_dir, path) = gpkg.close();
    let (output, _) = convert_file(&path, OutputFormat::Csv).unwrap();
    std::fs::read_to_string(output).unwrap()
}

#[test]
fn a_feature_table_becomes_rows_with_the_geometry_column_first() {
    let text = csv_of(Gpkg::simple(
        4326,
        vec![
            Some(blob(4326, &wkb_point(31.2, 30.1))),
            Some(blob(4326, &wkb_linestring(&[(0.0, 0.0), (1.0, 1.0)]))),
        ],
    ));
    assert_eq!(
        text,
        "geometry,fid,name\nPOINT (31.2 30.1),1,p1\n\"LINESTRING (0 0, 1 1)\",2,p2\n"
    );
}

#[test]
fn polygons_with_holes_multi_types_and_z_values_decode() {
    let outer = vec![
        (0.0, 0.0),
        (0.0, 10.0),
        (10.0, 10.0),
        (10.0, 0.0),
        (0.0, 0.0),
    ];
    let hole = vec![(2.0, 2.0), (8.0, 2.0), (8.0, 8.0), (2.0, 8.0), (2.0, 2.0)];
    let polygon = wkb_polygon(&[outer.clone(), hole]);
    let text = csv_of(Gpkg::simple(
        4326,
        vec![
            Some(blob(4326, &polygon)),
            Some(blob(
                4326,
                &wkb_multi(6, &[wkb_polygon(&[outer]), polygon.clone()]),
            )),
            Some(blob(
                4326,
                &wkb_multi(4, &[wkb_point(1.0, 2.0), wkb_point(3.0, 4.0)]),
            )),
            Some(blob(4326, &wkb_point_z(1.0, 2.0, 3.5))),
            Some(blob(
                4326,
                &wkb_multi(
                    7,
                    &[
                        wkb_point(1.0, 2.0),
                        wkb_linestring(&[(0.0, 0.0), (1.0, 1.0)]),
                    ],
                ),
            )),
        ],
    ));
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(
        lines[1],
        "\"POLYGON ((0 0, 0 10, 10 10, 10 0, 0 0), (2 2, 8 2, 8 8, 2 8, 2 2))\",1,p1"
    );
    assert!(
        lines[2].starts_with("\"MULTIPOLYGON (((0 0, 0 10, 10 10, 10 0, 0 0)), ((0 0,"),
        "{}",
        lines[2]
    );
    assert_eq!(lines[3], "\"MULTIPOINT ((1 2), (3 4))\",3,p3");
    assert_eq!(lines[4], "POINT Z (1 2 3.5),4,p4");
    assert_eq!(
        lines[5],
        "\"GEOMETRYCOLLECTION (POINT (1 2), LINESTRING (0 0, 1 1))\",5,p5"
    );
}

#[test]
fn big_endian_wkb_empty_points_envelopes_and_null_geometries_decode() {
    let envelope = [0u8; 32];
    let text = csv_of(Gpkg::simple(
        4326,
        vec![
            Some(blob(4326, &wkb_point_big_endian(1.5, 2.5))),
            Some(blob(4326, &wkb_empty_point())),
            Some(blob_with_flags(0x03, &envelope, &wkb_point(7.0, 8.0))),
            Some(blob_with_flags(0x11, &[], &[])),
            None,
        ],
    ));
    assert_eq!(
        text,
        "geometry,fid,name\nPOINT (1.5 2.5),1,p1\nPOINT EMPTY,2,p2\nPOINT (7 8),3,p3\n,4,p4\n,5,p5\n"
    );
}

#[test]
fn the_geometry_column_may_have_any_name_and_keeps_its_attributes() {
    let gpkg = Gpkg::new();
    gpkg.features("roads", "the_geom", 4326, ", name TEXT");
    gpkg.insert(
        "roads",
        "the_geom",
        Some(blob(4326, &wkb_point(1.0, 2.0))),
        "شارع",
    );
    assert_eq!(csv_of(gpkg), "geometry,fid,name\nPOINT (1 2),1,شارع\n");
}

#[test]
fn a_wgs84_geopackage_reaches_geojson_and_another_crs_refuses_naming_it() {
    let wgs84 = Gpkg::simple(4326, vec![Some(blob(4326, &wkb_point(31.2, 30.1)))]);
    let (_dir, path) = wgs84.close();
    let (output, report) = convert_file(&path, OutputFormat::Geojson).unwrap();
    let text = std::fs::read_to_string(output).unwrap();
    assert!(text.contains("\"coordinates\":[31.2,30.1]"), "{text}");
    let detail = report
        .note_details
        .iter()
        .find(|detail| detail.kind == NoteKind::GeodataReport)
        .expect("report note");
    assert_eq!(detail.key.as_deref(), Some("EPSG:4326"));
    let projected = Gpkg::simple(3857, vec![Some(blob(3857, &wkb_point(1.0, 2.0)))]);
    let (_dir, path) = projected.close();
    let message = convert_file(&path, OutputFormat::Geojson)
        .unwrap_err()
        .to_string();
    assert!(message.contains("EPSG:3857"), "{message}");
    let unknown = Gpkg::simple(-1, vec![Some(blob(-1, &wkb_point(1.0, 2.0)))]);
    let (_dir, path) = unknown.close();
    let message = convert_file(&path, OutputFormat::Geojson)
        .unwrap_err()
        .to_string();
    assert!(message.contains("undefined"), "{message}");
}

#[test]
fn each_feature_table_is_one_table_and_the_rest_is_ignored_with_a_count() {
    let gpkg = Gpkg::new();
    gpkg.features("places", "geom", 4326, ", name TEXT");
    gpkg.features("roads", "geom", 4326, ", name TEXT");
    gpkg.insert(
        "places",
        "geom",
        Some(blob(4326, &wkb_point(1.0, 1.0))),
        "a",
    );
    gpkg.insert(
        "roads",
        "geom",
        Some(blob(4326, &wkb_linestring(&[(0.0, 0.0), (1.0, 1.0)]))),
        "b",
    );
    gpkg.conn
        .execute_batch(
            "CREATE TABLE gpkg_extensions (table_name TEXT, column_name TEXT, extension_name TEXT NOT NULL, definition TEXT NOT NULL, scope TEXT NOT NULL);
             CREATE TABLE ortho (id INTEGER PRIMARY KEY, tile_data BLOB);
             INSERT INTO gpkg_contents (table_name, data_type, identifier, srs_id) VALUES ('ortho', 'tiles', 'ortho', 4326);
             CREATE VIRTUAL TABLE rtree_places_geom USING rtree(id, minx, maxx, miny, maxy);",
        )
        .unwrap();
    let (_dir, path) = gpkg.close();
    let (output, report) = convert_table(&path, OutputFormat::Csv, Some("roads")).unwrap();
    assert_eq!(
        std::fs::read_to_string(output).unwrap(),
        "geometry,fid,name\n\"LINESTRING (0 0, 1 1)\",1,b\n"
    );
    let text = report.notes.join("\n");
    assert!(text.contains("1 R-tree indexes ignored"), "{text}");
    assert!(text.contains("1 extension tables ignored"), "{text}");
    assert!(text.contains("1 raster tile tables"), "{text}");
    assert_eq!(dropped_count(&report), Some(1));
    let tables = iqleb_core::sheets(&path).unwrap();
    assert_eq!(
        tables
            .iter()
            .map(|sheet| sheet.name.as_str())
            .collect::<Vec<_>>(),
        ["places", "roads"]
    );
}

#[test]
fn a_feature_table_left_out_without_a_choice_is_counted() {
    let gpkg = Gpkg::new();
    for table in ["places", "roads"] {
        gpkg.features(table, "geom", 4326, ", name TEXT");
        gpkg.insert(table, "geom", Some(blob(4326, &wkb_point(1.0, 1.0))), "a");
    }
    let (_dir, path) = gpkg.close();
    for (table, expected) in [(None, vec![Some(1)]), (Some("places"), vec![])] {
        let (_, report) = convert_table(&path, OutputFormat::Csv, table).unwrap();
        let counts: Vec<_> = report
            .note_details
            .iter()
            .filter(|detail| detail.kind == NoteKind::SheetChosen)
            .map(|detail| detail.count)
            .collect();
        assert_eq!(counts, expected, "{table:?}");
    }
    let options = ConvertOptions {
        to: OutputFormat::Csv,
        fail_on_loss: true,
        ..Default::default()
    };
    let output = path.with_extension("refused");
    let error = convert(&path, &output, &options, |_| {}).unwrap_err();
    assert!(
        error.to_string().contains(
            " 1 other table would be left out. Another table can be chosen by name (--table NAME"
        ),
        "{error}"
    );
    assert!(!output.exists());
}

#[test]
fn a_geopackage_with_only_raster_tiles_refuses_by_name() {
    let gpkg = Gpkg::new();
    gpkg.conn
        .execute_batch(
            "CREATE TABLE ortho (id INTEGER PRIMARY KEY, tile_data BLOB);
             INSERT INTO gpkg_contents (table_name, data_type, identifier, srs_id) VALUES ('ortho', 'tiles', 'ortho', 4326);",
        )
        .unwrap();
    let (_dir, path) = gpkg.close();
    let message = convert_file(&path, OutputFormat::Csv)
        .unwrap_err()
        .to_string();
    assert!(message.contains("1 raster tile tables"), "{message}");
    assert!(message.contains("no feature tables"), "{message}");
}

#[test]
fn a_plain_sqlite_file_with_the_gpkg_extension_refuses_naming_the_missing_table() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("plain.gpkg");
    let conn = rusqlite::Connection::open(&path).unwrap();
    conn.execute_batch("CREATE TABLE t (a); INSERT INTO t VALUES (1);")
        .unwrap();
    drop(conn);
    let message = convert_file(&path, OutputFormat::Csv)
        .unwrap_err()
        .to_string();
    assert!(message.contains("gpkg_contents"), "{message}");
}

#[test]
fn an_attribute_named_geometry_beside_another_geometry_column_refuses_by_name() {
    let gpkg = Gpkg::new();
    gpkg.features("places", "geom", 4326, ", geometry TEXT, name TEXT");
    let (_dir, path) = gpkg.close();
    let message = convert_file(&path, OutputFormat::Csv)
        .unwrap_err()
        .to_string();
    assert!(message.contains("geometry"), "{message}");
}

#[test]
fn an_unlisted_spatial_reference_system_refuses_naming_its_id() {
    let gpkg = Gpkg::simple(9999, vec![]);
    let (_dir, path) = gpkg.close();
    let message = convert_file(&path, OutputFormat::Csv)
        .unwrap_err()
        .to_string();
    assert!(message.contains("9999"), "{message}");
}

#[test]
fn unlisted_user_tables_are_counted_but_index_storage_is_not() {
    let gpkg = Gpkg::simple(4326, vec![Some(blob(4326, &wkb_point(12.0, 34.0)))]);
    gpkg.conn
        .execute_batch(
            "CREATE TABLE owners (id INTEGER PRIMARY KEY, name TEXT);
             INSERT INTO owners VALUES (1, 'Ann');
             CREATE TABLE gpkg_ogr_contents (table_name TEXT);
             CREATE TABLE gpkgext_relations (id INTEGER PRIMARY KEY);
             CREATE VIRTUAL TABLE search USING fts5(body);
             CREATE VIRTUAL TABLE bounds USING rtree(id, minx, maxx, miny, maxy);
             CREATE VIEW overview AS SELECT * FROM owners;
             CREATE TABLE search_notes (id INTEGER PRIMARY KEY);
             CREATE TABLE other_data (id INTEGER PRIMARY KEY);
             INSERT INTO gpkg_contents (table_name, data_type) VALUES ('OTHER_DATA', 'attributes');",
        )
        .unwrap();
    let (_dir, path) = gpkg.close();
    let (_, report) = convert_file(&path, OutputFormat::Csv).unwrap();
    let inspection = iqleb_core::inspect(&path, None).unwrap();
    for details in [&report.note_details, &inspection.note_details] {
        let dropped = details
            .iter()
            .find(|detail| detail.kind == NoteKind::GeodataDropped)
            .unwrap();
        assert_eq!(dropped.count, Some(3));
    }
    let text = report.notes.join("\n");
    assert!(text.contains("2 unlisted tables"), "{text}");
    assert!(text.contains("1 attribute tables"), "{text}");
}

#[test]
fn strict_conversion_refuses_an_unlisted_table_before_publication() {
    let gpkg = Gpkg::simple(4326, vec![Some(blob(4326, &wkb_point(12.0, 34.0)))]);
    gpkg.conn
        .execute_batch("CREATE TABLE owners (name TEXT); INSERT INTO owners VALUES ('Ann');")
        .unwrap();
    let (_dir, path) = gpkg.close();
    let options = ConvertOptions {
        to: OutputFormat::Csv,
        fail_on_loss: true,
        ..Default::default()
    };
    let output = path.with_extension("csv");
    let error = convert(&path, &output, &options, |_| {}).unwrap_err();
    assert!(error.to_string().contains("geodataDropped"), "{error}");
    assert!(!output.exists());
}
