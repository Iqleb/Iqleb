use super::*;

#[derive(Clone, Debug, Default)]
pub(super) struct StyleIndex {
    pub(super) paragraphs: BTreeMap<String, ResolvedParagraphStyle>,
    pub(super) characters: BTreeMap<String, ResolvedCharacterStyle>,
    pub(super) default_paragraph: Option<String>,
    pub(super) default_bold: bool,
    pub(super) default_italic: bool,
    pub(super) paragraph_bold: BTreeMap<String, bool>,
    pub(super) paragraph_italic: BTreeMap<String, bool>,
    pub(super) character_bold: BTreeMap<String, bool>,
    pub(super) character_italic: BTreeMap<String, bool>,
    pub(super) character_other: BTreeMap<String, bool>,
    pub(super) list_num_ids: BTreeMap<String, String>,
    pub(super) list_levels: BTreeMap<String, u8>,
    pub(super) headings: BTreeMap<String, Option<HeadingLevel>>,
    pub(super) numbering: Numbering,
    pub(super) default_symbols: SymbolRunFonts,
    pub(super) paragraph_symbols: SymbolStyles,
    pub(super) character_symbols: SymbolStyles,
}

#[derive(Clone, Debug, Default)]
pub(super) struct SymbolStyles {
    ascii: BTreeMap<String, Option<&'static SymbolFont>>,
    high: BTreeMap<String, Option<&'static SymbolFont>>,
}

impl SymbolStyles {
    fn inherited<S: BasedOn>(
        styles: &BTreeMap<String, S>,
        fonts: impl Fn(&S) -> SymbolRunFonts,
    ) -> Self {
        Self {
            ascii: inherited_style_values(styles, |style| fonts(style).ascii),
            high: inherited_style_values(styles, |style| fonts(style).high),
        }
    }

