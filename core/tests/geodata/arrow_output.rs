use arrow::datatypes::DataType;
use iqleb_core::OutputFormat;
use parquet::arrow::arrow_reader::ParquetRecordBatchReaderBuilder;

use super::support::{convert_file, stage};

#[test]
fn parquet_output_holds_plain_text_wkt_with_the_crs_as_field_metadata() {
    let staged = stage("gis_export.geojson");
    let (output, _) = convert_file(&staged.input, OutputFormat::Parquet).unwrap();
    let builder =
        ParquetRecordBatchReaderBuilder::try_new(std::fs::File::open(output).unwrap()).unwrap();
    let schema = builder.schema().clone();
    let geometry = schema.field(0);
    assert_eq!(geometry.name(), "geometry");
    assert_eq!(geometry.data_type(), &DataType::Utf8);
    assert_eq!(
        geometry.metadata().get("crs").map(String::as_str),
        Some("OGC:CRS84")
    );
    assert_eq!(
        schema.field_with_name("population").unwrap().data_type(),
        &DataType::Int64
    );
    assert_eq!(
        schema.field_with_name("capital").unwrap().data_type(),
        &DataType::Boolean
    );
    assert_eq!(
        schema.field_with_name("area_km2").unwrap().data_type(),
        &DataType::Float64
    );
}

#[test]
fn arrow_output_keeps_the_crs_metadata_too() {
    let staged = stage("earth.kml");
    let (output, _) = convert_file(&staged.input, OutputFormat::Arrow).unwrap();
    let reader =
        arrow::ipc::reader::FileReader::try_new(std::fs::File::open(output).unwrap(), None)
            .unwrap();
    let schema = reader.schema();
    assert_eq!(
        schema.field(0).metadata().get("crs").map(String::as_str),
        Some("OGC:CRS84")
    );
}
