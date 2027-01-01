use std::path::PathBuf;

use iqleb_core::{
    convert, CodePage, ConvertOptions, ConvertReport, CsvOptions, InputEncoding, NoteKind,
    OutputFormat,
};

use super::shapefile_support::WGS84_PRJ;
use super::support::{convert_file, convert_table, dropped_count, fixture};

fn staged(file: &str, leave_out: &[&str]) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let stem = file.split('.').next().unwrap();
    for entry in std::fs::read_dir(fixture("gdal")).unwrap() {
        let path = entry.unwrap().path();
        let extension = path.extension().and_then(|e| e.to_str()).unwrap_or("");
        if path.file_stem().and_then(|s| s.to_str()) == Some(stem)
            && !leave_out.contains(&extension)
        {
            std::fs::copy(&path, dir.path().join(path.file_name().unwrap())).unwrap();
        }
    }
    let input = dir.path().join(file);
    (dir, input)
}

fn converted(file: &str, to: OutputFormat, table: Option<&str>) -> (String, ConvertReport) {
    let (_dir, input) = staged(file, &[]);
    let (output, report) = convert_table(&input, to, table).unwrap();
    (std::fs::read_to_string(output).unwrap(), report)
}

fn notes(report: &ConvertReport) -> String {
    report.notes.join("\n")
}

const PLACES_CSV: &str = "geometry,name,pop\nPOINT (31.2357 30.0444),القاهرة,9540000\nPOINT (36.2765 33.5138),دمشق,2079000\nPOINT (58.4059 23.588),Muscat,1421000\n";

#[test]
fn gdal_shapefiles_convert_to_csv() {
    let cases = [
        ("places.shp", PLACES_CSV),
        (
            "roads.shp",
            "geometry,ref\n\"LINESTRING (31 30, 31.5 30.25, 32 30.5)\",R1\n\"MULTILINESTRING ((35 33, 35.5 33.5), (36 34, 36.5 34.5))\",R2\n",
        ),
        (
            "parcels.shp",
            "geometry,code\n\"POLYGON ((0 0, 0 10, 10 10, 10 0, 0 0), (2 2, 8 2, 8 8, 2 8, 2 2))\",P1\n\"MULTIPOLYGON (((20 0, 20 4, 24 4, 24 0, 20 0), (21 1, 23 1, 23 3, 21 3, 21 1)), ((30 0, 30 2, 32 2, 32 0, 30 0)))\",P2\n",
        ),
        (
            "peaks.shp",
            "geometry,name\nPOINT Z (57.2633 23.2372 3009),Jabal Shams\nPOINT Z (33.9754 28.5394 2285.5),Jebel Musa\n",
        ),
    ];
    for (file, expected) in cases {
        let (text, report) = converted(file, OutputFormat::Csv, None);
        assert_eq!(text, expected, "{file}");
        assert!(
            report
                .note_details
                .iter()
                .all(|d| d.kind != NoteKind::GeodataDropped),
            "{file}: {}",
            notes(&report)
        );
    }
    let (_, report) = converted("places.shp", OutputFormat::Csv, None);
    let detail = report
        .note_details
        .iter()
        .find(|d| d.kind == NoteKind::GeodataReport)
        .unwrap();
    assert_eq!(detail.key.as_deref(), Some(WGS84_PRJ));
}

