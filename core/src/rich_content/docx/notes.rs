use super::*;

pub(super) struct NotePart {
    pub(super) bytes: Vec<u8>,
    pub(super) offsets: HashMap<String, usize>,
}

#[allow(clippy::too_many_arguments)]
pub(super) fn read_notes(
    relationships: &RelationshipIndex,
    styles: &mut StyleIndex,
    archive: &mut ZipArchive<File>,
    manifest: &PackageManifest,
    input_len: u64,
    limits: &ProcessingLimits,
    control: &WorkControl,
    reads: &mut Reads,
    warnings: &mut Warnings,
) -> Result<Vec<DocumentBlock>, SafetyError> {
    let mut parts: HashMap<NoteKind, Option<(String, NotePart)>> = HashMap::new();
    let mut output = Vec::new();
    let mut next = 0;
    while next < warnings.notes.references.len() {
        control.checkpoint()?;
        let (kind, id) = warnings.notes.references[next].clone();
        next += 1;
        if let Entry::Vacant(slot) = parts.entry(kind) {
            let loaded = relationships
                .first_of_type(MAIN_PART_ALIAS, kind.plural())
                .filter(|relationship| {
                    !relationship.external_hyperlink
                        && manifest.entries().contains(&relationship.target)
                })
                .map(|relationship| {
                    let bytes = read_xml_part(
                        archive,
                        &relationship.target,
                        input_len,
                        limits,
                        control,
                        reads,
                    )?;
                    let offsets = index_notes(&bytes, kind, &relationship.target, control)?;
                    Ok::<_, SafetyError>((relationship.target.clone(), NotePart { bytes, offsets }))
                })
                .transpose()?;
            slot.insert(loaded);
        }
        let found = parts
            .get(&kind)
            .and_then(Option::as_ref)
            .and_then(|(part, note)| Some((part, note.bytes.as_slice(), *note.offsets.get(&id)?)));
        let Some((part, bytes, offset)) = found else {
            let reason = match kind {
                NoteKind::Footnote => DocxReason::FootnoteReferenceMissing,
                NoteKind::Endnote => DocxReason::EndnoteReferenceMissing,
            };
            let construct = format!("{}Reference", kind.element());
            warnings.unsupported(
                "word/document.xml",
                &construct,
                DiagnosticAction::Omitted,
                FidelityImpact::PartialContent,
                &format!(
                    "A reference points to a note that is not in the package's {}; its mark was kept and no note text was added.",
                    kind.plural()
                ),
                reason.reason(),
            )?;
            continue;
        };
        let part = part.clone();
        let mut blocks = parse_note_body(
            &bytes[offset..],
            kind,
            &part,
            relationships,
            styles,
            control,
            warnings,
        )?;
        label_note(&mut blocks, next);
        for block in blocks {
            count_node(&output)?;
            output.push(block);
        }
    }
    Ok(output)
}

pub(super) fn index_notes(
    bytes: &[u8],
    kind: NoteKind,
    part: &str,
    control: &WorkControl,
) -> Result<HashMap<String, usize>, SafetyError> {
    validate_wordprocessing_root(bytes, kind.plural(), part)?;
    let mut reader = Reader::from_reader(Cursor::new(bytes));
    let mut offsets = HashMap::new();
    let mut buffer = Vec::new();
    loop {
        control.checkpoint()?;
        let start = reader.buffer_position() as usize;
        match next_event(&mut reader, &mut buffer).map_err(xml_error)? {
            Event::Start(element) if named(element.name().as_ref(), kind.element()) => {
                let attributes = attributes(&element)?;
                let normal = attributes
                    .get("type")
                    .is_none_or(|note_type| note_type == "normal");
                if let (true, Some(id)) = (normal, attributes.get("id")) {
                    offsets.entry(id.clone()).or_insert(start);
                }
                skip_element(&mut reader, element.name().as_ref())?;
            }
            Event::Eof => break,
            _ => {}
        }
        buffer.clear();
    }
    Ok(offsets)
}

pub(super) fn parse_note_body(
    bytes: &[u8],
    kind: NoteKind,
    part: &str,
    relationships: &RelationshipIndex,
    styles: &mut StyleIndex,
    control: &WorkControl,
    warnings: &mut Warnings,
) -> Result<Vec<DocumentBlock>, SafetyError> {
    warnings.fields = FieldState::default();
    let mut reader = Reader::from_reader(Cursor::new(bytes));
    let mut blocks = Vec::new();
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
                    warnings.unsupported(part, "rich note content", DiagnosticAction::Omitted, FidelityImpact::PartialContent, "Images, page breaks, and section properties in a footnote or endnote were omitted.", DocxReason::NoteRichContent.reason())?;
                }
                if parsed.mark_deleted {
                    pending = displayed.into_iter().next();
                } else {
                    for paragraph in displayed {
                        count_node(&blocks)?;
                        blocks.push(DocumentBlock::Paragraph(paragraph));
                    }
                }
            }
            Event::Start(element) if named(element.name().as_ref(), "tbl") => {
                flush_note_pending(&mut blocks, &mut pending, &mut styles.numbering)?;
                if let Some(table) = parse_table(
                    &mut reader,
                    part,
                    relationships,
                    styles,
                    control,
                    warnings,
                    false,
                )? {
                    count_node(&blocks)?;
                    blocks.push(DocumentBlock::Table(table));
                }
            }
            Event::End(element) if named(element.name().as_ref(), kind.element()) => break,
            Event::Eof => break,
            _ => {}
        }
        buffer.clear();
    }
    flush_note_pending(&mut blocks, &mut pending, &mut styles.numbering)?;
    Ok(blocks)
}

pub(super) fn flush_note_pending(
    blocks: &mut Vec<DocumentBlock>,
    pending: &mut Option<Paragraph>,
    numbering: &mut Numbering,
) -> Result<(), SafetyError> {
    numbering.discard_deferred_undo();
    if let Some(paragraph) = pending.take() {
        count_node(blocks)?;
        blocks.push(DocumentBlock::Paragraph(paragraph));
    }
    Ok(())
}

pub(super) fn label_note(blocks: &mut Vec<DocumentBlock>, mark: usize) {
    let label = Run {
        text: format!("[{mark}] "),
        ..Run::default()
    };
    match blocks.first_mut() {
        Some(DocumentBlock::Paragraph(paragraph)) => {
            if let Some(run) = paragraph.runs.iter_mut().find(|run| !run.text.is_empty()) {
                run.text = run.text.trim_start().to_owned();
            }
            paragraph.runs.insert(0, label);
        }
        _ => blocks.insert(
            0,
            DocumentBlock::Paragraph(Paragraph {
                runs: vec![Run {
                    text: format!("[{mark}]"),
                    ..Run::default()
                }],
                ..Paragraph::default()
            }),
        ),
    }
}
