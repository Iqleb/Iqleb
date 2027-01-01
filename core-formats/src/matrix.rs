use crate::{InputFormat, Maturity, OutputFormat};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Route {
    pub output: OutputFormat,
    pub maturity: Maturity,
}

pub(crate) struct Row {
    pub(crate) routes: &'static [Route],
    pub(crate) outputs: &'static [OutputFormat],
}

macro_rules! matrix_row {
    ($name:ident, [$($input:ident),+], [$($output:ident: $maturity:ident),+ $(,)?]) => {
        pub(crate) const $name: $crate::matrix::Row = $crate::matrix::Row {
            routes: &[$($crate::Route {
                output: $crate::OutputFormat::$output,
                maturity: $crate::Maturity::$maturity,
            }),+],
            outputs: $crate::family::family_closed(
                &[$($crate::InputFormat::$input),+],
                &[$($crate::OutputFormat::$output),+],
            ),
        };
    };
}

pub(crate) use matrix_row;

matrix_row!(
    PDF_ROW,
    [Pdf],
    [
        Parquet: Beta,
        Arrow: Beta,
        Csv: Beta,
        Tsv: Beta,
        Psv: Beta,
        Json: Beta,
        Jsonl: Beta,
        Xlsx: Beta,
        Ods: Beta,
        Docx: Stable,
        Markdown: Stable,
        PlainText: Stable,
        Html: Stable,
        Epub: Beta,
        Pptx: Beta,
    ]
);

matrix_row!(
    DOCX_ROW,
    [Docx],
    [
        Markdown: Stable,
        PlainText: Stable,
        Html: Stable,
        Epub: Stable,
        Odt: Stable,
    ]
);

matrix_row!(
    MARKDOWN_ROW,
    [Markdown],
    [
        Docx: Stable,
        PlainText: Stable,
        Html: Stable,
        Epub: Stable,
        Odt: Stable,
    ]
);

matrix_row!(
    EPUB_ROW,
    [Epub],
    [
        Docx: Stable,
        Markdown: Stable,
        PlainText: Stable,
        Html: Stable,
    ]
);

matrix_row!(
    ODT_ROW,
    [Odt],
    [
        Docx: Stable,
        Markdown: Stable,
        PlainText: Stable,
    ]
);

matrix_row!(
    FB2_ROW,
    [Fb2],
    [
        Docx: Stable,
        Markdown: Stable,
        PlainText: Stable,
    ]
);

matrix_row!(
    NOTEBOOK_ROW,
    [Ipynb],
    [
        Markdown: Stable,
        PlainText: Stable,
        Html: Stable,
    ]
);

matrix_row!(
    MAIL_ROW,
    [Eml, Mbox],
    [
        Markdown: Beta,
        PlainText: Beta,
        Html: Beta,
    ]
);

matrix_row!(
    RTF_ROW,
    [Rtf],
    [
        Docx: Stable,
        Markdown: Stable,
        PlainText: Stable,
    ]
);

matrix_row!(
    APPLE_TEXT_ROW,
    [Rtfd, TextClipping],
    [
        Docx: Beta,
        Markdown: Beta,
        PlainText: Beta,
    ]
);

matrix_row!(
    HTML_ROW,
    [Html],
    [
        Docx: Stable,
        Markdown: Stable,
        PlainText: Stable,
    ]
);

matrix_row!(
    PLAIN_TEXT_ROW,
    [PlainText],
    [
        Docx: Stable,
        Markdown: Stable,
        Html: Stable,
        Epub: Stable,
        Odt: Stable,
    ]
);

matrix_row!(
    MARKUP_ROW,
    [Asciidoc, Rst],
    [
        Docx: Beta,
        Markdown: Beta,
        PlainText: Beta,
        Html: Beta,
    ]
);

matrix_row!(
    CSV_ROW,
    [Csv],
    [
        Parquet: Stable,
        Arrow: Stable,
        Tsv: Stable,
        Psv: Stable,
        DelimitedText: Stable,
        Json: Stable,
        Jsonl: Stable,
        Msgpack: Stable,
        Bson: Stable,
        Cbor: Stable,
        Xlsx: Stable,
        Ods: Stable,
        Markdown: Beta,
        Pdf: Beta,
    ]
);

matrix_row!(
    TSV_ROW,
    [Tsv],
    [
        Parquet: Stable,
        Arrow: Stable,
        Csv: Stable,
        Psv: Stable,
        DelimitedText: Stable,
        Json: Stable,
        Jsonl: Stable,
        Msgpack: Stable,
        Bson: Stable,
        Cbor: Stable,
        Xlsx: Stable,
        Ods: Stable,
        Markdown: Beta,
        Pdf: Beta,
    ]
);

