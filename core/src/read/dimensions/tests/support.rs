use crate::read::dimensions::ods::{scan, OdsScanError, OdsSheetExtent, OdsSheetScan};
use crate::read::dimensions::ods_text::{OdsSheetText, OdsTextScan};

pub(super) fn ods_sheets(xml: &[u8]) -> Result<Vec<OdsSheetExtent>, OdsScanError> {
    let mut sheets = OdsSheetScan::default();
    scan(xml, |event, attributes| sheets.event(event, attributes))?;
    sheets.finish()
}

pub(super) fn ods_text_bytes(xml: &[u8]) -> Result<Vec<OdsSheetText>, OdsScanError> {
    let mut texts = OdsTextScan::default();
    scan(xml, |event, attributes| texts.event(event, attributes))?;
    Ok(texts.sheets)
}

pub(super) fn ods_rows(rows: &[(u64, bool)]) -> String {
    rows.iter()
        .map(|(repeat, filled)| {
            let cell = if *filled {
                r#"<table:table-cell office:value-type="float" office:value="1"/>"#
            } else {
                "<table:table-cell/>"
            };
            format!(
                r#"<table:table-row table:number-rows-repeated="{repeat}">{cell}</table:table-row>"#
            )
        })
        .collect()
}

pub(super) fn ods_table_extent(body: &str) -> (u64, u64) {
    let xml = format!("<table:table table:name=\"sheet\">{body}</table:table>");
    ods_sheets(xml.as_bytes())
        .unwrap()
        .into_iter()
        .next()
        .unwrap()
        .1
}

pub(super) fn ods_row_columns(row: &str) -> u64 {
    ods_table_extent(&format!("<table:table-row>{row}</table:table-row>")).1
}
