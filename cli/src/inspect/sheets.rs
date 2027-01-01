use super::*;
use crate::fanout::selector_extensions;

pub(super) fn run_list_sheets(input: &Path, json: bool) -> Result<(), String> {
    let format = InputFormat::from_path(input).map_err(|error| error.to_string())?;
    if !format.has_sheets() {
        return Err(format!(
            "'{}' is {} — '--list-sheets' only applies to spreadsheet workbooks ({}) and SQLite databases ({}, as '--list-tables') and iCalendar files ({}, as '--list-tables') and SAS transport files ({}, as '--list-tables') and XML files ({}, as '--list-tables') and GPX and GeoPackage files ({}, as '--list-tables') and mailboxes ({}, as '--list-tables').",
            input.display(),
            format,
            selector_extensions(InputFormat::is_workbook),
            selector_extensions(|format| format == InputFormat::Sqlite),
            selector_extensions(|format| format == InputFormat::Icalendar),
            selector_extensions(|format| format == InputFormat::Xpt),
            selector_extensions(|format| format == InputFormat::Xml),
            selector_extensions(|format| matches!(format, InputFormat::Gpx | InputFormat::Geopackage)),
            selector_extensions(|format| format == InputFormat::Mbox),
        ));
    }
    let sheets = iqleb_core::sheets(input).map_err(|error| error.to_string())?;
    let workbook = format.is_workbook();
    let entries: Vec<SheetEntry> = sheets
        .iter()
        .enumerate()
        .map(|(index, sheet)| SheetEntry {
            index,
            name: sheet.name.clone(),
            kind: workbook.then_some(sheet.kind.label()),
            hidden: sheet.hidden,
        })
        .collect();

    if json {
        let tables = (!workbook).then(|| entries.clone());
        let listing = SheetListing {
            schema_version: 1,
            version: 1,
            format,
            count: entries.len(),
            sheets: entries,
            tables,
            sheet_names: sheets
                .into_iter()
                .filter(|sheet| sheet.kind.holds_cells())
                .map(|sheet| sheet.name)
                .collect(),
        };
        let rendered = serde_json::to_string_pretty(&listing)
            .map_err(|error| format!("could not serialize sheets listing: {error}"))?;
        out(format_args!("{rendered}"));
        return Ok(());
    }

    let unit = sheet_word(format);
    out(format_args!("format:  {format}"));
    if entries.is_empty() {
        out(format_args!("{unit}:   (none)"));
        return Ok(());
    }
    out(format_args!("{unit} ({}):", entries.len()));
    let headers = if workbook {
        &["index", "name", "kind"][..]
    } else {
        &["index", "name"][..]
    };
    let rows: Vec<Vec<String>> = entries
        .iter()
        .map(|entry| {
            [entry.index.to_string(), display_cell(&entry.name)]
                .into_iter()
                .chain(entry.kind.map(|kind| {
                    if entry.hidden {
                        format!("{kind} (hidden)")
                    } else {
                        kind.to_string()
                    }
                }))
                .collect()
        })
        .collect();
    let widths: Vec<usize> = (0..headers.len())
        .map(|col| {
            rows.iter()
                .map(|row| display_width(&row[col]))
                .chain(std::iter::once(display_width(headers[col])))
                .max()
                .unwrap_or(0)
        })
        .collect();
    let line = |cells: &[String]| {
        let mut line = String::new();
        for (index, cell) in cells.iter().enumerate() {
            if index > 0 {
                line.push_str("  ");
            }
            line.push_str(&pad(cell, widths[index], false));
        }
        line.trim_end().to_string()
    };
    let header: Vec<String> = headers.iter().map(|header| header.to_string()).collect();
    let rule: Vec<String> = (0..headers.len())
        .map(|col| "-".repeat(widths[col]))
        .collect();
    out(format_args!("  {}", line(&header)));
    out(format_args!("  {}", line(&rule)));
    for row in &rows {
        out(format_args!("  {}", line(row)));
    }
    Ok(())
}
