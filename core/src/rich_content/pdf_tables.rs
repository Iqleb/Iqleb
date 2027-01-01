use std::path::Path;

use crate::cancel::ConversionCancellation;
use crate::document_security::{SafetyError, WorkControl};

use super::pdf::read_pdf_with_control;
use super::{
    Document, DocumentPage, DocumentPageContent, PageElementContent, PdfReadError, SimpleTable,
    TableCell, TextDirection,
};

pub const MAX_TABLES: usize = 256;
pub const MAX_TABLE_COLUMNS: usize = 1_024;
pub const MIN_CONFIRMING_ROWS: usize = 3;
pub const MAX_PREVIEW_TABLES: usize = 32;
pub const MAX_PREVIEW_TABLE_ROWS: usize = 10;
pub const MAX_PREVIEW_TABLE_COLUMNS: usize = 64;
pub const MAX_PREVIEW_TABLE_CELL_CHARS: usize = 256;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TableConfidence {
    High,
    Low(LowConfidence),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LowConfidence {
    RotatedPage,
    TwoRows,
}

impl LowConfidence {
    pub const fn reason(self) -> &'static str {
        match self {
            Self::RotatedPage => {
                "the page is rotated, and rotated pages are not a detection target"
            }
            Self::TwoRows => "two rows are too few to confirm that the columns are aligned",
        }
    }
}

