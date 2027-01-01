use super::*;

const MAX_PREALLOCATED_ITEMS: usize = 64 * 1024;

pub(super) struct ParsedParagraph {
    pub(super) paragraph: Paragraph,
    pub(super) splits: Vec<SplitAt>,
    pub(super) section: Option<SectionProperties>,
    pub(super) mark_deleted: bool,
    pub(super) drop_cap: bool,
    pub(super) indent: Option<u32>,
}

pub(super) struct SplitAt {
    pub(super) run: usize,
    pub(super) offset: usize,
    pub(super) kind: SplitKind,
}

pub(super) enum SplitKind {
    PageBreak,
    ParagraphBreak,
    Image(ImageReference),
}

pub(super) fn absorb_splits(target: &mut Vec<SplitAt>, parsed: Vec<SplitAt>, runs: usize) {
    target.extend(parsed.into_iter().map(|at| SplitAt {
        run: at.run + runs,
        ..at
    }));
}

pub(super) fn inline_image_splits(runs: &[Run], splits: &[SplitAt]) -> Vec<bool> {
    let mut has_text = vec![false];
    let mut segments = Vec::with_capacity(splits.len().min(MAX_PREALLOCATED_ITEMS));
    let mut next = 0;
    for (index, run) in runs.iter().enumerate() {
        let mut consumed = 0;
        while let Some(at) = splits.get(next).filter(|at| at.run == index) {
            let last = has_text.len() - 1;
            has_text[last] |= !run.text[consumed..at.offset].trim().is_empty();
            consumed = at.offset;
            if matches!(&at.kind, SplitKind::Image(image) if image.inline_layout) {
                segments.push(Some(last));
            } else {
                segments.push(None);
                has_text.push(false);
            }
            next += 1;
        }
        let last = has_text.len() - 1;
        has_text[last] |= !run.text[consumed..].trim().is_empty();
    }
    segments
        .into_iter()
        .chain(std::iter::repeat(None))
        .take(splits.len())
        .map(|segment| segment.is_some_and(|segment| has_text[segment]))
        .collect()
}

pub(super) fn split_paragraph(
    paragraph: Paragraph,
    splits: Vec<SplitAt>,
) -> Vec<(Paragraph, Option<SplitKind>)> {
    let Paragraph {
        style,
        runs,
        mut list,
        continues_item,
    } = paragraph;
    let inline = inline_image_splits(&runs, &splits);
    let mut splits = splits.into_iter().zip(inline).peekable();
    let mut segments = Vec::new();
    let mut current = Vec::new();
    let mut after_image = false;
    let mut heading_kept = false;
    for (index, mut run) in runs.into_iter().enumerate() {
        let mut consumed = 0;
        while let Some((at, inline)) = splits.next_if(|(at, _)| at.run == index) {
            let text: String = run.text.drain(..at.offset - consumed).collect();
            if !text.is_empty() {
                current.push(Run {
                    text,
                    style: run.style.clone(),
                    link: run.link.clone(),
                    image: None,
                });
            }
            consumed = at.offset;
            if let (true, SplitKind::Image(image)) = (inline, &at.kind) {
                current.push(Run {
                    style: run.style.clone(),
                    link: run.link.clone(),
                    image: Some(InlineImage {
                        alt_text: image.alt_text.clone(),
                        description: image.description.clone(),
                    }),
                    ..Run::default()
                });
                continue;
            }
            // A segment without text is skipped later, so it must not take the
            // list marker or the text that follows the split loses its bullet.
            let has_text = current.iter().any(|run| !run.text.is_empty());
            let marker = if has_text { list.take() } else { None };
            let mut segment_style = style.clone();
            if after_image && heading_kept {
                segment_style.heading = None;
            }
            heading_kept |= has_text;
            after_image = matches!(at.kind, SplitKind::Image(_) | SplitKind::ParagraphBreak);
            segments.push((
                Paragraph {
                    style: segment_style,
                    runs: std::mem::take(&mut current),
                    list: marker,
                    continues_item,
                },
                Some(at.kind),
            ));
        }
        if consumed == 0 || !run.text.is_empty() {
            current.push(run);
        }
    }
    let mut style = style;
    if after_image && heading_kept {
        style.heading = None;
    }
    segments.push((
        Paragraph {
            style,
            runs: current,
            list,
            continues_item,
        },
        None,
    ));
    segments
}

