use arrow::array::{Array, StringArray};
use std::io::{Seek, Write};
use std::path::Path;
use zip::CompressionMethod;
use zip::ZipWriter;

use super::{
    check_cell_length, check_column_count, content_ceiling, manifest_part, meta_part, push_nulls,
    push_paragraph, styles_part, Input, Package, CHUNK_BYTES, EMPTY_TEXT_CELL, MIMETYPE,
    NAMESPACES,
};
use crate::write::first_failure::FirstFailure;
use crate::write::xlsx_sheets::TextSheet;
use crate::write::Destination;
use crate::IqlebError;

pub(crate) fn write_text_sheets(
    sheets: &[TextSheet],
    input: &Path,
    dest: Destination<'_>,
) -> Result<(), IqlebError> {
    for sheet in sheets {
        check_column_count(sheet.batch.num_columns(), dest.display)?;
    }
    let file = crate::claim::create_staged(dest.path)
        .map_err(|e| IqlebError::write_error(dest.display, e))?;
    let mut sink = FirstFailure::uncancellable(file);
    let written = write_package(sheets, input, dest, &mut sink);
    match sink.take_failure() {
        Some(failure) => Err(IqlebError::write_foreign(dest.display, failure)),
        None => written,
    }
}

fn write_package<W: Write + Seek>(
    sheets: &[TextSheet],
    input: &Path,
    dest: Destination<'_>,
    sink: W,
) -> Result<(), IqlebError> {
    let input = Input {
        path: input,
        line_of_row: &|_| None,
    };
    let mut package = Package {
        zip: ZipWriter::new(sink),
        written: 0,
        ceiling: content_ceiling(),
        dest: dest.display,
    };
    package.start("mimetype", CompressionMethod::Stored)?;
    package.raw(MIMETYPE)?;
    package.start("content.xml", CompressionMethod::Deflated)?;
    let mut chunk = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?><office:document-content {NAMESPACES} office:version=\"1.3\"><office:body><office:spreadsheet>"
    );
    for sheet in sheets {
        let columns = sheet.batch.num_columns();
        chunk.push_str(&format!("<table:table table:name=\"{}\">", sheet.name));
        if columns > 0 {
            chunk.push_str(&format!(
                "<table:table-column table:number-columns-repeated=\"{columns}\"/>"
            ));
        }
        for row in 0..sheet.batch.num_rows() {
            chunk.push_str("<table:table-row>");
            let mut nulls = 0usize;
            for column in 0..columns {
                let cells = sheet
                    .batch
                    .column(column)
                    .as_any()
                    .downcast_ref::<StringArray>()
                    .expect("table columns are text");
                if cells.is_null(row) || cells.value(row).is_empty() {
                    nulls += 1;
                    continue;
                }
                let value = cells.value(row);
                let name = sheet.batch.schema().field(column).name().clone();
                check_cell_length(input, dest.display, &name, column, row, value)?;
                push_nulls(&mut chunk, &mut nulls);
                chunk.push_str("<table:table-cell office:value-type=\"string\">");
                push_paragraph(&mut chunk, value, dest.display, &name)?;
                chunk.push_str("</table:table-cell>");
            }
            if nulls > 0 && nulls == columns {
                chunk.push_str(EMPTY_TEXT_CELL);
                nulls -= 1;
            }
            push_nulls(&mut chunk, &mut nulls);
            chunk.push_str("</table:table-row>");
            if chunk.len() >= CHUNK_BYTES {
                package.put(&chunk)?;
                chunk.clear();
            }
        }
        chunk.push_str("</table:table>");
    }
    chunk.push_str("</office:spreadsheet></office:body></office:document-content>");
    package.put(&chunk)?;
    package.part("styles.xml", &styles_part())?;
    package.part("meta.xml", &meta_part())?;
    package.part("META-INF/manifest.xml", &manifest_part())?;
    package
        .zip
        .finish()
        .map_err(|e| IqlebError::write_foreign(dest.display, e))?;
    Ok(())
}

#[cfg(test)]
mod tests;
