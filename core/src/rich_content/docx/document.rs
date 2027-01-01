use super::*;

#[derive(Default)]
pub(super) struct ParsedDocument {
    pub(super) sections: Vec<ParsedSection>,
}

#[derive(Default)]
pub(super) struct ParsedSection {
    pub(super) blocks: Vec<ParsedBlock>,
    pub(super) properties: SectionProperties,
}

pub(super) enum ParsedBlock {
    Block(DocumentBlock),
    Image(ImageReference),
}

#[derive(Clone, Debug)]
pub(super) struct ImageReference {
    pub(super) part: String,
    pub(super) relationship_id: String,
    pub(super) alt_text: Option<String>,
    pub(super) description: Option<String>,
    pub(super) size: Option<CanvasSize>,
    pub(super) inline_layout: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum HeaderFooterKind {
    Default,
    FirstPage,
    EvenPage,
}

#[derive(Default)]
pub(super) struct SectionProperties {
    pub(super) headers: BTreeMap<HeaderFooterKind, String>,
    pub(super) footers: BTreeMap<HeaderFooterKind, String>,
}

pub(super) fn parse_document(
    bytes: &[u8],
    relationships: &RelationshipIndex,
    styles: &mut StyleIndex,
    control: &WorkControl,
    warnings: &mut Warnings,
) -> Result<ParsedDocument, SafetyError> {
    warnings.fields = FieldState::default();
    let mut reader = Reader::from_reader(Cursor::new(bytes));
    reader.config_mut().trim_text(false);
    let mut buffer = Vec::new();
    loop {
        control.checkpoint()?;
        match next_event(&mut reader, &mut buffer).map_err(xml_error)? {
            Event::Start(element) if named(element.name().as_ref(), "body") => {
                return parse_body(&mut reader, relationships, styles, control, warnings);
            }
            Event::Empty(element) if named(element.name().as_ref(), "body") => {
                return Ok(ParsedDocument {
                    sections: vec![ParsedSection::default()],
                });
            }
            Event::Eof => {
                return Err(SafetyError::new(
                    SafetyCode::Malformed,
                    "docx-document",
                    "word/document.xml has no body element",
                ));
            }
            _ => {}
        }
        buffer.clear();
    }
}

pub(super) fn parse_body(
    reader: &mut Reader<Cursor<&[u8]>>,
    relationships: &RelationshipIndex,
    styles: &mut StyleIndex,
    control: &WorkControl,
    warnings: &mut Warnings,
) -> Result<ParsedDocument, SafetyError> {
    let mut sections = Vec::new();
    let mut blocks = Vec::new();
    let mut pending = None;
    let mut cap = None;
    let mut buffer = Vec::new();
    loop {
        control.checkpoint()?;
        match next_event(reader, &mut buffer).map_err(xml_error)? {
            Event::Start(element) if named(element.name().as_ref(), "p") => {
                let mut parsed = parse_paragraph(
                    reader,
                    "word/document.xml",
                    relationships,
                    styles,
                    control,
                    warnings,
                )?;
                if ends_in_list_item(&blocks) && parsed.paragraph.list.is_none() {
                    parsed.paragraph.continues_item = parsed
                        .indent
                        .and_then(|indent| styles.numbering.item_level_at(indent));
                }
                let (unjoined, capped) =
                    join_drop_cap(cap.take(), &mut parsed.paragraph, parsed.drop_cap);
                push_paragraph(&mut blocks, unjoined)?;
                let joined = capped + join_deleted_mark(&mut pending, &mut parsed.paragraph);
                for at in &mut parsed.splits {
                    at.run += joined;
                }
                if parsed.drop_cap && joined == 0 {
                    cap = Some(parsed.paragraph);
                } else if parsed.mark_deleted
                    && parsed.splits.is_empty()
                    && parsed.section.is_none()
                {
                    pending = Some(parsed.paragraph);
                } else {
                    let split = !parsed.splits.is_empty();
                    for (paragraph, after) in split_paragraph(parsed.paragraph, parsed.splits) {
                        let skipped = if split {
                            paragraph.runs.iter().all(|run| run.text.is_empty())
                        } else {
                            marker_paragraph(&paragraph) && parsed.section.is_some()
                        };
                        if !skipped {
                            count_node(&blocks)?;
                            blocks.push(ParsedBlock::Block(DocumentBlock::Paragraph(paragraph)));
                        }
                        let block = match after {
                            Some(SplitKind::PageBreak) => {
                                Some(ParsedBlock::Block(DocumentBlock::PageBreak))
                            }
                            Some(SplitKind::Image(image)) => Some(ParsedBlock::Image(image)),
                            Some(SplitKind::ParagraphBreak) | None => None,
                        };
                        if let Some(block) = block {
                            count_node(&blocks)?;
                            blocks.push(block);
                        }
                    }
                    if let Some(properties) = parsed.section {
                        sections.push(ParsedSection {
                            blocks: std::mem::take(&mut blocks),
                            properties,
                        });
                    }
                }
            }
            Event::Start(element) if named(element.name().as_ref(), "tbl") => {
                flush_pending(&mut blocks, &mut pending, &mut cap, &mut styles.numbering)?;
                if let Some(table) = parse_table(
                    reader,
                    "word/document.xml",
                    relationships,
                    styles,
                    control,
                    warnings,
                    ends_in_list_item(&blocks),
                )? {
                    count_node(&blocks)?;
                    blocks.push(ParsedBlock::Block(DocumentBlock::Table(table)));
                }
            }
            Event::Start(element) if named(element.name().as_ref(), "sectPr") => {
                flush_pending(&mut blocks, &mut pending, &mut cap, &mut styles.numbering)?;
                let properties = parse_section_properties(reader)?;
                sections.push(ParsedSection {
                    blocks: std::mem::take(&mut blocks),
                    properties,
                });
            }
            Event::Empty(element) if named(element.name().as_ref(), "sectPr") => {
                flush_pending(&mut blocks, &mut pending, &mut cap, &mut styles.numbering)?;
                sections.push(ParsedSection {
                    blocks: std::mem::take(&mut blocks),
                    properties: SectionProperties::default(),
                });
            }
            Event::Start(element) if is_transparent(element.name().as_ref()) => {
                note_tracked_changes(warnings, "word/document.xml", element.name().as_ref())?
            }
            Event::Start(element) => {
                warn_unsupported_element(warnings, "word/document.xml", element.name().as_ref())?;
                skip_element(reader, element.name().as_ref())?;
            }
            Event::Empty(element) => {
                warn_empty_element(warnings, "word/document.xml", element.name().as_ref())?;
            }
            Event::End(element) if named(element.name().as_ref(), "body") => {
                flush_pending(&mut blocks, &mut pending, &mut cap, &mut styles.numbering)?;
                break;
            }
            Event::Eof => {
                return Err(SafetyError::new(
                    SafetyCode::Malformed,
                    "docx-document",
                    "word/document.xml body is not closed",
                ));
            }
            _ => {}
        }
        buffer.clear();
    }
    if !blocks.is_empty() || sections.is_empty() {
        sections.push(ParsedSection {
            blocks,
            properties: SectionProperties::default(),
        });
    }
    Ok(ParsedDocument { sections })
}

pub(super) fn flush_pending(
    blocks: &mut Vec<ParsedBlock>,
    pending: &mut Option<Paragraph>,
    cap: &mut Option<Paragraph>,
    numbering: &mut Numbering,
) -> Result<(), SafetyError> {
    numbering.discard_deferred_undo();
    push_paragraph(blocks, cap.take())?;
    push_paragraph(blocks, pending.take())
}

fn ends_in_list_item(blocks: &[ParsedBlock]) -> bool {
    matches!(
        blocks.last(),
        Some(ParsedBlock::Block(
            DocumentBlock::Paragraph(Paragraph { list: Some(_), .. })
                | DocumentBlock::Paragraph(Paragraph {
                    continues_item: Some(_),
                    ..
                })
                | DocumentBlock::Table(SimpleTable {
                    list_level: Some(_),
                    ..
                })
        ))
    )
}

pub(super) fn marker_paragraph(paragraph: &Paragraph) -> bool {
    paragraph.style == ParagraphStyle::default()
        && paragraph.list.is_none()
        && paragraph.runs.iter().all(|run| *run == Run::default())
}
