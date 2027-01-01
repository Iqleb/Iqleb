use crate::common::options::options_for;
use arrow::array::{RecordBatch, TimestampMicrosecondArray};
use arrow::datatypes::{DataType, Field, Schema, TimeUnit};
use chrono::NaiveDateTime;
use iqleb_core::{convert, OutputFormat};
use parquet::arrow::ArrowWriter;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub(super) const US_PER_DAY: i64 = 86_400_000_000;

pub(super) fn us_of(literal: &str) -> i64 {
    NaiveDateTime::parse_from_str(literal, "%Y-%m-%dT%H:%M:%S%.f")
        .expect("a literal timestamp")
        .and_utc()
        .timestamp_micros()
}

pub(super) fn oracle_serial(us: i64) -> f64 {
    let dt = chrono::DateTime::from_timestamp_micros(us)
        .expect("inside chrono's range")
        .naive_utc();
    let epoch = chrono::NaiveDate::from_ymd_opt(1899, 12, 31).expect("1899-12-31");
    let mut days = (dt.date() - epoch).num_days() as f64;
    if days > 59.0 {
        days += 1.0;
    }
    days + us.rem_euclid(US_PER_DAY) as f64 / US_PER_DAY as f64
}

pub(super) fn write_xlsx(dir: &Path, values: &[i64]) -> PathBuf {
    let schema = Arc::new(Schema::new(vec![Field::new(
        "v",
        DataType::Timestamp(TimeUnit::Microsecond, None),
        true,
    )]));
    let array = TimestampMicrosecondArray::from(values.to_vec());
    let batch = RecordBatch::try_new(schema.clone(), vec![Arc::new(array)]).expect("batch");
    let seed = dir.join("seed.parquet");
    let mut writer =
        ArrowWriter::try_new(File::create(&seed).expect("create"), schema, None).expect("writer");
    writer.write(&batch).expect("write");
    writer.close().expect("close");

    let out = dir.join("out.xlsx");
    convert(&seed, &out, &options_for(OutputFormat::Xlsx), |_| {}).expect("convert to xlsx");
    out
}

pub(super) fn serials_written(path: &Path) -> Vec<f64> {
    use calamine::{open_workbook_auto, Data, Reader};
    let mut wb = open_workbook_auto(path).expect("open the workbook");
    let name = wb.sheet_names()[0].clone();
    let range = wb.worksheet_range(&name).expect("range");
    range
        .rows()
        .skip(1)
        .map(|row| match &row[0] {
            Data::DateTime(edt) => edt.as_f64(),
            Data::Float(f) => *f,
            other => panic!("expected a datetime cell, got {other:?}"),
        })
        .collect()
}

pub(super) fn sixteen_digits(serial: f64) -> String {
    let text = format!("{serial:.11}");
    text.trim_end_matches('0').trim_end_matches('.').to_string()
}

pub(super) fn workbook_of_serial_text(
    dir: &Path,
    texts: &[impl AsRef<str>],
    date1904: bool,
) -> PathBuf {
    let rows: String = texts
        .iter()
        .enumerate()
        .map(|(i, text)| {
            format!(
                r#"<row r="{r}"><c r="A{r}" s="1"><v>{text}</v></c></row>"#,
                r = i + 2,
                text = text.as_ref()
            )
        })
        .collect();
    let header = r#"<row r="1"><c r="A1" t="inlineStr"><is><t>v</t></is></c></row>"#;
    pack_workbook(dir, &format!("{header}{rows}"), date1904)
}

pub(super) fn pack_workbook(dir: &Path, sheet_data: &str, date1904: bool) -> PathBuf {
    use std::io::Write;
    let main = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
    let relationships = "http://schemas.openxmlformats.org/package/2006/relationships";
    let office = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
    let date_system = if date1904 {
        r#"<workbookPr date1904="1"/>"#
    } else {
        ""
    };
    let parts = [
        (
            "_rels/.rels",
            format!(
                r#"<Relationships xmlns="{relationships}"><Relationship Id="rId1" Type="{office}/officeDocument" Target="xl/workbook.xml"/></Relationships>"#
            ),
        ),
        (
            "xl/workbook.xml",
            format!(
                r#"<workbook xmlns="{main}" xmlns:r="{office}">{date_system}<sheets><sheet name="Sheet1" sheetId="1" r:id="rId1"/></sheets></workbook>"#
            ),
        ),
        (
            "xl/_rels/workbook.xml.rels",
            format!(
                r#"<Relationships xmlns="{relationships}"><Relationship Id="rId1" Type="{office}/worksheet" Target="worksheets/sheet1.xml"/></Relationships>"#
            ),
        ),
        (
            "xl/styles.xml",
            format!(
                r#"<styleSheet xmlns="{main}"><numFmts count="1"><numFmt numFmtId="164" formatCode="yyyy-mm-dd h:mm:ss"/></numFmts><cellXfs count="2"><xf numFmtId="0"/><xf numFmtId="164" applyNumberFormat="1"/></cellXfs></styleSheet>"#
            ),
        ),
        (
            "xl/worksheets/sheet1.xml",
            format!(r#"<worksheet xmlns="{main}"><sheetData>{sheet_data}</sheetData></worksheet>"#),
        ),
    ];
    let path = dir.join("sixteen-digits.xlsx");
    let mut zip = zip::ZipWriter::new(File::create(&path).expect("create the workbook"));
    let options: zip::write::FileOptions<()> =
        zip::write::FileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    for (name, body) in parts {
        zip.start_file(name, options).expect("start entry");
        zip.write_all(body.as_bytes()).expect("write entry");
    }
    zip.finish().expect("finish the workbook");
    path
}

pub(super) fn json_lines(values: impl IntoIterator<Item = impl std::fmt::Display>) -> Vec<String> {
    values
        .into_iter()
        .map(|value| format!("{{\"v\":\"{value}\"}}"))
        .collect()
}

pub(super) fn read_back(path: &Path) -> Vec<String> {
    let out = path.with_file_name("read-back.jsonl");
    convert(path, &out, &options_for(OutputFormat::Jsonl), |_| {}).expect("convert from xlsx");
    std::fs::read_to_string(&out)
        .expect("read")
        .lines()
        .map(str::to_string)
        .collect()
}
