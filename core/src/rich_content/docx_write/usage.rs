use super::plan::HeaderFooterRole;
use super::validate::validate_link;
use super::*;

pub(super) fn media_usage(document: &Document) -> Result<BTreeSet<MediaId>, DocxWriteError> {
    let mut used = BTreeSet::new();
    for section in &document.sections {
        for block in &section.blocks {
            if let DocumentBlock::Image(image) = block {
                if image
                    .size
                    .is_none_or(|size| size.width_emu <= 0 || size.height_emu <= 0)
                {
                    return Err(unsupported(
                        "image dimensions",
                        "each image needs strictly positive EMU dimensions in the DOCX writer subset",
                    ));
                }
                used.insert(image.media.clone());
            }
        }
    }
    Ok(used)
}

pub(super) fn header_footer_usage(
    document: &Document,
) -> Result<BTreeMap<HeaderFooterId, HeaderFooterRole>, DocxWriteError> {
    let mut used = BTreeMap::new();
    for section in &document.sections {
        for (set, role) in [
            (&section.headers, HeaderFooterRole::Header),
            (&section.footers, HeaderFooterRole::Footer),
        ] {
            for id in [&set.default, &set.first_page, &set.even_page]
                .into_iter()
                .flatten()
            {
                if *used.entry(id.clone()).or_insert_with(|| role.clone()) != role {
                    return Err(unsupported(
                        "shared header/footer catalog entry",
                        "one catalog entry cannot be emitted as both a Word header and footer",
                    ));
                }
            }
        }
    }
    Ok(used)
}

pub(super) fn body_hyperlinks(document: &Document) -> Result<BTreeSet<String>, DocxWriteError> {
    let mut links = BTreeSet::new();
    for section in &document.sections {
        for block in &section.blocks {
            match block {
                DocumentBlock::Paragraph(paragraph) => collect_links(paragraph, &mut links)?,
                DocumentBlock::Table(table) => {
                    for row in &table.rows {
                        for cell in &row.cells {
                            for paragraph in &cell.paragraphs {
                                collect_links(paragraph, &mut links)?;
                            }
                        }
                    }
                }
                DocumentBlock::Image(_) | DocumentBlock::PageBreak => {}
            }
        }
    }
    Ok(links)
}

fn collect_links(
    paragraph: &Paragraph,
    links: &mut BTreeSet<String>,
) -> Result<(), DocxWriteError> {
    for run in &paragraph.runs {
        if let Some(link) = &run.link {
            validate_link(link)?;
            if !link.target.starts_with('#') {
                links.insert(link.target.clone());
            }
        }
    }
    Ok(())
}