#[test]
fn gdal_shapefiles_convert_to_geojson() {
    let cases = [
        (
            "places.shp",
            "{\"type\":\"FeatureCollection\",\"features\":[\n{\"type\":\"Feature\",\"geometry\":{\"type\":\"Point\",\"coordinates\":[31.2357,30.0444]},\"properties\":{\"name\":\"القاهرة\",\"pop\":9540000}},\n{\"type\":\"Feature\",\"geometry\":{\"type\":\"Point\",\"coordinates\":[36.2765,33.5138]},\"properties\":{\"name\":\"دمشق\",\"pop\":2079000}},\n{\"type\":\"Feature\",\"geometry\":{\"type\":\"Point\",\"coordinates\":[58.4059,23.588]},\"properties\":{\"name\":\"Muscat\",\"pop\":1421000}}\n]}\n",
        ),
        (
            "roads.shp",
            "{\"type\":\"FeatureCollection\",\"features\":[\n{\"type\":\"Feature\",\"geometry\":{\"type\":\"LineString\",\"coordinates\":[[31.0,30.0],[31.5,30.25],[32.0,30.5]]},\"properties\":{\"ref\":\"R1\"}},\n{\"type\":\"Feature\",\"geometry\":{\"type\":\"MultiLineString\",\"coordinates\":[[[35.0,33.0],[35.5,33.5]],[[36.0,34.0],[36.5,34.5]]]},\"properties\":{\"ref\":\"R2\"}}\n]}\n",
        ),
        (
            "parcels.shp",
            "{\"type\":\"FeatureCollection\",\"features\":[\n{\"type\":\"Feature\",\"geometry\":{\"type\":\"Polygon\",\"coordinates\":[[[0.0,0.0],[0.0,10.0],[10.0,10.0],[10.0,0.0],[0.0,0.0]],[[2.0,2.0],[8.0,2.0],[8.0,8.0],[2.0,8.0],[2.0,2.0]]]},\"properties\":{\"code\":\"P1\"}},\n{\"type\":\"Feature\",\"geometry\":{\"type\":\"MultiPolygon\",\"coordinates\":[[[[20.0,0.0],[20.0,4.0],[24.0,4.0],[24.0,0.0],[20.0,0.0]],[[21.0,1.0],[23.0,1.0],[23.0,3.0],[21.0,3.0],[21.0,1.0]]],[[[30.0,0.0],[30.0,2.0],[32.0,2.0],[32.0,0.0],[30.0,0.0]]]]},\"properties\":{\"code\":\"P2\"}}\n]}\n",
        ),
        (
            "peaks.shp",
            "{\"type\":\"FeatureCollection\",\"features\":[\n{\"type\":\"Feature\",\"geometry\":{\"type\":\"Point\",\"coordinates\":[57.2633,23.2372,3009.0]},\"properties\":{\"name\":\"Jabal Shams\"}},\n{\"type\":\"Feature\",\"geometry\":{\"type\":\"Point\",\"coordinates\":[33.9754,28.5394,2285.5]},\"properties\":{\"name\":\"Jebel Musa\"}}\n]}\n",
        ),
    ];
    for (file, expected) in cases {
        let (text, _) = converted(file, OutputFormat::Geojson, None);
        assert_eq!(text, expected, "{file}");
    }
}

#[test]
fn a_gdal_cp1256_table_without_its_cpg_is_refused_until_the_encoding_is_named() {
    let (dir, input) = staged("places.shp", &["cpg"]);
    let message = convert_file(&input, OutputFormat::Csv)
        .unwrap_err()
        .to_string();
    assert!(message.contains("0x00"), "{message}");
    assert!(message.contains("--input-encoding"), "{message}");
    let options = ConvertOptions {
        to: OutputFormat::Csv,
        csv: CsvOptions {
            encoding: Some(InputEncoding::CodePage(CodePage::Windows1256)),
            ..Default::default()
        },
        ..Default::default()
    };
    let output = dir.path().join("named.csv");
    convert(&input, &output, &options, |_| {}).unwrap();
    assert_eq!(std::fs::read_to_string(output).unwrap(), PLACES_CSV);
}

#[test]
fn gdal_point_records_count_one_vertex_each() {
    let (_, report) = converted("peaks.shp", OutputFormat::Csv, None);
    assert!(
        notes(&report).contains("read as 2 features with 2 vertices"),
        "{}",
        notes(&report)
    );
}

#[test]
fn gdal_null_numbers_read_as_empty_cells() {
    let (text, _) = converted("nulls.shp", OutputFormat::Csv, None);
    assert_eq!(
        text,
        "geometry,name,pop,area\nPOINT (45.0367 12.7797),Aden,1000000,760.500000000000000\nPOINT (44.2075 15.3694),,,\n"
    );
}