matrix_row!(
    PSV_ROW,
    [Psv],
    [
        Parquet: Stable,
        Arrow: Stable,
        Csv: Stable,
        Tsv: Stable,
        DelimitedText: Stable,
        Json: Stable,
        Jsonl: Stable,
        Msgpack: Stable,
        Bson: Stable,
        Cbor: Stable,
        Xlsx: Stable,
        Ods: Stable,
        Markdown: Beta,
    ]
);

matrix_row!(
    TXT_ROW,
    [Txt],
    [
        Parquet: Stable,
        Arrow: Stable,
        Csv: Stable,
        Tsv: Stable,
        Psv: Stable,
        Json: Stable,
        Jsonl: Stable,
        Msgpack: Stable,
        Bson: Stable,
        Cbor: Stable,
        Xlsx: Stable,
        Ods: Stable,
    ]
);

matrix_row!(
    XLS_ROW,
    [Xls, Xlsb],
    [
        Parquet: Stable,
        Arrow: Stable,
        Csv: Stable,
        Tsv: Stable,
        Psv: Stable,
        DelimitedText: Stable,
        Json: Stable,
        Jsonl: Stable,
        Msgpack: Stable,
        Bson: Stable,
        Cbor: Stable,
        Xlsx: Stable,
        Ods: Stable,
        Markdown: Beta,
        Pdf: Beta,
    ]
);

matrix_row!(
    NO_TWIN_ROW,
    [Avro, Orc, Sqlite, Vcard, Icalendar, Dbf, Fwf, Stata, Xml, HtmlTables],
    [
        Parquet: Stable,
        Arrow: Stable,
        Csv: Stable,
        Tsv: Stable,
        Psv: Stable,
        DelimitedText: Stable,
        Json: Stable,
        Jsonl: Stable,
        Msgpack: Stable,
        Bson: Stable,
        Cbor: Stable,
        Xlsx: Stable,
        Ods: Stable,
        Markdown: Beta,
    ]
);

matrix_row!(
    XPT_ROW,
    [Xpt],
    [
        Parquet: Beta,
        Arrow: Beta,
        Csv: Beta,
        Tsv: Beta,
        Psv: Beta,
        DelimitedText: Beta,
        Json: Beta,
        Jsonl: Beta,
        Msgpack: Beta,
        Bson: Beta,
        Cbor: Beta,
        Xlsx: Beta,
        Ods: Beta,
        Markdown: Beta,
    ]
);

matrix_row!(
    GEODATA_ROW,
    [Geojson, Gpx, Kml, Kmz, Shapefile, Geopackage],
    [
        Parquet: Beta,
        Arrow: Beta,
        Csv: Beta,
        Tsv: Beta,
        Psv: Beta,
        DelimitedText: Beta,
        Json: Beta,
        Jsonl: Beta,
        Msgpack: Beta,
        Bson: Beta,
        Cbor: Beta,
        Xlsx: Beta,
        Ods: Beta,
        Geojson: Beta,
        Gpx: Beta,
        Kml: Beta,
        Kmz: Beta,
        Markdown: Beta,
    ]
);

matrix_row!(
    ODS_ROW,
    [Ods],
    [
        Parquet: Stable,
        Arrow: Stable,
        Csv: Stable,
        Tsv: Stable,
        Psv: Stable,
        DelimitedText: Stable,
        Json: Stable,
        Jsonl: Stable,
        Msgpack: Stable,
        Bson: Stable,
        Cbor: Stable,
        Xlsx: Stable,
        Markdown: Beta,
        Pdf: Beta,
    ]
);

matrix_row!(
    JSON_ROW,
    [Json],
    [
        Parquet: Stable,
        Arrow: Stable,
        Csv: Stable,
        Tsv: Stable,
        Psv: Stable,
        DelimitedText: Stable,
        Jsonl: Stable,
        Msgpack: Stable,
        Bson: Stable,
        Cbor: Stable,
        Xlsx: Stable,
        Ods: Stable,
        Markdown: Beta,
    ]
);

matrix_row!(
    JSONL_ROW,
    [Jsonl],
    [
        Parquet: Stable,
        Arrow: Stable,
        Csv: Stable,
        Tsv: Stable,
        Psv: Stable,
        DelimitedText: Stable,
        Json: Stable,
        Msgpack: Stable,
        Bson: Stable,
        Cbor: Stable,
        Xlsx: Stable,
        Ods: Stable,
        Markdown: Beta,
    ]
);

matrix_row!(
    XLSX_ROW,
    [Xlsx],
    [
        Parquet: Stable,
        Arrow: Stable,
        Csv: Stable,
        Tsv: Stable,
        Psv: Stable,
        DelimitedText: Stable,
        Json: Stable,
        Jsonl: Stable,
        Msgpack: Stable,
        Bson: Stable,
        Cbor: Stable,
        Ods: Stable,
        Markdown: Beta,
        Pdf: Beta,
    ]
);