impl TableConfidence {
    pub const fn label(self) -> &'static str {
        match self {
            Self::High => "high",
            Self::Low(_) => "low",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PdfTable {
    pub sheet: String,
    pub page: u32,
    pub direction: TextDirection,
    pub confidence: TableConfidence,
    pub ruled: bool,
    pub rows: Vec<Vec<String>>,
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
pub struct PdfTablePreview {
    pub name: String,
    pub page: u32,
    pub rows: usize,
    pub columns: usize,
    pub confidence: &'static str,
    pub first_rows: Vec<Vec<String>>,
}

pub(crate) fn preview_tables(document: &Document) -> Vec<PdfTablePreview> {
    document
        .pages
        .iter()
        .flat_map(|page| {
            let elements = match &page.content {
                DocumentPageContent::Semantic(elements) => elements.as_slice(),
                DocumentPageContent::ImageFallback(_) => &[],
            };
            elements
                .iter()
                .filter_map(|element| match &element.content {
                    PageElementContent::Table(table) => Some(table),
                    _ => None,
                })
                .enumerate()
                .map(move |(index, table)| table_preview(page, index + 1, table))
        })
        .take(MAX_PREVIEW_TABLES)
        .collect()
}

fn table_preview(page: &DocumentPage, order: usize, table: &SimpleTable) -> PdfTablePreview {
    let reversed = reverses(table, mirrors(table));
    PdfTablePreview {
        name: sheet_name(page, order),
        page: page.number,
        rows: table.rows.len(),
        columns: table
            .rows
            .iter()
            .map(|row| row.cells.len())
            .max()
            .unwrap_or(0),
        confidence: confidence(page, table.rows.len()).label(),
        first_rows: table
            .rows
            .iter()
            .take(MAX_PREVIEW_TABLE_ROWS)
            .map(|row| {
                let cells: Box<dyn Iterator<Item = &TableCell>> = if reversed {
                    Box::new(row.cells.iter().rev())
                } else {
                    Box::new(row.cells.iter())
                };
                cells
                    .take(MAX_PREVIEW_TABLE_COLUMNS)
                    .map(|cell| {
                        cell.paragraphs
                            .iter()
                            .flat_map(|paragraph| &paragraph.runs)
                            .flat_map(|run| run.text.chars())
                            .take(MAX_PREVIEW_TABLE_CELL_CHARS)
                            .collect()
                    })
                    .collect()
            })
            .collect(),
    }
}

fn sheet_name(page: &DocumentPage, order: usize) -> String {
    format!("p{}-t{order}", page.number)
}

fn mirrors(table: &SimpleTable) -> bool {
    let mut rtl_cells = 0;
    let mut lettered_cells = 0;
    for cell in table.rows.iter().flat_map(|row| &row.cells) {
        let mut lettered = false;
        for paragraph in &cell.paragraphs {
            lettered = lettered
                || paragraph
                    .runs
                    .iter()
                    .any(|run| run.text.chars().any(char::is_alphabetic));
            if lettered {
                lettered_cells += 1;
                rtl_cells += usize::from(paragraph.style.direction == TextDirection::RightToLeft);
            }
        }
    }
    rtl_cells * 2 > lettered_cells
}

fn reverses(table: &SimpleTable, mirrored: bool) -> bool {
    mirrored && table.direction == TextDirection::LeftToRight
}

fn confidence(page: &DocumentPage, rows: usize) -> TableConfidence {
    if page.rotation_degrees != 0 {
        TableConfidence::Low(LowConfidence::RotatedPage)
    } else if rows < MIN_CONFIRMING_ROWS {
        TableConfidence::Low(LowConfidence::TwoRows)
    } else {
        TableConfidence::High
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PdfTables {
    pub input_bytes: u64,
    pub pages: usize,
    pub tables: Vec<PdfTable>,
}

#[derive(Debug, thiserror::Error)]
pub enum PdfTablesError {
    #[error(transparent)]
    Pdf(#[from] PdfReadError),
    #[error("PDF table extraction was refused ({code} at {stage}): {message}")]
    Refused {
        code: &'static str,
        stage: &'static str,
        message: String,
    },
}

impl PdfTablesError {
    fn safety(error: SafetyError) -> Self {
        Self::Refused {
            code: error.code().as_str(),
            stage: error.stage(),
            message: error.detail().to_owned(),
        }
    }

    fn limit(what: &str, found: usize, ceiling: usize) -> Self {
        Self::Refused {
            code: "limit-exceeded",
            stage: "pdf-tables",
            message: format!("{what} ({found}) is over the {ceiling} this conversion writes"),
        }
    }
}

pub(crate) fn extract_pdf_tables(
    input: &Path,
    cancellation: &ConversionCancellation,
) -> Result<PdfTables, PdfTablesError> {
    let control = WorkControl::with_default_deadline(cancellation.token().clone());
    control.checkpoint().map_err(PdfTablesError::safety)?;
    let imported = read_pdf_with_control(input, &control, &mut |_| Ok(()))?;
    let tables = collect_tables(&imported.document, &imported.ruled_table_pages, &control)?;
    if tables.is_empty() {
        return Err(no_table(&imported.document));
    }
    Ok(PdfTables {
        input_bytes: imported.input_bytes,
        pages: imported.pages,
        tables,
    })
}

fn collect_tables(
    document: &Document,
    ruled_pages: &[u32],
    control: &WorkControl,
) -> Result<Vec<PdfTable>, PdfTablesError> {
    let mut tables = Vec::new();
    for page in &document.pages {
        control.checkpoint().map_err(PdfTablesError::safety)?;
        let DocumentPageContent::Semantic(elements) = &page.content else {
            continue;
        };
        let mut order = 0;
        for element in elements {
            if let PageElementContent::Table(table) = &element.content {
                order += 1;
                if tables.len() == MAX_TABLES {
                    return Err(PdfTablesError::limit(
                        "the number of detected tables",
                        tables.len() + 1,
                        MAX_TABLES,
                    ));
                }
                tables.push(page_table(
                    page,
                    order,
                    table,
                    ruled_pages.contains(&page.number),
                )?);
            }
        }
    }
    Ok(tables)
}

fn page_table(
    page: &DocumentPage,
    order: usize,
    table: &SimpleTable,
    ruled: bool,
) -> Result<PdfTable, PdfTablesError> {
    let sheet = sheet_name(page, order);
    let mut rows = Vec::new();
    for row in &table.rows {
        if row.cells.len() > MAX_TABLE_COLUMNS {
            return Err(PdfTablesError::limit(
                &format!("the columns of table {sheet}"),
                row.cells.len(),
                MAX_TABLE_COLUMNS,
            ));
        }
        rows.push(
            row.cells
                .iter()
                .map(|cell| {
                    cell.paragraphs
                        .iter()
                        .flat_map(|paragraph| &paragraph.runs)
                        .map(|run| run.text.as_str())
                        .collect::<String>()
                })
                .collect::<Vec<_>>(),
        );
    }
    let mirrored = mirrors(table);
    if reverses(table, mirrored) {
        rows.iter_mut().for_each(|row| row.reverse());
    }
    let direction = if mirrored {
        TextDirection::RightToLeft
    } else {
        TextDirection::LeftToRight
    };
    Ok(PdfTable {
        sheet,
        page: page.number,
        direction,
        confidence: confidence(page, rows.len()),
        ruled,
        rows,
    })
}

fn no_table(document: &Document) -> PdfTablesError {
    let (mut pictures, mut text, mut empty) = (0, 0, 0);
    for page in &document.pages {
        match &page.content {
            DocumentPageContent::ImageFallback(_) => pictures += 1,
            DocumentPageContent::Semantic(elements) if elements.is_empty() => empty += 1,
            DocumentPageContent::Semantic(elements) => {
                if elements
                    .iter()
                    .any(|element| matches!(element.content, PageElementContent::Paragraph(_)))
                {
                    text += 1;
                } else {
                    pictures += 1;
                }
            }
        }
    }
    PdfTablesError::Refused {
        code: "no-table-detected",
        stage: "pdf-tables",
        message: format!(
            "no table was detected in {} page(s): {text} hold text that is not one rectangular grid of aligned cells, {pictures} hold only a picture (a scanned page has no text layer, and no text is recognised from pictures), and {empty} hold nothing. A table is detected from text aligned in one rectangular grid or from a grid of ruling lines",
            document.pages.len()
        ),
    }
}

#[cfg(test)]
mod tests;