pub(super) fn parse_paragraph(
    reader: &mut Reader<Cursor<&[u8]>>,
    part: &str,
    relationships: &RelationshipIndex,
    styles: &mut StyleIndex,
    control: &WorkControl,
    warnings: &mut Warnings,
) -> Result<ParsedParagraph, SafetyError> {
    let mut paragraph = Paragraph::default();
    let mut splits = Vec::new();
    let mut num_id = None;
    let mut level = None;
    let mut outline = None;
    let mut section = None;
    let mut mark_deleted = false;
    let mut drop_cap = false;
    let mut indent = None;
    let mut buffer = Vec::new();
    loop {
        control.checkpoint()?;
        match next_event(reader, &mut buffer).map_err(xml_error)? {
            Event::Start(element) if named(element.name().as_ref(), "pPr") => {
                let properties = parse_paragraph_properties(reader)?;
                paragraph.style = properties.style;
                num_id = properties.num_id;
                level = properties.level;
                outline = properties.outline;
                section = properties.section;
                mark_deleted = properties.mark_deleted;
                drop_cap = properties.drop_cap;
                indent = properties.indent;
                if mark_deleted {
                    note_tracked_changes(warnings, part, "w:del")?;
                }
            }
            Event::Empty(element) if named(element.name().as_ref(), "pPr") => {}
            Event::Start(element) if named(element.name().as_ref(), "r") => {
                let styled = |run: Option<&str>| {
                    styles.styled_run(paragraph.style.name.as_deref(), outline, run)
                };
                for parsed in parse_run(
                    reader,
                    part,
                    None,
                    relationships,
                    &styled,
                    control,
                    warnings,
                )? {
                    absorb_splits(&mut splits, parsed.splits, paragraph.runs.len());
                    paragraph.runs.push(parsed.run);
                }
            }
            Event::Start(element) if named(element.name().as_ref(), "hyperlink") => {
                let attributes = attributes(&element)?;
                let link = hyperlink(&attributes, part, relationships, warnings)?;
                let styled = |run: Option<&str>| {
                    styles.styled_run(paragraph.style.name.as_deref(), outline, run)
                };
                let parsed = parse_hyperlink(
                    reader,
                    part,
                    LinkScope {
                        link,
                        end: "hyperlink",
                    },
                    relationships,
                    &styled,
                    control,
                    warnings,
                )?;
                absorb_splits(&mut splits, parsed.splits, paragraph.runs.len());
                paragraph.runs.extend(parsed.runs);
            }
            Event::Start(element) if named(element.name().as_ref(), "fldSimple") => {
                let styled = |run: Option<&str>| {
                    styles.styled_run(paragraph.style.name.as_deref(), outline, run)
                };
                let symbol = parse_simple_symbol_field(
                    reader, part, &element, true, None, &styled, warnings,
                )?;
                let attributes = attributes(&element)?;
                let instruction = attributes.get("instr").map_or("", String::as_str);
                if let Some(run) = symbol {
                    paragraph.runs.push(run);
                } else if let Some(link) = field_hyperlink(instruction, part, warnings)? {
                    let styled = |run: Option<&str>| {
                        styles.styled_run(paragraph.style.name.as_deref(), outline, run)
                    };
                    let parsed = parse_hyperlink(
                        reader,
                        part,
                        LinkScope {
                            link,
                            end: "fldSimple",
                        },
                        relationships,
                        &styled,
                        control,
                        warnings,
                    )?;
                    absorb_splits(&mut splits, parsed.splits, paragraph.runs.len());
                    paragraph.runs.extend(parsed.runs);
                }
            }
            Event::Start(element) if named(element.name().as_ref(), "oMath") => {
                let text = parse_math(reader, part, "oMath", control, warnings)?;
                let styled = |run: Option<&str>| {
                    styles.styled_run(paragraph.style.name.as_deref(), outline, run)
                };
                if let Some(run) = equation_run(text, None, &styled, part, warnings)? {
                    paragraph.runs.push(run);
                }
            }
            Event::Start(element) if named(element.name().as_ref(), "oMathPara") => {
                for text in parse_display_math(reader, part, control, warnings)? {
                    let styled = |run: Option<&str>| {
                        styles.styled_run(paragraph.style.name.as_deref(), outline, run)
                    };
                    if let Some(run) = equation_run(text, None, &styled, part, warnings)? {
                        let (start, end) = (paragraph.runs.len(), run.text.len());
                        splits.push(SplitAt {
                            run: start,
                            offset: 0,
                            kind: SplitKind::ParagraphBreak,
                        });
                        splits.push(SplitAt {
                            run: start,
                            offset: end,
                            kind: SplitKind::ParagraphBreak,
                        });
                        paragraph.runs.push(run);
                    }
                }
            }
            Event::Start(element) if is_transparent(element.name().as_ref()) => {
                note_tracked_changes(warnings, part, element.name().as_ref())?
            }
            Event::Start(element) if is_unsupported_paragraph_element(element.name().as_ref()) => {
                warn_unsupported_element(warnings, part, element.name().as_ref())?;
                skip_element(reader, element.name().as_ref())?;
            }
            Event::Start(element) => {
                warn_unsupported_element(warnings, part, element.name().as_ref())?;
                skip_element(reader, element.name().as_ref())?;
            }
            Event::Empty(element) if named(element.name().as_ref(), "fldSimple") => {
                let styled = |run: Option<&str>| {
                    styles.styled_run(paragraph.style.name.as_deref(), outline, run)
                };
                let symbol = parse_simple_symbol_field(
                    reader, part, &element, false, None, &styled, warnings,
                )?;
                if let Some(run) = symbol {
                    paragraph.runs.push(run);
                }
            }
            Event::Empty(element) => {
                warn_empty_element(warnings, part, element.name().as_ref())?;
            }
            Event::End(element) if named(element.name().as_ref(), "p") => break,
            Event::Eof => return Err(unclosed(part, "paragraph")),
            _ => {}
        }
        buffer.clear();
    }
    if let Some(inherited) = paragraph
        .style
        .name
        .as_deref()
        .and_then(|id| styles.headings.get(id))
    {
        paragraph.style.heading = *inherited;
    }
    if let Some(direct) = outline {
        paragraph.style.heading = direct;
    }
    let style = styles
        .paragraph_style(paragraph.style.name.as_deref())
        .map(str::to_owned);
    let num_id = num_id
        .or_else(|| {
            style
                .as_ref()
                .and_then(|id| styles.list_num_ids.get(id).cloned())
        })
        .filter(|id| list_enabled(id));
    styles.numbering.apply_deferred_undo();
    if let Some(num_id) = &num_id {
        let level = level
            .or_else(|| {
                style
                    .as_ref()
                    .and_then(|id| styles.list_levels.get(id).copied())
            })
            .unwrap_or(0);
        styles.numbering.touched = None;
        paragraph.list = styles.numbering.item(num_id, level);
        if mark_deleted && splits.is_empty() && section.is_none() {
            styles.numbering.defer_undo();
        }
    }
    if num_id.is_some() && paragraph.list.is_none() {
        warnings.unsupported(
            part,
            "list",
            DiagnosticAction::Flattened,
            FidelityImpact::PartialContent,
            "List numbers and bullets are not represented; item paragraphs are retained in flow order.",
            DocxReason::ListFlattened.reason(),
        )?;
    }
    warnings.fields.end_paragraph();
    drop_cap &= section.is_none() && splits.is_empty() && is_drop_cap_text(&paragraph);
    Ok(ParsedParagraph {
        paragraph,
        splits,
        section,
        mark_deleted,
        drop_cap,
        indent,
    })
}

