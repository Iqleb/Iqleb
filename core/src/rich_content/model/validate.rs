use super::*;

pub(super) fn validate_table(table: &SimpleTable) -> Result<(), ModelValidationError> {
    let Some(first_row) = table.rows.first() else {
        return Ok(());
    };
    let expected_cells = first_row.cells.len();
    for (row, current) in table.rows.iter().enumerate().skip(1) {
        if current.cells.len() != expected_cells {
            return Err(ModelValidationError::RaggedTable {
                row,
                expected_cells,
                actual_cells: current.cells.len(),
            });
        }
    }
    Ok(())
}

pub(super) fn validate_document_blocks(
    blocks: &[DocumentBlock],
    media: &BTreeMap<MediaId, EmbeddedMedia>,
) -> Result<(), ModelValidationError> {
    for block in blocks {
        match block {
            DocumentBlock::Table(table) => validate_table(table)?,
            DocumentBlock::Image(image) => validate_image(image, media)?,
            DocumentBlock::Paragraph(_) | DocumentBlock::PageBreak => {}
        }
    }
    Ok(())
}

pub(super) fn validate_document_pages(
    pages: &[DocumentPage],
    media: &BTreeMap<MediaId, EmbeddedMedia>,
    diagnostics: &[Diagnostic],
) -> Result<(), ModelValidationError> {
    for (index, page) in pages.iter().enumerate() {
        let expected = u32::try_from(index)
            .ok()
            .and_then(|value| value.checked_add(1))
            .unwrap_or(u32::MAX);
        if page.number != expected {
            return Err(ModelValidationError::InvalidPageNumber {
                expected,
                actual: page.number,
            });
        }
        if page.canvas.width_emu <= 0 || page.canvas.height_emu <= 0 {
            return Err(ModelValidationError::InvalidPageCanvas { page: page.number });
        }
        if !matches!(page.rotation_degrees, 0 | 90 | 180 | 270) {
            return Err(ModelValidationError::InvalidPageRotation {
                page: page.number,
                rotation_degrees: page.rotation_degrees,
            });
        }

        match &page.content {
            DocumentPageContent::Semantic(elements) => {
                let mut reading_order = std::collections::BTreeSet::new();
                for element in elements {
                    if !reading_order.insert(element.reading_order) {
                        return Err(ModelValidationError::DuplicatePageReadingOrder {
                            page: page.number,
                            reading_order: element.reading_order,
                        });
                    }
                    if element.bounds.width_emu <= 0 || element.bounds.height_emu <= 0 {
                        return Err(ModelValidationError::InvalidPageElementBounds {
                            page: page.number,
                            reading_order: element.reading_order,
                        });
                    }
                    match &element.content {
                        PageElementContent::Paragraph(_) => {}
                        PageElementContent::Table(table) => validate_table(table)?,
                        PageElementContent::Image(image) => validate_image(image, media)?,
                    }
                }
            }
            DocumentPageContent::ImageFallback(image) => {
                validate_image(image, media)?;
                let has_fallback_diagnostic = diagnostics.iter().any(|diagnostic| {
                    diagnostic
                        .location
                        .page
                        .is_none_or(|located| located == page.number)
                        && diagnostic.action == super::diagnostics::DiagnosticAction::Rasterized
                        && diagnostic.fidelity_impact
                            == super::diagnostics::FidelityImpact::NonEditableFallback
                });
                if !has_fallback_diagnostic {
                    return Err(ModelValidationError::MissingPageFallbackDiagnostic {
                        page: page.number,
                    });
                }
            }
        }
    }
    Ok(())
}

pub(super) fn validate_header_footer_set(
    references: &HeaderFooterSet,
    catalog: &BTreeMap<HeaderFooterId, HeaderFooter>,
) -> Result<(), ModelValidationError> {
    for id in [
        references.default.as_ref(),
        references.first_page.as_ref(),
        references.even_page.as_ref(),
    ]
    .into_iter()
    .flatten()
    {
        if !catalog.contains_key(id) {
            return Err(ModelValidationError::DanglingHeaderFooter { id: id.clone() });
        }
    }
    Ok(())
}

pub(super) fn validate_image(
    image: &Image,
    media: &BTreeMap<MediaId, EmbeddedMedia>,
) -> Result<(), ModelValidationError> {
    if media.contains_key(&image.media) {
        Ok(())
    } else {
        Err(ModelValidationError::DanglingMedia {
            id: image.media.clone(),
        })
    }
}

pub(super) fn validate_diagnostics(diagnostics: &[Diagnostic]) -> Result<(), ModelValidationError> {
    for diagnostic in diagnostics {
        diagnostic
            .validate()
            .map_err(ModelValidationError::InvalidDiagnostic)?;
        if diagnostic.severity == DiagnosticSeverity::Error {
            return Err(ModelValidationError::RefusedDiagnostic {
                construct: diagnostic.construct.clone(),
            });
        }
    }
    Ok(())
}
