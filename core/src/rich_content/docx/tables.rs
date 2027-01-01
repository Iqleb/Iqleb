use super::*;

pub(super) fn parse_table(
    reader: &mut Reader<Cursor<&[u8]>>,
    part: &str,
    relationships: &RelationshipIndex,
    styles: &mut StyleIndex,
    control: &WorkControl,
    warnings: &mut Warnings,
    in_item: bool,
) -> Result<Option<SimpleTable>, SafetyError> {
    let mut list_level = None;
    let mut direction = TextDirection::LeftToRight;
    let mut header = false;
    let mut rows = Vec::new();
    let mut offsets = Vec::new();
    let mut declared = 0;
    let mut flattened = false;
    let mut deleted_rows = false;
    let mut nodes = 0u64;
    let mut buffer = Vec::new();
    loop {
        control.checkpoint()?;
        match next_event(reader, &mut buffer).map_err(xml_error)? {
            Event::Start(element) if named(element.name().as_ref(), "tr") => {
                let charged = nodes;
                let (row, properties, row_flattened) = parse_table_row(
                    reader,
                    part,
                    relationships,
                    styles,
                    control,
                    warnings,
                    &mut nodes,
                )?;
                if properties.deleted {
                    nodes = charged;
                    deleted_rows = true;
                } else {
                    charge_nodes(&mut nodes, 1)?;
                    header |= rows.is_empty() && properties.header;
                    rows.push(row);
                    offsets.push(properties.offset);
                    flattened |= row_flattened;
                }
            }
            Event::Start(element) if named(element.name().as_ref(), "tbl") => {
                warnings.unsupported(part, "nested table", DiagnosticAction::Omitted, FidelityImpact::PartialContent, "A nested table was omitted because the canonical subset only supports top-level rectangular tables.", DocxReason::NestedTable.reason())?;
                skip_element(reader, element.name().as_ref())?;
            }
            Event::Start(element) if named(element.name().as_ref(), "tblPr") => {
                let (indent, visual) = read_table_properties(reader, part)?;
                direction = if visual {
                    TextDirection::RightToLeft
                } else {
                    TextDirection::LeftToRight
                };
                list_level = indent
                    .filter(|_| in_item)
                    .and_then(|indent| styles.numbering.item_level_at(indent));
            }
            Event::Start(element) if named(element.name().as_ref(), "tblGrid") => {
                declared = count_grid_columns(reader)?;
            }
            Event::End(element) if named(element.name().as_ref(), "tbl") => break,
            Event::Eof => return Err(unclosed(part, "table")),
            Event::Start(element) if is_transparent(element.name().as_ref()) => {
                note_tracked_changes(warnings, part, element.name().as_ref())?
            }
            Event::Start(element) => {
                warn_unsupported_element(warnings, part, element.name().as_ref())?;
                skip_element(reader, element.name().as_ref())?;
            }
            Event::Empty(element) => warn_empty_element(warnings, part, element.name().as_ref())?,
            _ => {}
        }
        buffer.clear();
    }
    if rows.is_empty() && deleted_rows {
        return Ok(None);
    }
    if rows.is_empty() || rows.iter().all(|row| row.cells.is_empty()) {
        warnings.unsupported(
            part,
            "empty table",
            DiagnosticAction::Omitted,
            FidelityImpact::Minor,
            "Empty tables are omitted to maintain canonical document validity.",
            DocxReason::EmptyTable.reason(),
        )?;
        return Ok(None);
    }
    let cells = rows.iter().map(|row| row.cells.len()).max().unwrap_or(0);
    let width = rows
        .iter()
        .zip(&offsets)
        .map(|(row, (before, after))| {
            row.cells
                .len()
                .saturating_add(*before)
                .saturating_add(*after)
        })
        .max()
        .unwrap_or(0)
        .min(cells.max(declared));
    let padded = (rows.len() as u64)
        .saturating_mul(width as u64)
        .saturating_mul(2)
        .saturating_add(rows.len() as u64);
    let remaining = padded.saturating_sub(nodes);
    charge_nodes(&mut nodes, remaining)?;
    for (row, (before, after)) in rows.iter_mut().zip(offsets) {
        flattened |= before > 0 || after > 0;
        let before = before.min(width.saturating_sub(row.cells.len()));
        row.cells
            .splice(0..0, std::iter::repeat_with(empty_cell).take(before));
        if row.cells.len() < width {
            flattened = true;
            row.cells.resize_with(width, empty_cell);
        }
    }
    if flattened {
        warnings.unsupported(
            part,
            "merged or irregular table",
            DiagnosticAction::Flattened,
            FidelityImpact::PartialContent,
            "Merged or irregular table cells were flattened into a rectangular grid padded with empty cells.",
            DocxReason::TableFlattened.reason(),
        )?;
    }
    Ok(Some(SimpleTable {
        header,
        rows,
        list_level,
        direction,
    }))
}

