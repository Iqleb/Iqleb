use arrow::array::{Array, RecordBatch, StringArray};
use arrow::datatypes::{DataType, SchemaRef};
use iqleb_core::{ConvertReport, NoteKind, OutputFormat};
use parquet::arrow::arrow_reader::ParquetRecordBatchReaderBuilder;

use super::support::{convert_table, fixture};

fn staged(file: &str) -> (tempfile::TempDir, std::path::PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join(file);
    std::fs::copy(fixture("ogr2ogr").join(file), &input).unwrap();
    (dir, input)
}

fn csv(file: &str, table: Option<&str>) -> (String, ConvertReport) {
    let (_dir, input) = staged(file);
    let (output, report) = convert_table(&input, OutputFormat::Csv, table).unwrap();
    (std::fs::read_to_string(output).unwrap(), report)
}

fn parquet(file: &str, table: Option<&str>) -> (SchemaRef, RecordBatch) {
    let (_dir, input) = staged(file);
    let (output, _) = convert_table(&input, OutputFormat::Parquet, table).unwrap();
    let builder =
        ParquetRecordBatchReaderBuilder::try_new(std::fs::File::open(output).unwrap()).unwrap();
    let schema = builder.schema().clone();
    let batches: Vec<RecordBatch> = builder.build().unwrap().map(Result::unwrap).collect();
    let batch = arrow::compute::concat_batches(&schema, &batches).unwrap();
    (schema, batch)
}

fn types(schema: &SchemaRef) -> Vec<(String, DataType)> {
    schema
        .fields()
        .iter()
        .map(|field| (field.name().clone(), field.data_type().clone()))
        .collect()
}

fn text(batch: &RecordBatch, column: &str) -> Vec<Option<String>> {
    let array = batch
        .column_by_name(column)
        .unwrap()
        .as_any()
        .downcast_ref::<StringArray>()
        .unwrap();
    (0..array.len())
        .map(|i| (!array.is_null(i)).then(|| array.value(i).to_owned()))
        .collect()
}

fn owned(values: &[Option<&str>]) -> Vec<Option<String>> {
    values.iter().map(|v| v.map(str::to_owned)).collect()
}

const PLACES_GEOMETRY: [Option<&str>; 4] = [
    Some("POINT Z (35.2332 31.7767 754)"),
    Some("LINESTRING (35.9106 31.9539, 35.9304 31.9632, 35.95 31.97)"),
    Some("POLYGON ((46.6 24.6, 46.8 24.6, 46.8 24.8, 46.6 24.8, 46.6 24.6), (46.65 24.65, 46.7 24.65, 46.7 24.7, 46.65 24.7, 46.65 24.65))"),
    None,
];

const KMZ_GEOMETRY: [Option<&str>; 4] = [
    Some("POINT Z (35.2332 31.7767 754)"),
    Some("LINESTRING Z (35.9106 31.9539 0, 35.9304 31.9632 0, 35.95 31.97 0)"),
    Some("POLYGON Z ((46.6 24.6 0, 46.8 24.6 0, 46.8 24.8 0, 46.6 24.8 0, 46.6 24.6 0), (46.65 24.65 0, 46.7 24.65 0, 46.7 24.7 0, 46.65 24.7 0, 46.65 24.65 0))"),
    None,
];

const PLACES_NAMES: [Option<&str>; 4] = [
    Some("القدس"),
    Some("طريق المطار"),
    Some("الرياض"),
    Some("بلا موقع"),
];

#[test]
fn a_gdal_geojson_converts_to_csv_with_typed_properties() {
    let (text, report) = csv("places.geojson", None);
    assert_eq!(
        text,
        "geometry,name,pop,area,capital\n\
         POINT Z (35.2332 31.7767 754),القدس,971800,125.156,true\n\
         \"LINESTRING (35.9106 31.9539, 35.9304 31.9632, 35.95 31.97)\",طريق المطار,,,false\n\
         \"POLYGON ((46.6 24.6, 46.8 24.6, 46.8 24.8, 46.6 24.8, 46.6 24.6), (46.65 24.65, 46.7 24.65, 46.7 24.7, 46.65 24.7, 46.65 24.65))\",الرياض,7676654,1973.0,true\n\
         ,بلا موقع,0,0.5,false\n"
    );
    assert!(report
        .note_details
        .iter()
        .all(|d| d.kind != NoteKind::GeodataDropped));
}