pub(super) fn split_display(parsed: &mut ParsedParagraph) -> Vec<Paragraph> {
    let paragraph = std::mem::take(&mut parsed.paragraph);
    let only_breaks = parsed
        .splits
        .iter()
        .all(|at| matches!(at.kind, SplitKind::ParagraphBreak));
    if parsed.mark_deleted || parsed.splits.is_empty() || !only_breaks {
        return vec![paragraph];
    }
    split_paragraph(paragraph, std::mem::take(&mut parsed.splits))
        .into_iter()
        .map(|(paragraph, _)| paragraph)
        .filter(|paragraph| paragraph.runs.iter().any(|run| !run.text.is_empty()))
        .collect()
}

pub(super) struct ParagraphProperties {
    pub(super) style: ParagraphStyle,
    pub(super) num_id: Option<String>,
    pub(super) level: Option<u8>,
    pub(super) outline: Option<Option<HeadingLevel>>,
    pub(super) section: Option<SectionProperties>,
    pub(super) mark_deleted: bool,
    pub(super) drop_cap: bool,
    pub(super) indent: Option<u32>,
}

pub(super) fn parse_paragraph_properties(
    reader: &mut Reader<Cursor<&[u8]>>,
) -> Result<ParagraphProperties, SafetyError> {
    let mut style = ParagraphStyle::default();
    let mut num_id = None;
    let mut level = None;
    let mut outline = None;
    let mut section = None;
    let mut mark_deleted = false;
    let mut drop_cap = false;
    let mut indent = None;
    let mut buffer = Vec::new();
    loop {
        match next_event(reader, &mut buffer).map_err(xml_error)? {
            Event::Empty(element) | Event::Start(element)
                if named(element.name().as_ref(), "ind") =>
            {
                let attributes = attributes(&element)?;
                indent = attributes
                    .get("left")
                    .or_else(|| attributes.get("start"))
                    .and_then(|twips| twips.parse().ok());
            }
            Event::Empty(element) | Event::Start(element)
                if named(element.name().as_ref(), "framePr") =>
            {
                drop_cap = matches!(
                    attributes(&element)?.get("dropCap").map(String::as_str),
                    Some("drop" | "margin")
                );
            }
            Event::Start(element) if named(element.name().as_ref(), "rPr") => {
                mark_deleted |= parse_mark_revision(reader)?;
            }
            Event::Empty(element) | Event::Start(element)
                if named(element.name().as_ref(), "pStyle") =>
            {
                let attributes = attributes(&element)?;
                if let Some(value) = attributes.get("val") {
                    style.name = Some(value.clone());
                    style.heading = heading_level(value);
                }
            }
            Event::Start(element) if named(element.name().as_ref(), "numPr") => {}
            Event::Empty(element) | Event::Start(element)
                if named(element.name().as_ref(), "numId") =>
            {
                num_id = attributes(&element)?.get("val").cloned();
            }
            Event::Empty(element) | Event::Start(element)
                if named(element.name().as_ref(), "ilvl") =>
            {
                level = list_level(&attributes(&element)?, "val");
            }
            Event::Empty(element) | Event::Start(element)
                if named(element.name().as_ref(), "outlineLvl") =>
            {
                outline = Some(outline_heading(&attributes(&element)?));
            }
            Event::Empty(element) | Event::Start(element)
                if named(element.name().as_ref(), "jc") =>
            {
                let attributes = attributes(&element)?;
                style.alignment = match attributes.get("val").map(String::as_str) {
                    Some("center") => ParagraphAlignment::Center,
                    Some("right") | Some("end") => ParagraphAlignment::End,
                    Some("both") | Some("distribute") => ParagraphAlignment::Justify,
                    _ => ParagraphAlignment::Start,
                };
            }
            Event::Empty(element) | Event::Start(element)
                if named(element.name().as_ref(), "bidi") =>
            {
                let attributes = attributes(&element)?;
                if enabled(&attributes) {
                    style.direction = TextDirection::RightToLeft;
                }
            }
            Event::Start(element) if named(element.name().as_ref(), "sectPr") => {
                section = Some(parse_section_properties(reader)?);
            }
            Event::End(element) if named(element.name().as_ref(), "pPr") => break,
            Event::Eof => return Err(unclosed("word/document.xml", "paragraph properties")),
            Event::Start(element) => skip_element(reader, element.name().as_ref())?,
            _ => {}
        }
        buffer.clear();
    }
    Ok(ParagraphProperties {
        style,
        num_id,
        level,
        outline,
        section,
        mark_deleted,
        drop_cap,
        indent,
    })
}

pub(super) fn parse_mark_revision(reader: &mut Reader<Cursor<&[u8]>>) -> Result<bool, SafetyError> {
    let mut deleted = false;
    let mut buffer = Vec::new();
    loop {
        match next_event(reader, &mut buffer).map_err(xml_error)? {
            Event::Empty(element) | Event::Start(element)
                if matches!(local_name(element.name().as_ref()), "del" | "moveFrom") =>
            {
                deleted = true;
            }
            Event::End(element) if named(element.name().as_ref(), "rPr") => break,
            Event::Eof => return Err(unclosed("word/document.xml", "paragraph mark properties")),
            Event::Start(element) => skip_element(reader, element.name().as_ref())?,
            _ => {}
        }
        buffer.clear();
    }
    Ok(deleted)
}
