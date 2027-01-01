use super::{DocumentBlock, Paragraph, TableCell};
use crate::document_security::SafetyError;

pub(super) const MAX_COPIED_TABLE_BYTES: u64 = 256 * 1024 * 1024;

#[cfg(test)]
thread_local! {
    pub(super) static COPIED: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

#[derive(Default)]
pub(super) struct TableCopies {
    bytes: u64,
}

impl TableCopies {
    pub(super) fn charge(
        &mut self,
        stage: &'static str,
        bytes: u64,
        copies: usize,
    ) -> Result<(), SafetyError> {
        let total = self
            .bytes
            .saturating_add(bytes.saturating_mul(copies as u64));
        if total > MAX_COPIED_TABLE_BYTES {
            return Err(SafetyError::limit(
                stage,
                "table cell bytes",
                total,
                MAX_COPIED_TABLE_BYTES,
            ));
        }
        self.bytes = total;
        #[cfg(test)]
        COPIED.with(|copied| copied.set(total));
        Ok(())
    }
}

pub(super) fn block_bytes(block: &DocumentBlock) -> u64 {
    let held = match block {
        DocumentBlock::Paragraph(paragraph) => paragraph_bytes(paragraph),
        DocumentBlock::Table(table) => table
            .rows
            .iter()
            .flat_map(|row| &row.cells)
            .map(cell_bytes)
            .sum(),
        DocumentBlock::Image(image) => [&image.alt_text, &image.description]
            .into_iter()
            .flatten()
            .map(|text| text.len() as u64)
            .sum(),
        DocumentBlock::PageBreak => 0,
    };
    size_of::<DocumentBlock>() as u64 + held
}

pub(super) fn cell_bytes(cell: &TableCell) -> u64 {
    size_of::<TableCell>() as u64 + cell.paragraphs.iter().map(paragraph_bytes).sum::<u64>()
}

fn paragraph_bytes(paragraph: &Paragraph) -> u64 {
    let runs = paragraph.runs.iter().map(|run| {
        let link = run
            .link
            .iter()
            .flat_map(|link| [Some(&link.target), link.title.as_ref()]);
        let image = run
            .image
            .iter()
            .flat_map(|image| [image.alt_text.as_ref(), image.description.as_ref()]);
        let texts = [
            Some(&run.text),
            run.style.name.as_ref(),
            run.style.font_family.as_ref(),
        ]
        .into_iter()
        .chain(link)
        .chain(image)
        .flatten()
        .map(String::len)
        .sum::<usize>();
        size_of_val(run) + texts
    });
    let own = size_of::<Paragraph>()
        + paragraph.style.name.as_ref().map_or(0, String::len)
        + paragraph.list.as_ref().map_or(0, |list| list.marker.len());
    (own + runs.sum::<usize>()) as u64
}

#[cfg(test)]
mod tests;
