use super::*;

pub fn summarize_document(document: &Document) -> DocxInspection {
    summarize_with_roles(document, &[])
}

pub(crate) fn summarize_with_roles(document: &Document, roles: &[PreviewRole]) -> DocxInspection {
    let (preview_blocks, preview_truncated) = document_preview_cut(document, roles);
    let mut inspection = DocxInspection {
        sections: document.sections.len(),
        diagnostics: document.diagnostics.clone(),
        preview_blocks,
        preview_truncated,
        paragraphs: 0,
        runs: 0,
        headings: 0,
        tables: 0,
        images: 0,
        hyperlinks: 0,
        header_paragraphs: 0,
        footer_paragraphs: 0,
        characters: 0,
        text_preview: String::new(),
    };
    let mut seen = BTreeSet::new();
    for section in &document.sections {
        inspect_blocks(&section.blocks, &mut inspection);
        inspect_header_footer_set(
            &section.headers,
            &document.header_footers,
            true,
            &mut seen,
            &mut inspection,
        );
        inspect_header_footer_set(
            &section.footers,
            &document.header_footers,
            false,
            &mut seen,
            &mut inspection,
        );
    }
    inspection
}

pub(super) fn inspect_header_footer_set(
    references: &HeaderFooterSet,
    catalog: &BTreeMap<HeaderFooterId, HeaderFooter>,
    header: bool,
    seen: &mut BTreeSet<(bool, HeaderFooterId)>,
    inspection: &mut DocxInspection,
) {
    for id in [
        &references.default,
        &references.first_page,
        &references.even_page,
    ]
    .into_iter()
    .flatten()
    {
        let Some(content) = catalog.get(id) else {
            continue;
        };
        if !seen.insert((header, id.clone())) {
            continue;
        }
        if header {
            inspection.header_paragraphs += content.paragraphs.len();
        } else {
            inspection.footer_paragraphs += content.paragraphs.len();
        }
        inspect_paragraphs(&content.paragraphs, inspection);
    }
}

pub(super) fn inspect_blocks(blocks: &[DocumentBlock], inspection: &mut DocxInspection) {
    for block in blocks {
        match block {
            DocumentBlock::Paragraph(paragraph) => {
                inspect_paragraphs(std::slice::from_ref(paragraph), inspection)
            }
            DocumentBlock::Table(table) => {
                inspection.tables += 1;
                for row in &table.rows {
                    for cell in &row.cells {
                        inspect_paragraphs(&cell.paragraphs, inspection);
                    }
                }
            }
            DocumentBlock::Image(_) => inspection.images += 1,
            DocumentBlock::PageBreak => {}
        }
    }
}

pub(super) fn inspect_paragraphs(paragraphs: &[Paragraph], inspection: &mut DocxInspection) {
    for paragraph in paragraphs {
        inspection.paragraphs += 1;
        inspection.headings += usize::from(paragraph.style.heading.is_some());
        let mut separated = false;
        let mut previous_link = None;
        for run in &paragraph.runs {
            if run.image.is_some() {
                inspection.images += 1;
                continue;
            }
            inspection.runs += 1;
            inspection.hyperlinks +=
                usize::from(run.link.is_some() && run.link.as_ref() != previous_link);
            previous_link = run.link.as_ref();
            inspection.characters += run.text.chars().count();
            if inspection.text_preview.chars().count() < MAX_PREVIEW_CHARS {
                if !separated && !run.text.is_empty() {
                    separated = true;
                    if !inspection.text_preview.is_empty() {
                        inspection.text_preview.push(' ');
                    }
                }
                let remaining = MAX_PREVIEW_CHARS - inspection.text_preview.chars().count();
                inspection
                    .text_preview
                    .extend(run.text.chars().take(remaining));
            }
        }
    }
}