#[test]
fn gdal_geopackage_tables_convert_to_csv() {
    let cases = [
        (
            "places",
            "geometry,fid,name,pop\nPOINT (31.2357 30.0444),1,القاهرة,9540000\nPOINT (36.2765 33.5138),2,دمشق,2079000\nPOINT (58.4059 23.588),3,Muscat,1421000\n",
        ),
        (
            "parcels",
            "geometry,fid,code\n\"MULTIPOLYGON (((0 0, 10 0, 10 10, 0 10, 0 0), (2 2, 2 8, 8 8, 8 2, 2 2)))\",1,P1\n\"MULTIPOLYGON (((20 0, 24 0, 24 4, 20 4, 20 0), (21 1, 21 3, 23 3, 23 1, 21 1)), ((30 0, 32 0, 32 2, 30 2, 30 0)))\",2,P2\n",
        ),
        (
            "peaks",
            "geometry,fid,name\nPOINT Z (57.2633 23.2372 3009),1,Jabal Shams\nPOINT Z (33.9754 28.5394 2285.5),2,Jebel Musa\n",
        ),
        (
            "roads",
            "geometry,fid,ref\n\"MULTILINESTRING ((31 30, 31.5 30.25, 32 30.5))\",1,R1\n\"MULTILINESTRING ((35 33, 35.5 33.5), (36 34, 36.5 34.5))\",2,R2\n",
        ),
    ];
    for (table, expected) in cases {
        let (text, report) = converted("features.gpkg", OutputFormat::Csv, Some(table));
        assert_eq!(text, expected, "{table}");
        assert!(
            notes(&report).contains("4 R-tree indexes ignored; 4 extension tables ignored"),
            "{}",
            notes(&report)
        );
    }
    let (_dir, input) = staged("features.gpkg", &[]);
    let tables = iqleb_core::sheets(&input).unwrap();
    assert_eq!(
        tables.iter().map(|t| t.name.as_str()).collect::<Vec<_>>(),
        ["places", "parcels", "peaks", "roads"]
    );
}

#[test]
fn gdal_geopackage_tables_convert_to_geojson_when_their_crs_is_epsg_4326() {
    let (text, _) = converted("features.gpkg", OutputFormat::Geojson, Some("roads"));
    assert_eq!(
        text,
        "{\"type\":\"FeatureCollection\",\"features\":[\n{\"type\":\"Feature\",\"geometry\":{\"type\":\"MultiLineString\",\"coordinates\":[[[31.0,30.0],[31.5,30.25],[32.0,30.5]]]},\"properties\":{\"fid\":1,\"ref\":\"R1\"}},\n{\"type\":\"Feature\",\"geometry\":{\"type\":\"MultiLineString\",\"coordinates\":[[[35.0,33.0],[35.5,33.5]],[[36.0,34.0],[36.5,34.5]]]},\"properties\":{\"fid\":2,\"ref\":\"R2\"}}\n]}\n"
    );
    let (text, _) = converted("features.gpkg", OutputFormat::Geojson, Some("places"));
    assert!(
        text.contains("{\"type\":\"Point\",\"coordinates\":[31.2357,30.0444]},\"properties\":{\"fid\":1,\"name\":\"القاهرة\",\"pop\":9540000}"),
        "{text}"
    );
    let (_dir, input) = staged("features.gpkg", &[]);
    let message = convert_table(&input, OutputFormat::Geojson, Some("peaks"))
        .unwrap_err()
        .to_string();
    assert!(message.contains("EPSG:4979"), "{message}");
}

#[test]
fn a_gdal_geopackage_without_other_content_drops_nothing() {
    let (_, report) = converted("features.gpkg", OutputFormat::Csv, Some("places"));
    assert!(
        report
            .note_details
            .iter()
            .all(|d| d.kind != NoteKind::GeodataDropped),
        "{}",
        notes(&report)
    );
    let (dir, input) = staged("features.gpkg", &[]);
    let options = ConvertOptions {
        to: OutputFormat::Csv,
        sheet: Some("places".parse().unwrap()),
        fail_on_loss: true,
        ..Default::default()
    };
    convert(&input, &dir.path().join("strict.csv"), &options, |_| {}).unwrap();
}

#[test]
fn a_gdal_raster_tile_table_is_dropped_with_a_count() {
    let (text, report) = converted("tiles.gpkg", OutputFormat::Csv, None);
    assert_eq!(
        text,
        "geometry,fid,name,pop\nPOINT (31.2357 30.0444),1,القاهرة,9540000\nPOINT (36.2765 33.5138),2,دمشق,2079000\nPOINT (58.4059 23.588),3,Muscat,1421000\n"
    );
    assert_eq!(dropped_count(&report), Some(1));
    assert!(
        notes(&report).contains("1 raster tile tables"),
        "{}",
        notes(&report)
    );
}