matrix_row!(
    PARQUET_ROW,
    [Parquet],
    [
        Parquet: Stable,
        Arrow: Stable,
        Csv: Stable,
        Tsv: Stable,
        Psv: Stable,
        DelimitedText: Stable,
        Json: Stable,
        Jsonl: Stable,
        Msgpack: Stable,
        Bson: Stable,
        Cbor: Stable,
        Xlsx: Stable,
        Ods: Stable,
        Markdown: Beta,
    ]
);

matrix_row!(
    ARROW_ROW,
    [Arrow],
    [
        Parquet: Stable,
        Csv: Stable,
        Tsv: Stable,
        Psv: Stable,
        DelimitedText: Stable,
        Json: Stable,
        Jsonl: Stable,
        Msgpack: Stable,
        Bson: Stable,
        Cbor: Stable,
        Xlsx: Stable,
        Ods: Stable,
        Markdown: Beta,
    ]
);

matrix_row!(
    IMAGE_ROW,
    [Png, Jpeg, Bmp, Tiff, Webp, Gif, Tga, Pnm, Qoi, Ico, Icns],
    [
        Png: Stable,
        Jpeg: Stable,
        Bmp: Stable,
        Tiff: Stable,
        Webp: Stable,
        Gif: Stable,
        Tga: Stable,
        Pnm: Stable,
        Qoi: Stable,
        Ico: Stable,
        Icns: Stable,
        Pdf: Stable,
    ]
);

matrix_row!(
    PSD_ROW,
    [Psd],
    [
        Png: Beta,
        Jpeg: Beta,
        Bmp: Beta,
        Tiff: Beta,
        Webp: Beta,
        Gif: Beta,
        Tga: Beta,
        Pnm: Beta,
        Qoi: Beta,
        Ico: Beta,
        Icns: Beta,
        Pdf: Beta,
    ]
);

matrix_row!(
    RAW_ROW,
    [Raw],
    [
        Png: Beta,
        Jpeg: Beta,
        Bmp: Beta,
        Tiff: Beta,
        Webp: Beta,
        Gif: Beta,
        Tga: Beta,
        Pnm: Beta,
        Qoi: Beta,
        Ico: Beta,
        Icns: Beta,
        Pdf: Beta,
    ]
);

matrix_row!(
    SVG_ROW,
    [Svg],
    [
        Png: Beta,
        Pdf: Beta,
    ]
);

matrix_row!(
    MSGPACK_ROW,
    [Msgpack],
    [
        Parquet: Stable,
        Arrow: Stable,
        Csv: Stable,
        Tsv: Stable,
        Psv: Stable,
        DelimitedText: Stable,
        Json: Stable,
        Jsonl: Stable,
        Bson: Stable,
        Cbor: Stable,
        Xlsx: Stable,
        Ods: Stable,
        Markdown: Beta,
    ]
);

matrix_row!(
    BSON_ROW,
    [Bson],
    [
        Parquet: Stable,
        Arrow: Stable,
        Csv: Stable,
        Tsv: Stable,
        Psv: Stable,
        DelimitedText: Stable,
        Json: Stable,
        Jsonl: Stable,
        Msgpack: Stable,
        Cbor: Stable,
        Xlsx: Stable,
        Ods: Stable,
        Markdown: Beta,
    ]
);

matrix_row!(
    CBOR_ROW,
    [Cbor],
    [
        Parquet: Stable,
        Arrow: Stable,
        Csv: Stable,
        Tsv: Stable,
        Psv: Stable,
        DelimitedText: Stable,
        Json: Stable,
        Jsonl: Stable,
        Msgpack: Stable,
        Bson: Stable,
        Xlsx: Stable,
        Ods: Stable,
        Markdown: Beta,
    ]
);

matrix_row!(
    PCM_AUDIO_ROW,
    [Wav, Aiff],
    [
        Wav: Stable,
        Aiff: Stable,
        Flac: Beta,
        M4a: Beta,
        Caf: Beta,
        Au: Beta,
    ]
);

matrix_row!(
    FLAC_ROW,
    [Flac],
    [
        Wav: Beta,
        Aiff: Beta,
        Flac: Beta,
        M4a: Beta,
        Caf: Beta,
        Au: Beta,
    ]
);

pub fn allowed_outputs(input: InputFormat) -> &'static [OutputFormat] {
    input.matrix_row().outputs
}

pub fn routes(input: InputFormat) -> &'static [Route] {
    input.matrix_row().routes
}

pub fn route_maturity(input: InputFormat, output: OutputFormat) -> Option<Maturity> {
    routes(input)
        .iter()
        .find(|route| route.output == output)
        .map(|route| route.maturity)
}