fn read_table_properties(
    reader: &mut Reader<Cursor<&[u8]>>,
    part: &str,
) -> Result<(Option<u32>, bool), SafetyError> {
    let mut indent = None;
    let mut visual = false;
    let mut depth = 1usize;
    let mut buffer = Vec::new();
    while depth > 0 {
        match next_event(reader, &mut buffer).map_err(xml_error)? {
            Event::Start(_) => depth += 1,
            Event::End(_) => depth -= 1,
            Event::Empty(element) if named(element.name().as_ref(), "tblInd") => {
                let attributes = attributes(&element)?;
                if attributes.get("type").is_none_or(|kind| kind == "dxa") {
                    indent = attributes.get("w").and_then(|width| width.parse().ok());
                }
            }
            Event::Empty(element) if named(element.name().as_ref(), "bidiVisual") => {
                visual = attributes(&element)?
                    .get("val")
                    .is_none_or(|value| !matches!(value.as_str(), "0" | "false" | "off"));
            }
            Event::Eof => return Err(unclosed(part, "table properties")),
            _ => {}
        }
        buffer.clear();
    }
    Ok((indent, visual))
}

#[cfg(test)]
thread_local! {
    pub(super) static TABLE_STEPS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

pub(super) fn empty_cell() -> TableCell {
    TableCell {
        paragraphs: vec![Paragraph::default()],
    }
}

#[derive(Default)]
pub(super) struct RowProperties {
    deleted: bool,
    header: bool,
    offset: (usize, usize),
}

pub(super) fn parse_table_row(
    reader: &mut Reader<Cursor<&[u8]>>,
    part: &str,
    relationships: &RelationshipIndex,
    styles: &mut StyleIndex,
    control: &WorkControl,
    warnings: &mut Warnings,
    nodes: &mut u64,
) -> Result<(TableRow, RowProperties, bool), SafetyError> {
    let mut cells = Vec::new();
    let mut properties = RowProperties::default();
    let mut flattened = false;
    let mut deleted_cells = false;
    let mut buffer = Vec::new();
    loop {
        control.checkpoint()?;
        match next_event(reader, &mut buffer).map_err(xml_error)? {
            Event::Start(element) if named(element.name().as_ref(), "tc") => {
                let (cell, properties) =
                    parse_table_cell(reader, part, relationships, styles, control, warnings)?;
                if properties.deleted {
                    deleted_cells = true;
                    continue;
                }
                charge_nodes(nodes, 2 * properties.span as u64)?;
                cells.push(cell);
                #[cfg(test)]
                TABLE_STEPS.with(|steps| steps.set(steps.get() + properties.span as u64 - 1));
                cells.extend(std::iter::repeat_with(empty_cell).take(properties.span - 1));
                flattened |= properties.merged || properties.span > 1;
            }
            Event::Start(element) if named(element.name().as_ref(), "trPr") => {
                properties = parse_row_properties(reader, part, warnings)?;
                if properties.deleted {
                    skip_element(reader, "tr")?;
                    return Ok((TableRow { cells }, properties, false));
                }
            }
            Event::End(element) if named(element.name().as_ref(), "tr") => break,
            Event::Eof => return Err(unclosed(part, "table row")),
            Event::Start(element) if is_transparent(element.name().as_ref()) => {
                note_tracked_changes(warnings, part, element.name().as_ref())?
            }
            Event::Start(element) => {
                warn_unsupported_element(warnings, part, element.name().as_ref())?;
                skip_element(reader, element.name().as_ref())?;
            }
            Event::Empty(element) => warn_empty_element(warnings, part, element.name().as_ref())?,
            _ => {}
        }
        buffer.clear();
    }
    properties.deleted |= deleted_cells && cells.is_empty();
    Ok((TableRow { cells }, properties, flattened))
}

pub(super) fn parse_row_properties(
    reader: &mut Reader<Cursor<&[u8]>>,
    part: &str,
    warnings: &mut Warnings,
) -> Result<RowProperties, SafetyError> {
    let mut properties = RowProperties::default();
    let mut buffer = Vec::new();
    loop {
        match next_event(reader, &mut buffer).map_err(xml_error)? {
            Event::Empty(element) | Event::Start(element)
                if named(element.name().as_ref(), "gridBefore") =>
            {
                properties.offset.0 = attributes(&element)?
                    .get("val")
                    .and_then(|value| value.trim().parse::<usize>().ok())
                    .unwrap_or(0);
            }
            Event::Empty(element) | Event::Start(element)
                if named(element.name().as_ref(), "gridAfter") =>
            {
                properties.offset.1 = attributes(&element)?
                    .get("val")
                    .and_then(|value| value.trim().parse::<usize>().ok())
                    .unwrap_or(0);
            }
            Event::Empty(element) | Event::Start(element)
                if named(element.name().as_ref(), "tblHeader") =>
            {
                properties.header = attributes(&element)?
                    .get("val")
                    .is_none_or(|value| !matches!(value.as_str(), "0" | "false" | "off"));
            }
            Event::Empty(element) | Event::Start(element)
                if matches!(local_name(element.name().as_ref()), "ins" | "del") =>
            {
                note_tracked_changes(warnings, part, element.name().as_ref())?;
                properties.deleted |= named(element.name().as_ref(), "del");
            }
            Event::End(element) if named(element.name().as_ref(), "trPr") => break,
            Event::Eof => return Err(unclosed(part, "table row properties")),
            Event::Start(element) => skip_element(reader, element.name().as_ref())?,
            _ => {}
        }
        buffer.clear();
    }
    Ok(properties)
}

pub(super) fn count_grid_columns(reader: &mut Reader<Cursor<&[u8]>>) -> Result<usize, SafetyError> {
    let mut count = 0;
    let mut buffer = Vec::new();
    loop {
        match next_event(reader, &mut buffer).map_err(xml_error)? {
            Event::Empty(element) | Event::Start(element)
                if named(element.name().as_ref(), "gridCol") =>
            {
                count += 1;
            }
            Event::Start(element) => skip_element(reader, element.name().as_ref())?,
            Event::End(element) if named(element.name().as_ref(), "tblGrid") => break,
            Event::Eof => return Err(unclosed("word/document.xml", "table grid")),
            _ => {}
        }
        buffer.clear();
    }
    Ok(count)
}

pub(super) fn parse_table_cell(
    reader: &mut Reader<Cursor<&[u8]>>,
    part: &str,
    relationships: &RelationshipIndex,
    styles: &mut StyleIndex,
    control: &WorkControl,
    warnings: &mut Warnings,
) -> Result<(TableCell, CellProperties), SafetyError> {
    let mut paragraphs = Vec::new();
    let mut pending = None;
    let mut cap = None;
    let mut empty_paragraph = false;
    let mut properties = CellProperties::default();
    let mut buffer = Vec::new();
    loop {
        control.checkpoint()?;
        match next_event(reader, &mut buffer).map_err(xml_error)? {
            Event::Start(element) if named(element.name().as_ref(), "tcPr") => {
                properties = parse_cell_properties(reader)?;
                if properties.deleted {
                    note_tracked_changes(warnings, part, "w:del")?;
                    skip_element(reader, "tc")?;
                    paragraphs.push(Paragraph::default());
                    break;
                }
            }
            Event::Start(element) if named(element.name().as_ref(), "p") => {
                let mut parsed =
                    parse_paragraph(reader, part, relationships, styles, control, warnings)?;
                let (unjoined, capped) =
                    join_drop_cap(cap.take(), &mut parsed.paragraph, parsed.drop_cap);
                paragraphs.extend(unjoined);
                for at in &mut parsed.splits {
                    at.run += capped;
                }
                let joined = capped + join_deleted_mark(&mut pending, &mut parsed.paragraph);
                let displayed = split_display(&mut parsed);
                if !parsed.splits.is_empty() || parsed.section.is_some() {
                    warnings.unsupported(
                        part,
                        "rich table-cell content",
                        DiagnosticAction::Omitted,
                        FidelityImpact::PartialContent,
                        "Images, page breaks, and section breaks inside a table cell were omitted.",
                        DocxReason::TableCellRichContent.reason(),
                    )?;
                }
                if parsed.drop_cap && joined == 0 {
                    cap = displayed.into_iter().next();
                } else if parsed.mark_deleted {
                    pending = displayed.into_iter().next();
                } else {
                    paragraphs.extend(displayed);
                }
            }
            Event::Empty(element) if named(element.name().as_ref(), "p") => empty_paragraph = true,
            Event::Start(element) if named(element.name().as_ref(), "tbl") => {
                warnings.unsupported(part, "nested table", DiagnosticAction::Omitted, FidelityImpact::PartialContent, "A nested table was omitted because the canonical subset only supports top-level rectangular tables.", DocxReason::NestedTable.reason())?;
                skip_element(reader, element.name().as_ref())?;
            }
            Event::End(element) if named(element.name().as_ref(), "tc") => {
                paragraphs.extend(cap.take());
                styles.numbering.discard_deferred_undo();
                paragraphs.extend(pending.take());
                break;
            }
            Event::Eof => return Err(unclosed(part, "table cell")),
            Event::Start(element) if is_transparent(element.name().as_ref()) => {
                note_tracked_changes(warnings, part, element.name().as_ref())?
            }
            Event::Start(element) => {
                warn_unsupported_element(warnings, part, element.name().as_ref())?;
                skip_element(reader, element.name().as_ref())?;
            }
            Event::Empty(element) => warn_empty_element(warnings, part, element.name().as_ref())?,
            _ => {}
        }
        buffer.clear();
    }
    if paragraphs.is_empty() {
        if !empty_paragraph {
            warnings.unsupported(
                part,
                "empty table cell",
                DiagnosticAction::Normalized,
                FidelityImpact::Minor,
                "Empty table cells are normalized with a default paragraph to maintain canonical document validity.",
                DocxReason::EmptyTableCell.reason(),
            )?;
        }
        paragraphs.push(Paragraph::default());
    }
    Ok((TableCell { paragraphs }, properties))
}

pub(super) struct CellProperties {
    pub(super) span: usize,
    pub(super) merged: bool,
    pub(super) deleted: bool,
}

impl Default for CellProperties {
    fn default() -> Self {
        Self {
            span: 1,
            merged: false,
            deleted: false,
        }
    }
}

pub(super) fn parse_cell_properties(
    reader: &mut Reader<Cursor<&[u8]>>,
) -> Result<CellProperties, SafetyError> {
    let mut properties = CellProperties::default();
    let mut buffer = Vec::new();
    loop {
        match next_event(reader, &mut buffer).map_err(xml_error)? {
            Event::Empty(element) | Event::Start(element)
                if named(element.name().as_ref(), "gridSpan") =>
            {
                properties.span = attributes(&element)?
                    .get("val")
                    .and_then(|value| value.trim().parse::<usize>().ok())
                    .map_or(1, |span| span.clamp(1, MAX_GRID_SPAN));
            }
            Event::Empty(element) | Event::Start(element)
                if named(element.name().as_ref(), "vMerge")
                    || named(element.name().as_ref(), "hMerge") =>
            {
                properties.merged = true;
            }
            Event::Empty(element) | Event::Start(element)
                if named(element.name().as_ref(), "cellDel") =>
            {
                properties.deleted = true;
            }
            Event::End(element) if named(element.name().as_ref(), "tcPr") => break,
            Event::Eof => return Err(unclosed("word/document.xml", "table cell properties")),
            Event::Start(element) => skip_element(reader, element.name().as_ref())?,
            _ => {}
        }
        buffer.clear();
    }
    Ok(properties)
}
