use super::*;

const MAX_PREALLOCATED_BLOCKS: usize = 64 * 1024;

pub(super) fn parse_section_properties(
    reader: &mut Reader<Cursor<&[u8]>>,
) -> Result<SectionProperties, SafetyError> {
    let mut properties = SectionProperties::default();
    let mut buffer = Vec::new();
    loop {
        match next_event(reader, &mut buffer).map_err(xml_error)? {
            Event::Empty(element) | Event::Start(element)
                if named(element.name().as_ref(), "headerReference") =>
            {
                let attributes = attributes(&element)?;
                insert_header_footer_reference(&mut properties.headers, &attributes)?;
            }
            Event::Empty(element) | Event::Start(element)
                if named(element.name().as_ref(), "footerReference") =>
            {
                let attributes = attributes(&element)?;
                insert_header_footer_reference(&mut properties.footers, &attributes)?;
            }
            Event::End(element) if named(element.name().as_ref(), "sectPr") => break,
            Event::Eof => return Err(unclosed("word/document.xml", "section properties")),
            Event::Start(element) => skip_element(reader, element.name().as_ref())?,
            _ => {}
        }
        buffer.clear();
    }
    Ok(properties)
}

pub(super) fn insert_header_footer_reference(
    destination: &mut BTreeMap<HeaderFooterKind, String>,
    attributes: &BTreeMap<String, String>,
) -> Result<(), SafetyError> {
    let kind = match attributes.get("type").map(String::as_str) {
        None | Some("default") => HeaderFooterKind::Default,
        Some("first") => HeaderFooterKind::FirstPage,
        Some("even") => HeaderFooterKind::EvenPage,
        Some(_) => {
            return Err(SafetyError::new(
                SafetyCode::Malformed,
                "docx-sections",
                "header/footer reference has an unknown type",
            ));
        }
    };
    let id = attributes.get("id").ok_or_else(|| {
        SafetyError::new(
            SafetyCode::Malformed,
            "docx-sections",
            "header/footer reference has no relationship id",
        )
    })?;
    if destination.insert(kind, id.clone()).is_some() {
        return Err(SafetyError::new(
            SafetyCode::Malformed,
            "docx-sections",
            "section repeats a header/footer reference variant",
        ));
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
pub(super) fn resolve_sections(
    sections: Vec<ParsedSection>,
    relationships: &RelationshipIndex,
    styles: &mut StyleIndex,
    archive: &mut ZipArchive<File>,
    manifest: &PackageManifest,
    input_len: u64,
    limits: &ProcessingLimits,
    control: &WorkControl,
    reads: &mut Reads,
    warnings: &mut Warnings,
    media: &mut BTreeMap<MediaId, EmbeddedMedia>,
    header_footers: &mut BTreeMap<HeaderFooterId, HeaderFooter>,
    model_budget: &mut ModelBudget,
) -> Result<Vec<DocumentSection>, SafetyError> {
    let mut inherited_headers = HeaderFooterSet::default();
    let mut inherited_footers = HeaderFooterSet::default();
    let mut output = Vec::with_capacity(sections.len().min(MAX_PREALLOCATED_BLOCKS));
    for section in sections {
        control.checkpoint()?;
        let blocks = resolve_body_blocks(
            section.blocks,
            relationships,
            archive,
            input_len,
            limits,
            control,
            reads,
            media,
            model_budget,
        )?;
        apply_header_footer_references(
            &mut inherited_headers,
            &section.properties.headers,
            "header",
            relationships,
            styles,
            archive,
            manifest,
            input_len,
            limits,
            control,
            reads,
            warnings,
            header_footers,
        )?;
        apply_header_footer_references(
            &mut inherited_footers,
            &section.properties.footers,
            "footer",
            relationships,
            styles,
            archive,
            manifest,
            input_len,
            limits,
            control,
            reads,
            warnings,
            header_footers,
        )?;
        output.push(DocumentSection {
            blocks,
            headers: inherited_headers.clone(),
            footers: inherited_footers.clone(),
        });
    }
    Ok(output)
}

#[allow(clippy::too_many_arguments)]
pub(super) fn resolve_body_blocks(
    blocks: Vec<ParsedBlock>,
    relationships: &RelationshipIndex,
    archive: &mut ZipArchive<File>,
    input_len: u64,
    limits: &ProcessingLimits,
    control: &WorkControl,
    reads: &mut Reads,
    media: &mut BTreeMap<MediaId, EmbeddedMedia>,
    model_budget: &mut ModelBudget,
) -> Result<Vec<DocumentBlock>, SafetyError> {
    let mut output = Vec::with_capacity(blocks.len().min(MAX_PREALLOCATED_BLOCKS));
    for block in blocks {
        match block {
            ParsedBlock::Block(block) => output.push(block),
            ParsedBlock::Image(reference) => {
                let relationship = relationship_for_image(&reference, relationships)?;
                if relationship.external_hyperlink {
                    return Err(SafetyError::new(
                        SafetyCode::ExternalResource,
                        "docx-images",
                        "an image cannot use an external hyperlink relationship",
                    ));
                }
                let id = MediaId(relationship.target.clone());
                if !media.contains_key(&id) {
                    let retained_bytes = part_size(archive, &relationship.target)?;
                    let bytes = if model_budget.retain_media {
                        model_budget.reserve_media(retained_bytes)?;
                        read_part(
                            archive,
                            &relationship.target,
                            input_len,
                            limits,
                            control,
                            reads,
                        )?
                    } else {
                        Vec::new()
                    };
                    media.insert(
                        id.clone(),
                        EmbeddedMedia {
                            media_type: media_type(&relationship.target),
                            bytes,
                        },
                    );
                }
                output.push(DocumentBlock::Image(Image {
                    media: id,
                    alt_text: reference.alt_text,
                    description: reference.description,
                    size: reference.size,
                    flip_horizontal: false,
                    flip_vertical: false,
                    rotation_degrees: 0,
                }));
            }
        }
    }
    Ok(output)
}

#[allow(clippy::too_many_arguments)]
pub(super) fn apply_header_footer_references(
    destination: &mut HeaderFooterSet,
    references: &BTreeMap<HeaderFooterKind, String>,
    construct: &str,
    relationships: &RelationshipIndex,
    styles: &mut StyleIndex,
    archive: &mut ZipArchive<File>,
    manifest: &PackageManifest,
    input_len: u64,
    limits: &ProcessingLimits,
    control: &WorkControl,
    reads: &mut Reads,
    warnings: &mut Warnings,
    catalog: &mut BTreeMap<HeaderFooterId, HeaderFooter>,
) -> Result<(), SafetyError> {
    for (kind, id) in references {
        let relationship = relationships.get(MAIN_PART_ALIAS, id).ok_or_else(|| {
            SafetyError::new(
                SafetyCode::Malformed,
                "docx-sections",
                format!("{construct} references an absent relationship"),
            )
        })?;
        require_relationship_type(relationship, construct, "docx-sections")?;
        if relationship.external_hyperlink || !manifest.entries().contains(&relationship.target) {
            return Err(SafetyError::new(
                SafetyCode::ExternalResource,
                "docx-sections",
                format!("{construct} reference must resolve to a local package part"),
            ));
        }
        let catalog_id = HeaderFooterId(relationship.target.clone());
        if !catalog.contains_key(&catalog_id) {
            let bytes = read_xml_part(
                archive,
                &relationship.target,
                input_len,
                limits,
                control,
                reads,
            )?;
            let paragraphs = contained("docx-header-footer-parser", control, || {
                parse_header_footer(
                    &bytes,
                    &relationship.target,
                    construct,
                    relationships,
                    styles,
                    control,
                    warnings,
                )
            })?;
            catalog.insert(catalog_id.clone(), HeaderFooter { paragraphs });
        }
        match kind {
            HeaderFooterKind::Default => destination.default = Some(catalog_id),
            HeaderFooterKind::FirstPage => destination.first_page = Some(catalog_id),
            HeaderFooterKind::EvenPage => destination.even_page = Some(catalog_id),
        }
    }
    Ok(())
}

pub(super) fn parse_header_footer(
    bytes: &[u8],
    part: &str,
    construct: &str,
    relationships: &RelationshipIndex,
    styles: &mut StyleIndex,
    control: &WorkControl,
    warnings: &mut Warnings,
) -> Result<Vec<Paragraph>, SafetyError> {
    let expected_root = if construct == "header" { "hdr" } else { "ftr" };
    validate_wordprocessing_root(bytes, expected_root, part)?;
    warnings.fields = FieldState::default();
    let mut reader = Reader::from_reader(Cursor::new(bytes));
    let mut paragraphs = Vec::new();
    let mut pending = None;
    let mut buffer = Vec::new();
    loop {
        control.checkpoint()?;
        match next_event(&mut reader, &mut buffer).map_err(xml_error)? {
            Event::Start(element) if named(element.name().as_ref(), "p") => {
                let mut parsed =
                    parse_paragraph(&mut reader, part, relationships, styles, control, warnings)?;
                join_deleted_mark(&mut pending, &mut parsed.paragraph);
                let displayed = split_display(&mut parsed);
                if !parsed.splits.is_empty() || parsed.section.is_some() {
                    warnings.unsupported(part, "rich header/footer content", DiagnosticAction::Omitted, FidelityImpact::PartialContent, "Images, page breaks, and section properties in a header or footer were omitted.", DocxReason::HeaderFooterRichContent.reason())?;
                }
                if parsed.mark_deleted {
                    pending = displayed.into_iter().next();
                } else {
                    paragraphs.extend(displayed);
                }
            }
            Event::Start(element) if named(element.name().as_ref(), "tbl") => {
                styles.numbering.discard_deferred_undo();
                paragraphs.extend(pending.take());
                warnings.unsupported(part, "header/footer table", DiagnosticAction::Omitted, FidelityImpact::PartialContent, "Tables in headers and footers are outside the initial semantic subset and were omitted.", DocxReason::HeaderFooterTable.reason())?;
                skip_element(&mut reader, element.name().as_ref())?;
            }
            Event::Eof => break,
            _ => {}
        }
        buffer.clear();
    }
    styles.numbering.discard_deferred_undo();
    paragraphs.extend(pending.take());
    Ok(paragraphs)
}
