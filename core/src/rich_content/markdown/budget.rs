use super::*;

type Exceeded = (&'static str, usize);

const NODES: Exceeded = ("model node count", MAX_EVENTS);
const TEXT: Exceeded = ("model text bytes", MAX_MODEL_TEXT_BYTES);

pub(super) fn validate_write_budget(document: &Document) -> Result<(), MarkdownWriteError> {
    if document.diagnostics.len() > MAX_DIAGNOSTICS {
        return Err(MarkdownWriteError::LimitExceeded {
            resource: "diagnostic count",
            limit: MAX_DIAGNOSTICS,
        });
    }
    check_model_budget(document)
        .map_err(|(resource, limit)| MarkdownWriteError::LimitExceeded { resource, limit })
}

pub(super) fn validate_import_budget(document: &Document) -> Result<(), MarkdownReadError> {
    check_model_budget(document)
        .map_err(|(resource, limit)| MarkdownReadError::LimitExceeded { resource, limit })
}

fn check_model_budget(document: &Document) -> Result<(), Exceeded> {
    let mut nodes = document.sections.len();
    let mut text_bytes = 0usize;
    for section in &document.sections {
        add_budget(&mut nodes, section.blocks.len(), NODES)?;
        for block in &section.blocks {
            match block {
                DocumentBlock::Paragraph(paragraph) => {
                    count_paragraph_budget(paragraph, &mut nodes, &mut text_bytes)?;
                }
                DocumentBlock::Table(table) => {
                    add_budget(&mut nodes, table.rows.len(), NODES)?;
                    for row in &table.rows {
                        add_budget(&mut nodes, row.cells.len(), NODES)?;
                        for cell in &row.cells {
                            add_budget(&mut nodes, cell.paragraphs.len(), NODES)?;
                            for paragraph in &cell.paragraphs {
                                count_paragraph_budget(paragraph, &mut nodes, &mut text_bytes)?;
                            }
                        }
                    }
                }
                DocumentBlock::Image(_) | DocumentBlock::PageBreak => {}
            }
        }
    }
    Ok(())
}

fn count_paragraph_budget(
    paragraph: &Paragraph,
    nodes: &mut usize,
    text_bytes: &mut usize,
) -> Result<(), Exceeded> {
    add_budget(nodes, paragraph.runs.len(), NODES)?;
    for run in &paragraph.runs {
        add_budget(text_bytes, run.text.len(), TEXT)?;
        if let Some(link) = &run.link {
            add_budget(text_bytes, link.target.len(), TEXT)?;
            if let Some(title) = &link.title {
                add_budget(text_bytes, title.len(), TEXT)?;
            }
        }
    }
    Ok(())
}

fn add_budget(total: &mut usize, amount: usize, budget: Exceeded) -> Result<(), Exceeded> {
    *total = total.checked_add(amount).ok_or(budget)?;
    if *total > budget.1 {
        return Err(budget);
    }
    Ok(())
}