#[test]
fn a_gdal_geojson_converts_to_parquet_with_typed_properties() {
    let (schema, batch) = parquet("places.geojson", None);
    assert_eq!(
        types(&schema),
        [
            ("geometry".to_owned(), DataType::Utf8),
            ("name".to_owned(), DataType::Utf8),
            ("pop".to_owned(), DataType::Int64),
            ("area".to_owned(), DataType::Float64),
            ("capital".to_owned(), DataType::Boolean),
        ]
    );
    assert_eq!(
        schema.field(0).metadata().get("crs").map(String::as_str),
        Some("OGC:CRS84")
    );
    assert_eq!(text(&batch, "geometry"), owned(&PLACES_GEOMETRY));
    assert_eq!(text(&batch, "name"), owned(&PLACES_NAMES));
    assert_eq!(batch.column_by_name("pop").unwrap().null_count(), 1);
}

#[test]
fn a_gdal_kml_converts_to_csv_with_its_schema_data_as_text() {
    let (text, report) = csv("places.kml", None);
    assert_eq!(
        text,
        "geometry,folder,name,pop,area,capital\n\
         POINT Z (35.2332 31.7767 754),places,القدس,971800,125.156,1\n\
         \"LINESTRING (35.9106 31.9539, 35.9304 31.9632, 35.95 31.97)\",places,طريق المطار,,,0\n\
         \"POLYGON ((46.6 24.6, 46.8 24.6, 46.8 24.8, 46.6 24.8, 46.6 24.6), (46.65 24.65, 46.7 24.65, 46.7 24.7, 46.65 24.7, 46.65 24.65))\",places,الرياض,7676654,1973,1\n\
         ,places,بلا موقع,0,0.5,0\n"
    );
    assert!(
        report.notes.iter().any(|n| n.contains("2 styles")),
        "{:?}",
        report.notes
    );
}

#[test]
fn a_gdal_kml_converts_to_parquet_with_text_columns() {
    let (schema, batch) = parquet("places.kml", None);
    assert_eq!(
        types(&schema),
        ["geometry", "folder", "name", "pop", "area", "capital"]
            .map(|name| (name.to_owned(), DataType::Utf8))
    );
    assert_eq!(text(&batch, "geometry"), owned(&PLACES_GEOMETRY));
    assert_eq!(text(&batch, "name"), owned(&PLACES_NAMES));
    assert_eq!(
        text(&batch, "area"),
        owned(&[Some("125.156"), None, Some("1973"), Some("0.5")])
    );
}

#[test]
fn gdal_kmz_reads_the_layer_its_network_link_names() {
    let (_, batch) = parquet("places.kmz", None);
    assert_eq!(text(&batch, "geometry"), owned(&KMZ_GEOMETRY));
    assert_eq!(text(&batch, "name"), owned(&PLACES_NAMES));
    let (text, _) = csv("places.kmz", None);
    assert_eq!(text.lines().count(), 5, "{text}");
}

#[test]
fn a_gdal_gpx_converts_waypoints_routes_and_tracks_to_csv() {
    let cases = [
        (
            None,
            "geometry,name,desc,ele,time,pop\n\
             POINT Z (39.8262 21.4225 277),مكة المكرمة,نقطة البداية,277.0,2026-10-01T06:00:00Z,2385509\n\
             POINT Z (39.6142 24.4672 608.5),المدينة المنورة,,608.5,2026-10-01T09:30:00Z,1488782\n",
        ),
        (
            Some("routes"),
            "geometry,name\n\"LINESTRING (39.8262 21.4225, 39.7 22.9, 39.6142 24.4672)\",طريق الهجرة\n",
        ),
        (
            Some("tracks"),
            "geometry,name\n\"MULTILINESTRING ((31.2357 30.0444, 31.2358 30.0445), (31.236 30.045, 31.2365 30.0452))\",جولة القاهرة\n",
        ),
        (
            Some("track_points"),
            "geometry,track,segment\nPOINT (31.2357 30.0444),0,0\nPOINT (31.2358 30.0445),0,0\nPOINT (31.236 30.045),0,1\nPOINT (31.2365 30.0452),0,1\n",
        ),
    ];
    for (table, expected) in cases {
        assert_eq!(csv("trip.gpx", table).0, expected, "{table:?}");
    }
}

#[test]
fn a_gdal_gpx_converts_to_parquet_with_its_extension_as_text() {
    let (schema, batch) = parquet("trip.gpx", None);
    assert_eq!(
        types(&schema),
        [
            ("geometry".to_owned(), DataType::Utf8),
            ("name".to_owned(), DataType::Utf8),
            ("desc".to_owned(), DataType::Utf8),
            ("ele".to_owned(), DataType::Float64),
            ("time".to_owned(), DataType::Utf8),
            ("pop".to_owned(), DataType::Utf8),
        ]
    );
    assert_eq!(
        text(&batch, "name"),
        owned(&[Some("مكة المكرمة"), Some("المدينة المنورة")])
    );
    assert_eq!(
        text(&batch, "pop"),
        owned(&[Some("2385509"), Some("1488782")])
    );
}
