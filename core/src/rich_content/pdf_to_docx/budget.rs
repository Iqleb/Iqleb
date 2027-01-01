use super::*;

pub(super) struct ReflowBudget {
    pub(super) blocks: usize,
    pub(super) max_blocks: usize,
    pub(super) cells: usize,
    text_bytes: usize,
    pub(super) estimated_xml_bytes: usize,
    pub(super) xml_events: usize,
    pub(super) max_xml_events: usize,
    after_table: bool,
}

impl ReflowBudget {
    pub(super) fn new(document: &Document) -> Result<Self, PdfToDocxError> {
        let media_bytes = document.media.values().try_fold(0usize, |total, media| {
            total
                .checked_add(media.bytes.len())
                .ok_or_else(|| limit("embedded media bytes", usize::MAX, 64 * MIB))
        })?;
        if media_bytes > 64 * MIB {
            return Err(limit("embedded media bytes", media_bytes, 64 * MIB));
        }
        let relationships = document_relationship_count(document);
        let max_relationships =
            usize::try_from(ProcessingLimits::default().xml.max_relationships_per_part)
                .unwrap_or(usize::MAX);
        if relationships > max_relationships {
            return Err(limit(
                "reflowed document relationships",
                relationships,
                max_relationships,
            ));
        }
        Ok(Self {
            blocks: 0,
            max_blocks: MAX_REFLOWED_BLOCKS,
            cells: 0,
            text_bytes: 0,
            estimated_xml_bytes: 256,
            xml_events: ONE_SECTION_DOCUMENT_XML_EVENTS,
            max_xml_events: usize::try_from(ProcessingLimits::default().xml.max_events)
                .unwrap_or(usize::MAX),
            after_table: false,
        })
    }

    pub(super) fn page(
        &mut self,
        page: &DocumentPage,
        after_page: bool,
    ) -> Result<(), PdfToDocxError> {
        if after_page {
            self.page_break()?;
        }
        match &page.content {
            DocumentPageContent::Semantic(elements) => {
                let mut ordered = elements.iter().collect::<Vec<_>>();
                ordered.sort_by_key(|element| element.reading_order);
                for element in ordered {
                    match &element.content {
                        super::PageElementContent::Paragraph(paragraph) => {
                            self.paragraph(paragraph)?
                        }
                        super::PageElementContent::Table(table) => self.table(table)?,
                        super::PageElementContent::Image(_) => self.image()?,
                    }
                }
                Ok(())
            }
            DocumentPageContent::ImageFallback(_) => {
                match fallback_label(page.number) {
                    DocumentBlock::Paragraph(paragraph) => self.paragraph(&paragraph)?,
                    _ => unreachable!("fallback label is a paragraph"),
                }
                self.image()
            }
        }
    }

    pub(super) fn paragraph(&mut self, paragraph: &Paragraph) -> Result<(), PdfToDocxError> {
        self.after_table = false;
        self.block(192)?;
        for run in &paragraph.runs {
            self.text(&run.text)?;
        }
        self.events(paragraph_xml_events(paragraph))
    }

    pub(super) fn table(&mut self, table: &super::SimpleTable) -> Result<(), PdfToDocxError> {
        self.block(256)?;
        if self.after_table {
            self.events(1)?;
        }
        self.events(table_xml_events_outside_paragraphs(table))?;
        for row in &table.rows {
            self.xml(96)?;
            for cell in &row.cells {
                add(
                    &mut self.cells,
                    1,
                    "reflowed table cells",
                    MAX_REFLOWED_TABLE_CELLS,
                )?;
                self.xml(128)?;
                for paragraph in &cell.paragraphs {
                    self.paragraph(paragraph)?;
                }
            }
        }
        self.after_table = true;
        Ok(())
    }

    pub(super) fn image(&mut self) -> Result<(), PdfToDocxError> {
        self.after_table = false;
        self.block(768)?;
        self.events(IMAGE_XML_EVENTS)
    }

    pub(super) fn page_break(&mut self) -> Result<(), PdfToDocxError> {
        self.after_table = false;
        self.block(64)?;
        self.events(PAGE_BREAK_XML_EVENTS)
    }

    fn events(&mut self, events: usize) -> Result<(), PdfToDocxError> {
        add(
            &mut self.xml_events,
            events,
            "reflowed document XML events",
            self.max_xml_events,
        )
    }

    fn block(&mut self, xml_bytes: usize) -> Result<(), PdfToDocxError> {
        add(
            &mut self.blocks,
            1,
            "reflowed document blocks",
            self.max_blocks,
        )?;
        self.xml(xml_bytes)
    }

    pub(super) fn text(&mut self, value: &str) -> Result<(), PdfToDocxError> {
        add(
            &mut self.text_bytes,
            value.len(),
            "reflowed text bytes",
            MAX_REFLOWED_TEXT_BYTES,
        )?;
        self.xml(value.len().saturating_mul(6).saturating_add(32))
    }

    fn xml(&mut self, bytes: usize) -> Result<(), PdfToDocxError> {
        add(
            &mut self.estimated_xml_bytes,
            bytes,
            "estimated reflowed document XML bytes",
            MAX_REFLOWED_DOCUMENT_XML_BYTES,
        )
    }
}

fn add(
    total: &mut usize,
    amount: usize,
    construct: &str,
    maximum: usize,
) -> Result<(), PdfToDocxError> {
    *total = total
        .checked_add(amount)
        .ok_or_else(|| limit(construct, usize::MAX, maximum))?;
    if *total > maximum {
        return Err(limit(construct, *total, maximum));
    }
    Ok(())
}

fn limit(construct: &str, actual: usize, maximum: usize) -> PdfToDocxError {
    PdfToDocxError::Refused {
        code: "limit-exceeded",
        stage: "reflow",
        message: format!("{construct} reached {actual}, above the PDF-to-DOCX limit of {maximum}"),
    }
}