    fn of(&self, style: Option<&str>) -> SymbolRunFonts {
        SymbolRunFonts {
            ascii: style.and_then(|id| self.ascii.get(id)).copied(),
            high: style.and_then(|id| self.high.get(id)).copied(),
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct StyledRun {
    pub(super) bold: bool,
    pub(super) italic: bool,
    pub(super) symbols: SymbolRunFonts,
}

impl StyleIndex {
    pub(super) fn paragraph_style<'a>(&'a self, style: Option<&'a str>) -> Option<&'a str> {
        style
            .filter(|id| self.paragraphs.contains_key(*id))
            .or(self.default_paragraph.as_deref())
    }

    pub(super) fn styled_run(
        &self,
        paragraph: Option<&str>,
        outline: Option<Option<HeadingLevel>>,
        run: Option<&str>,
    ) -> StyledRun {
        let paragraph = self.paragraph_style(paragraph);
        let heading = match outline {
            Some(level) => level.is_some(),
            None => paragraph
                .and_then(|id| self.headings.get(id))
                .is_some_and(|level| level.is_some()),
        };
        let resolve = |default: bool,
                       paragraphs: &BTreeMap<String, bool>,
                       characters: &BTreeMap<String, bool>| {
            let value = !heading
                && paragraph
                    .and_then(|id| paragraphs.get(id))
                    .copied()
                    .unwrap_or(default);
            match run.and_then(|id| characters.get(id)) {
                Some(true) => !value,
                Some(false) => false,
                None => value,
            }
        };
        StyledRun {
            bold: resolve(
                self.default_bold,
                &self.paragraph_bold,
                &self.character_bold,
            ),
            italic: resolve(
                self.default_italic,
                &self.paragraph_italic,
                &self.character_italic,
            ),
            symbols: self
                .character_symbols
                .of(run)
                .or(self.paragraph_symbols.of(paragraph))
                .or(self.default_symbols),
        }
    }
}

#[derive(Clone, Debug)]
pub(super) struct ResolvedCharacterStyle {
    pub(super) name: String,
    pub(super) based_on: Option<String>,
    pub(super) bold: Option<bool>,
    pub(super) italic: Option<bool>,
    pub(super) symbols: SymbolRunFonts,
    pub(super) other: bool,
}

#[derive(Clone, Debug)]
pub(super) struct ResolvedParagraphStyle {
    pub(super) name: Option<String>,
    pub(super) heading: Option<Option<HeadingLevel>>,
    pub(super) based_on: Option<String>,
    pub(super) num_id: Option<String>,
    pub(super) level: Option<u8>,
    pub(super) bold: Option<bool>,
    pub(super) italic: Option<bool>,
    pub(super) symbols: SymbolRunFonts,
}

#[derive(Clone, Debug, Default)]
pub(super) struct PendingStyle {
    pub(super) kind: String,
    pub(super) id: String,
    pub(super) name: Option<String>,
    pub(super) heading: Option<Option<HeadingLevel>>,
    pub(super) based_on: Option<String>,
    pub(super) num_id: Option<String>,
    pub(super) level: Option<u8>,
    pub(super) bold: Option<bool>,
    pub(super) italic: Option<bool>,
    pub(super) symbols: SymbolRunFonts,
    pub(super) other: bool,
}

pub(super) fn parse_style_index(
    bytes: &[u8],
    control: &WorkControl,
) -> Result<StyleIndex, SafetyError> {
    let mut reader = Reader::from_reader(Cursor::new(bytes));
    let mut index = StyleIndex::default();
    let mut pending = None::<PendingStyle>;
    let mut buffer = Vec::new();
    let mut ignored = 0_usize;
    let mut in_run_properties = false;
    loop {
        control.checkpoint()?;
        match next_event(&mut reader, &mut buffer).map_err(xml_error)? {
            Event::Start(element)
                if ["pPr", "tblPr", "tblStylePr"]
                    .iter()
                    .any(|name| named(element.name().as_ref(), name)) =>
            {
                ignored += 1;
            }
            Event::End(element)
                if ["pPr", "tblPr", "tblStylePr"]
                    .iter()
                    .any(|name| named(element.name().as_ref(), name)) =>
            {
                ignored = ignored.saturating_sub(1);
            }
            Event::Start(element) if named(element.name().as_ref(), "rPr") => {
                in_run_properties = ignored == 0;
            }
            Event::End(element) if named(element.name().as_ref(), "rPr") => {
                in_run_properties = false;
            }
            Event::Start(element)
                if in_run_properties && named(element.name().as_ref(), "rPrChange") =>
            {
                skip_element(&mut reader, element.name().as_ref())?;
            }
            Event::Empty(element) | Event::Start(element) if in_run_properties => {
                let name = element.name();
                if named(name.as_ref(), "b") || named(name.as_ref(), "i") {
                    let value = enabled(&attributes(&element)?);
                    let bold = named(name.as_ref(), "b");
                    match &mut pending {
                        Some(style) if bold => style.bold = Some(value),
                        Some(style) => style.italic = Some(value),
                        None if bold => index.default_bold = value,
                        None => index.default_italic = value,
                    }
                } else if named(name.as_ref(), "rFonts") {
                    let symbols = SymbolRunFonts::from_attributes(&attributes(&element)?);
                    match &mut pending {
                        Some(style) => (style.symbols, style.other) = (symbols, true),
                        None => index.default_symbols = symbols,
                    }
                } else if !["bCs", "iCs"].iter().any(|cs| named(name.as_ref(), cs)) {
                    if let Some(style) = &mut pending {
                        style.other = true;
                    }
                }
            }
            Event::Start(element) if named(element.name().as_ref(), "style") => {
                let attributes = attributes(&element)?;
                let Some(kind) = attributes.get("type") else {
                    return Err(SafetyError::new(
                        SafetyCode::Malformed,
                        "docx-styles",
                        "style has no type",
                    ));
                };
                let Some(id) = attributes.get("styleId") else {
                    return Err(SafetyError::new(
                        SafetyCode::Malformed,
                        "docx-styles",
                        "style has no styleId",
                    ));
                };
                if kind == "paragraph"
                    && matches!(
                        attributes.get("default").map(String::as_str),
                        Some("1" | "true" | "on")
                    )
                {
                    index.default_paragraph = Some(id.clone());
                }
                pending = Some(PendingStyle {
                    kind: kind.clone(),
                    id: id.clone(),
                    ..PendingStyle::default()
                });
            }
            Event::Empty(element) if named(element.name().as_ref(), "name") => {
                if let Some(pending) = &mut pending {
                    pending.name = attributes(&element)?.get("val").cloned();
                }
            }
            Event::Empty(element) | Event::Start(element)
                if named(element.name().as_ref(), "basedOn") =>
            {
                if let Some(pending) = &mut pending {
                    pending.based_on = attributes(&element)?.get("val").cloned();
                }
            }
            Event::Empty(element) | Event::Start(element)
                if named(element.name().as_ref(), "numId") =>
            {
                if let Some(pending) = &mut pending {
                    pending.num_id = attributes(&element)?.get("val").cloned();
                }
            }
            Event::Empty(element) | Event::Start(element)
                if named(element.name().as_ref(), "ilvl") =>
            {
                if let Some(pending) = &mut pending {
                    pending.level = list_level(&attributes(&element)?, "val");
                }
            }
            Event::Start(element) if named(element.name().as_ref(), "pPrChange") => {
                skip_element(&mut reader, element.name().as_ref())?;
            }
            Event::Empty(element) if named(element.name().as_ref(), "outlineLvl") => {
                if let Some(pending) = &mut pending {
                    pending.heading = Some(outline_heading(&attributes(&element)?));
                }
            }
            Event::End(element) if named(element.name().as_ref(), "style") => {
                let Some(pending) = pending.take() else {
                    return Err(SafetyError::new(
                        SafetyCode::Malformed,
                        "docx-styles",
                        "style end element has no opening style",
                    ));
                };
                match pending.kind.as_str() {
                    "paragraph" => {
                        let heading = match pending.heading {
                            Some(outline) => Some(outline.or_else(|| heading_level(&pending.id))),
                            None => heading_level(&pending.id)
                                .or_else(|| pending.name.as_deref().and_then(heading_level))
                                .map(Some),
                        };
                        let name = if pending.id.starts_with("IqlebHeading") {
                            None
                        } else {
                            pending.name.or_else(|| Some(pending.id.clone()))
                        };
                        index.paragraphs.insert(
                            pending.id,
                            ResolvedParagraphStyle {
                                name,
                                heading,
                                based_on: pending.based_on,
                                num_id: pending.num_id,
                                level: pending.level,
                                bold: pending.bold,
                                italic: pending.italic,
                                symbols: pending.symbols,
                            },
                        );
                    }
                    "character" => {
                        index.characters.insert(
                            pending.id.clone(),
                            ResolvedCharacterStyle {
                                name: pending.name.unwrap_or(pending.id),
                                based_on: pending.based_on,
                                bold: pending.bold,
                                italic: pending.italic,
                                symbols: pending.symbols,
                                other: pending.other,
                            },
                        );
                    }
                    _ => {}
                }
            }
            Event::Eof => break,
            _ => {}
        }
        buffer.clear();
    }
    if pending.is_some() {
        return Err(unclosed("word/styles.xml", "style"));
    }
    index.list_num_ids = inherited_style_values(&index.paragraphs, |style| style.num_id.clone());
    index.list_levels = inherited_style_values(&index.paragraphs, |style| style.level);
    index.headings = inherited_style_values(&index.paragraphs, |style| style.heading);
    index.paragraph_bold = inherited_style_values(&index.paragraphs, |style| style.bold);
    index.paragraph_italic = inherited_style_values(&index.paragraphs, |style| style.italic);
    index.character_bold = inherited_style_values(&index.characters, |style| style.bold);
    index.character_italic = inherited_style_values(&index.characters, |style| style.italic);
    index.character_other =
        inherited_style_values(&index.characters, |style| style.other.then_some(true));
    index.paragraph_symbols = SymbolStyles::inherited(&index.paragraphs, |style| style.symbols);
    index.character_symbols = SymbolStyles::inherited(&index.characters, |style| style.symbols);
    Ok(index)
}

pub(super) trait BasedOn {
    fn based_on(&self) -> Option<&str>;
}

impl BasedOn for ResolvedParagraphStyle {
    fn based_on(&self) -> Option<&str> {
        self.based_on.as_deref()
    }
}

impl BasedOn for ResolvedCharacterStyle {
    fn based_on(&self) -> Option<&str> {
        self.based_on.as_deref()
    }
}

pub(super) fn inherited_style_values<S: BasedOn, T: Clone>(
    styles: &BTreeMap<String, S>,
    value: impl Fn(&S) -> Option<T>,
) -> BTreeMap<String, T> {
    let mut resolved = BTreeMap::<&str, Option<T>>::new();
    for start in styles.keys() {
        let mut chain = Vec::new();
        let mut next = Some(start.as_str());
        let inherited = loop {
            let Some(id) = next else { break None };
            if let Some(inherited) = resolved.get(id) {
                break inherited.clone();
            }
            let Some(style) = styles.get(id) else {
                break None;
            };
            resolved.insert(id, None);
            chain.push(id);
            if let Some(inherited) = value(style) {
                break Some(inherited);
            }
            next = style.based_on();
        };
        resolved.extend(chain.into_iter().map(|id| (id, inherited.clone())));
    }
    resolved
        .into_iter()
        .filter_map(|(id, inherited)| Some((id.to_owned(), inherited?)))
        .collect()
}

pub(super) fn apply_style_index(document: &mut Document, index: &StyleIndex) {
    for section in &mut document.sections {
        for block in &mut section.blocks {
            match block {
                DocumentBlock::Paragraph(paragraph) => apply_paragraph_style(paragraph, index),
                DocumentBlock::Table(table) => {
                    for row in &mut table.rows {
                        for cell in &mut row.cells {
                            for paragraph in &mut cell.paragraphs {
                                apply_paragraph_style(paragraph, index);
                            }
                        }
                    }
                }
                DocumentBlock::Image(_) | DocumentBlock::PageBreak => {}
            }
        }
    }
    for header_footer in document.header_footers.values_mut() {
        for paragraph in &mut header_footer.paragraphs {
            apply_paragraph_style(paragraph, index);
        }
    }
}

pub(super) fn apply_paragraph_style(paragraph: &mut Paragraph, index: &StyleIndex) {
    if let Some(id) = paragraph.style.name.as_deref() {
        if let Some(resolved) = index.paragraphs.get(id) {
            paragraph.style.name = resolved.name.clone();
        }
    }
    for run in &mut paragraph.runs {
        if let Some(id) = run.style.name.as_deref() {
            if let Some(style) = index.characters.get(id) {
                let emphasis_only = style.name != "code"
                    && !index.character_other.contains_key(id)
                    && (index.character_bold.contains_key(id)
                        || index.character_italic.contains_key(id));
                run.style.name = (!emphasis_only
                    && (run.link.is_none() || style.name != "Hyperlink"))
                    .then(|| style.name.clone());
            }
        }
    }
}
