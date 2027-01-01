use std::io::BufRead;
use std::path::Path;

use calamine::Data;
use quick_xml::events::{BytesStart, Event};
use quick_xml::Reader;

use super::super::super::dimensions::{column_to_number, MAX_EXCEL_COLUMNS};
use super::super::shared_strings::SharedStringReader;
use super::super::styles::{decode_and_unescape_attribute, Classification};
use super::cell::{build_data, read_cell_value};
use super::errors::{parse_error, truncated_error};
use super::load::RowLoad;
use super::walk::{parse_row_number, record_formula, FormulaCounts, RowBound};
use super::window::{read_event, CellWindow};
use crate::convert::admission::too_large;
use crate::{Detail, IqlebError};

#[allow(clippy::too_many_arguments)]
pub(super) fn read_row_cells<R: BufRead>(
    xml: &mut Reader<CellWindow<R>>,
    buf: &mut Vec<u8>,
    row_number: Option<u32>,
    styles: &[Classification],
    shared: &mut SharedStringReader,
    is_1904: bool,
    bound: RowBound,
    formulas: &mut Vec<FormulaCounts>,
) -> Result<(Vec<Data>, bool), IqlebError> {
    let mut cells: Vec<Data> = Vec::new();
    let mut text_bytes = 0usize;
    let mut row_load = RowLoad::default();
    let mut has_content = false;
    let mut next_col: usize = 0;
    let mut occupied = [0_u64; MAX_EXCEL_COLUMNS as usize / 64];
    loop {
        buf.clear();
        xml.get_mut().restart();
        match read_event(xml, buf)? {
            Event::Empty(e) if e.local_name().as_ref() == "c" => {
                let col = cell_attributes(&e, next_col, row_number)?.column;
                place(&mut cells, &mut occupied, col, Data::Empty)?;
                next_col = col + 1;
            }
            Event::Start(e) if e.local_name().as_ref() == "c" => {
                let CellAttributes {
                    column: col,
                    cell_type,
                    style_index,
                } = cell_attributes(&e, next_col, row_number)?;
                let (v_text, inline_text, has_formula, empty_string_formula) =
                    read_cell_value(xml, buf)?;
                has_content |= v_text.is_some() || inline_text.is_some() || has_formula;
                if has_formula && !empty_string_formula {
                    let unresolved = cell_type != Some("str")
                        && v_text.as_deref().is_none_or(|v| v.trim().is_empty());
                    record_formula(formulas, col, unresolved);
                }
                let value = build_data(
                    cell_type,
                    v_text,
                    inline_text,
                    style_index,
                    styles,
                    shared,
                    is_1904,
                )
                .map_err(|error| match (cell_type, error) {
                    (Some("s"), IqlebError::ReadFailed { path, detail }) => {
                        IqlebError::ReadFailed {
                            path,
                            detail: Detail::foreign(format!(
                                "{detail} (sheet '{}', cell {}{})",
                                bound.sheet,
                                column_letters(col),
                                row_number.unwrap_or_default()
                            )),
                        }
                    }
                    (
                        Some("s"),
                        IqlebError::DecompressionBomb {
                            path,
                            expanded,
                            limit,
                        },
                    ) => IqlebError::DecompressionBomb {
                        path,
                        expanded: format!("{expanded} in sheet '{}'", bound.sheet),
                        limit,
                    },
                    (_, error) => error,
                })?;
                row_load.cells += u64::from(!matches!(value, Data::Empty));
                row_load.formulas += u64::from(has_formula);
                if let Data::String(text) | Data::DateTimeIso(text) = &value {
                    row_load.strings += 1;
                    row_load.text += text.len() as u64;
                    text_bytes += text.len();
                    if text_bytes > bound.text_bytes {
                        return Err(too_large(
                            Path::new(""),
                            &format!(
                                "sheet '{}' row {}",
                                bound.sheet,
                                row_number.unwrap_or_default()
                            ),
                            text_bytes,
                            bound.text_bytes,
                        ));
                    }
                }
                place(&mut cells, &mut occupied, col, value)?;
                next_col = col + 1;
            }
            Event::End(e) if e.local_name().as_ref() == "row" => {
                if let Some(load) = bound.load {
                    load.charge_row(bound.sheet, row_number.unwrap_or_default(), row_load)?;
                }
                break;
            }
            Event::Eof => return Err(truncated_error()),
            _ => {}
        }
    }
    Ok((cells, has_content))
}

pub(super) fn column_letters(column: usize) -> String {
    let mut letters = Vec::new();
    let mut n = column + 1;
    while n > 0 {
        letters.push(b'A' + ((n - 1) % 26) as u8);
        n = (n - 1) / 26;
    }
    letters.reverse();
    String::from_utf8_lossy(&letters).into_owned()
}

const KNOWN_CELL_TYPES: [&str; 6] = ["s", "inlineStr", "str", "b", "d", "e"];

struct CellAttributes {
    column: usize,
    cell_type: Option<&'static str>,
    style_index: Option<u32>,
}

fn cell_attributes(
    tag: &BytesStart,
    next_col: usize,
    row_number: Option<u32>,
) -> Result<CellAttributes, IqlebError> {
    let row_number = row_number.ok_or_else(|| parse_error("row coordinate containing cells"))?;
    let mut reference = None;
    let mut cell_type = None;
    let mut style_index = None;
    for attribute in tag.attributes() {
        let attribute = attribute.map_err(|_| parse_error("coordinate attributes"))?;
        match attribute.key.as_ref() {
            "r" => {
                reference = Some(
                    decode_and_unescape_attribute(attribute.value)
                        .ok_or_else(|| parse_error("coordinate attribute"))?,
                );
            }
            "t" => {
                cell_type = decode_and_unescape_attribute(attribute.value)
                    .and_then(|v| KNOWN_CELL_TYPES.into_iter().find(|known| *known == v));
            }
            "s" => {
                style_index = decode_and_unescape_attribute(attribute.value)
                    .and_then(|v| v.parse::<u32>().ok());
            }
            _ => {}
        }
    }
    let Some(reference) = reference else {
        let column = (next_col < MAX_EXCEL_COLUMNS as usize)
            .then_some(next_col)
            .ok_or_else(|| parse_error("cell coordinate past column XFD"))?;
        return Ok(CellAttributes {
            column,
            cell_type,
            style_index,
        });
    };
    let letters = reference
        .bytes()
        .take_while(|b| b.is_ascii_alphabetic())
        .count();
    let (column, row) = reference.split_at(letters);
    match (column_to_number(column), parse_row_number(row)) {
        (Some(column), Some(row)) if column <= MAX_EXCEL_COLUMNS && row == row_number => {
            Ok(CellAttributes {
                column: (column - 1) as usize,
                cell_type,
                style_index,
            })
        }
        _ => Err(parse_error("cell coordinate")),
    }
}

pub(super) fn place(
    cells: &mut Vec<Data>,
    occupied: &mut [u64],
    col: usize,
    value: Data,
) -> Result<(), IqlebError> {
    let mask = 1_u64 << (col % 64);
    if occupied[col / 64] & mask != 0 {
        return Err(parse_error("duplicate cell coordinate"));
    }
    occupied[col / 64] |= mask;
    if cells.len() <= col {
        cells.resize_with((col + 1).min(MAX_EXCEL_COLUMNS as usize), || Data::Empty);
    }
    cells[col] = value;
    Ok(())
}
