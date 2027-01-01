use super::*;

pub(super) struct ParsedRun {
    pub(super) run: Run,
    pub(super) splits: Vec<SplitAt>,
}

pub(super) fn parse_run(
    reader: &mut Reader<Cursor<&[u8]>>,
    part: &str,
    link: Option<Link>,
    relationships: &RelationshipIndex,
    styled: &impl Fn(Option<&str>) -> StyledRun,
    control: &WorkControl,
    warnings: &mut Warnings,
) -> Result<Vec<ParsedRun>, SafetyError> {
    let StyledRun {
        bold,
        italic,
        symbols: mut symbol_fonts,
    } = styled(None);
    let mut run = Run {
        link,
        style: TextStyle {
            bold,
            italic,
            ..TextStyle::default()
        },
        ..Run::default()
    };
    let mut splits = Vec::new();
    let mut parsed = Vec::new();
    let mut hidden = false;
    let hidden_by_field_at_start = warnings.fields.hidden();
    let mut buffer = Vec::new();
    loop {
        control.checkpoint()?;
        let event = next_event(reader, &mut buffer).map_err(xml_error)?;
        if let Event::Start(element) | Event::Empty(element) = &event {
            if is_result_element(element.name().as_ref()) {
                warnings.fields.note_result();
            }
        }
        match event {
            Event::Start(element) if named(element.name().as_ref(), "rPr") => {
                let properties = parse_run_properties(reader)?;
                let styled = styled(properties.style.name.as_deref());
                (run.style, hidden) = (properties.style, properties.hidden);
                symbol_fonts = properties.symbol_fonts.or(styled.symbols);
                run.style.bold = properties.bold.unwrap_or(styled.bold);
                run.style.italic = properties.italic.unwrap_or(styled.italic);
                if properties.script {
                    warnings.unsupported(
                        part,
                        "script formatting",
                        DiagnosticAction::Normalized,
                        FidelityImpact::Minor,
                        "Superscript and subscript are retained as plain text because the canonical model has no matching capability.",
                        DocxReason::ScriptFormatting.reason(),
                    )?;
                }
            }
            Event::Start(element) if named(element.name().as_ref(), "t") => {
                let text = read_text(reader, "t")?
                    .replace("\r\n", " ")
                    .replace(['\r', '\n'], " ");
                if !text.is_empty() {
                    warnings.fields.note_result();
                }
                if symbol_fonts.any() && !hidden && !warnings.fields.hidden() {
                    let decoded = symbol_fonts.decode(&text, part, warnings)?;
                    if decoded != text {
                        run.style.font_family = None;
                    }
                    run.text.push_str(&decoded);
                } else {
                    run.text.push_str(&text);
                }
            }
            Event::Empty(element)
                if named(element.name().as_ref(), "rPr") || named(element.name().as_ref(), "t") => {
            }
            Event::Empty(element)
                if named(element.name().as_ref(), "tab")
                    || named(element.name().as_ref(), "ptab") =>
            {
                run.text.push('\t');
            }
            Event::Empty(element) if named(element.name().as_ref(), "br") => {
                let attributes = attributes(&element)?;
                if attributes.get("type").map(String::as_str) == Some("page") {
                    splits.push(SplitAt {
                        run: 0,
                        offset: run.text.len(),
                        kind: SplitKind::PageBreak,
                    });
                } else {
                    run.text.push('\n');
                }
            }
            Event::Empty(element)
                if NoteKind::from_reference(element.name().as_ref()).is_some() =>
            {
                let kind = NoteKind::from_reference(element.name().as_ref());
                let attributes = attributes(&element)?;
                match kind.zip(attributes.get("id")) {
                    Some((kind, id)) => {
                        let mark = warnings.notes.mark(kind, id)?;
                        run.text.push_str(&format!("[{mark}]"));
                    }
                    None => warn_unsupported_element(warnings, part, element.name().as_ref())?,
                }
            }
            Event::Empty(element) if named(element.name().as_ref(), "cr") => run.text.push('\n'),
            Event::Empty(element) if named(element.name().as_ref(), "noBreakHyphen") => {
                run.text.push('\u{2011}');
            }
            Event::Empty(element) if named(element.name().as_ref(), "sym") => {
                let attributes = attributes(&element)?;
                let font = attributes.get("font").map_or("", String::as_str);
                let code = attributes.get("char").map_or("", String::as_str);
                match symbol_character(font, code) {
                    Some(character) => run.text.push(character),
                    None => warnings.unmapped_symbol(part, font, code)?,
                }
            }
            Event::Start(element) if named(element.name().as_ref(), "AlternateContent") => {
                if !enter_alternate(reader, part)? {
                    warn_unsupported_element(warnings, part, element.name().as_ref())?;
                }
            }
            Event::Start(element) if named(element.name().as_ref(), "drawing") => {
                let mut drawing = parse_drawing(reader, part)?;
                if drawing.grouped {
                    let found = drawing.images.len();
                    drawing
                        .images
                        .retain(|image| relationship_for_image(image, relationships).is_ok());
                    drawing.omitted |= drawing.images.len() < found;
                }
                if drawing
                    .images
                    .iter()
                    .any(|image| !image.inline_layout || image.size.is_none())
                {
                    warnings.unsupported(
                        part,
                        "drawing layout",
                        DiagnosticAction::Normalized,
                        FidelityImpact::Minor,
                        "The embedded image was retained, but Word-specific drawing geometry and wrapping were not represented.",
                        DocxReason::DrawingLayout.reason(),
                    )?;
                }
                if drawing.omitted {
                    warnings.unsupported(
                        part,
                        "drawing",
                        DiagnosticAction::Omitted,
                        FidelityImpact::PartialContent,
                        "A drawing without a local embedded image was omitted.",
                        DocxReason::DrawingOmitted.reason(),
                    )?;
                }
                splits.extend(drawing.images.into_iter().map(|image| SplitAt {
                    run: 0,
                    offset: run.text.len(),
                    kind: SplitKind::Image(image),
                }));
            }
            Event::Start(element)
                if named(element.name().as_ref(), "Choice")
                    || named(element.name().as_ref(), "Fallback") =>
            {
                skip_element(reader, element.name().as_ref())?;
            }
            Event::Start(element) if named(element.name().as_ref(), "ruby") => {
                parsed.push(ParsedRun {
                    run: Run {
                        text: std::mem::take(&mut run.text),
                        ..run.clone()
                    },
                    splits: std::mem::take(&mut splits),
                });
                parsed.extend(parse_ruby(
                    reader,
                    part,
                    run.link.clone(),
                    relationships,
                    styled,
                    control,
                    warnings,
                )?);
            }
            Event::Empty(element)
                if named(element.name().as_ref(), "Choice")
                    || named(element.name().as_ref(), "Fallback") => {}
            Event::Empty(element) if named(element.name().as_ref(), "fldChar") => {
                apply_field_char(part, &element, &mut run, hidden, warnings)?;
            }
            Event::Start(element) if named(element.name().as_ref(), "fldChar") => {
                apply_field_char(part, &element, &mut run, hidden, warnings)?;
                skip_element(reader, element.name().as_ref())?;
            }
            Event::Start(element) if named(element.name().as_ref(), "instrText") => {
                warn_unsupported_element(warnings, part, element.name().as_ref())?;
                let instruction = read_text(reader, "instrText")?;
                warnings.fields.read_instruction(&instruction);
                if hidden {
                    warnings.fields.hide();
                }
            }
            Event::Start(element) if is_unsupported_run_element(element.name().as_ref()) => {
                warn_unsupported_element(warnings, part, element.name().as_ref())?;
                skip_element(reader, element.name().as_ref())?;
            }
            Event::Start(element) => {
                warn_unsupported_element(warnings, part, element.name().as_ref())?;
                skip_element(reader, element.name().as_ref())?;
            }
            Event::Empty(element) => {
                warn_unsupported_element(warnings, part, element.name().as_ref())?;
            }
            Event::End(element) if named(element.name().as_ref(), "r") => break,
            Event::Eof => return Err(unclosed(part, "run")),
            _ => {}
        }
        buffer.clear();
    }
    if hidden || (hidden_by_field_at_start && warnings.fields.hidden()) {
        run.text.clear();
        splits.retain(|at| matches!(at.kind, SplitKind::PageBreak));
        for at in &mut splits {
            at.offset = 0;
        }
    }
    if hidden {
        warn_hidden_text(part, warnings)?;
    }
    let ruby = !parsed.is_empty();
    parsed.push(ParsedRun { run, splits });
    if ruby {
        parsed.retain(|kept| !kept.run.text.is_empty() || !kept.splits.is_empty());
    }
    Ok(parsed)
}

fn warn_hidden_text(part: &str, warnings: &mut Warnings) -> Result<(), SafetyError> {
    warnings.unsupported(
        part,
        "hidden text",
        DiagnosticAction::Omitted,
        FidelityImpact::PartialContent,
        "Text formatted as hidden in Word was omitted.",
        DocxReason::HiddenText.reason(),
    )
}

pub(super) fn apply_field_char(
    part: &str,
    element: &BytesStart<'_>,
    run: &mut Run,
    hidden: bool,
    warnings: &mut Warnings,
) -> Result<(), SafetyError> {
    let attributes = attributes(element)?;
    let ended = warnings
        .fields
        .apply(attributes.get("fldCharType").map_or("", String::as_str));
    if hidden {
        warnings.fields.hide();
    }
    if let Some(ended) = ended {
        if let Some(field) = symbol_field(&ended.instruction) {
            write_symbol_field(&field, ended.hidden, part, run, warnings)?;
        }
    }
    warn_unsupported_element(warnings, part, element.name().as_ref())
}

fn symbol_field(instruction: &str) -> Option<SymbolField> {
    SymbolField::parse(instruction, |byte| Charset::Windows1252.decode(byte))
}

fn write_symbol_field(
    field: &SymbolField,
    hidden: bool,
    part: &str,
    run: &mut Run,
    warnings: &mut Warnings,
) -> Result<(), SafetyError> {
    if warnings.fields.hidden() {
        return Ok(());
    }
    warnings.fields.note_result();
    if hidden {
        return warn_hidden_text(part, warnings);
    }
    match field.character {
        Some(character) => {
            run.style.font_family = None;
            run.text.push(character);
        }
        None => warnings.unmapped_symbol_field(part, field)?,
    }
    Ok(())
}

pub(super) fn parse_simple_symbol_field(
    reader: &mut Reader<Cursor<&[u8]>>,
    part: &str,
    element: &BytesStart<'_>,
    open: bool,
    link: Option<Link>,
    styled: &impl Fn(Option<&str>) -> StyledRun,
    warnings: &mut Warnings,
) -> Result<Option<Run>, SafetyError> {
    let attributes = attributes(element)?;
    let Some(field) = attributes
        .get("instr")
        .and_then(|instruction| symbol_field(instruction))
    else {
        return Ok(None);
    };
    let mut content = EmptyContent::default();
    if open {
        let Some(empty) = scan_simple_field(reader.clone())? else {
            return Ok(None);
        };
        content = empty;
        skip_element(reader, element.name().as_ref())?;
    }
    if content.tracked {
        note_tracked_changes(warnings, part, "del")?;
    }
    let StyledRun { bold, italic, .. } = styled(None);
    let mut run = Run {
        link,
        style: TextStyle {
            bold,
            italic,
            ..TextStyle::default()
        },
        ..Run::default()
    };
    write_symbol_field(&field, content.hidden, part, &mut run, warnings)?;
    Ok(Some(run))
}

const RESULT_ELEMENTS: [&str; 12] = [
    "br",
    "cr",
    "drawing",
    "endnoteReference",
    "footnoteReference",
    "noBreakHyphen",
    "object",
    "oMath",
    "pict",
    "ptab",
    "sym",
    "tab",
];
const MAX_SCANNED_SIMPLE_FIELDS: usize = 8;

#[derive(Default)]
struct EmptyContent {
    tracked: bool,
    hidden: bool,
}

fn is_result_element(name: &str) -> bool {
    RESULT_ELEMENTS.iter().any(|content| named(name, content))
}

fn scan_simple_field(
    mut ahead: Reader<Cursor<&[u8]>>,
) -> Result<Option<EmptyContent>, SafetyError> {
    let holds = |name: &str| is_result_element(name) || named(name, "fldChar");
    let mut content = EmptyContent::default();
    let mut nested = 0;
    let mut buffer = Vec::new();
    loop {
        match next_event(&mut ahead, &mut buffer).map_err(xml_error)? {
            Event::Start(element)
                if named(element.name().as_ref(), "del")
                    || named(element.name().as_ref(), "moveFrom") =>
            {
                content.tracked = true;
                skip_element(&mut ahead, element.name().as_ref())?;
            }
            Event::Start(element) if named(element.name().as_ref(), "rPrChange") => {
                skip_element(&mut ahead, element.name().as_ref())?;
            }
            Event::Start(element) | Event::Empty(element)
                if named(element.name().as_ref(), "vanish") =>
            {
                content.hidden |= enabled(&attributes(&element)?);
            }
            Event::Start(element) if named(element.name().as_ref(), "fldSimple") => {
                if nested == MAX_SCANNED_SIMPLE_FIELDS {
                    return Ok(None);
                }
                nested += 1;
            }
            Event::Start(element)
                if named(element.name().as_ref(), "t") || holds(element.name().as_ref()) =>
            {
                return Ok(None);
            }
            Event::Empty(element) if holds(element.name().as_ref()) => return Ok(None),
            Event::End(element) if named(element.name().as_ref(), "fldSimple") => {
                if nested == 0 {
                    return Ok(Some(content));
                }
                nested -= 1;
            }
            Event::Eof => return Ok(None),
            _ => {}
        }
        buffer.clear();
    }
}

pub(super) fn parse_ruby(
    reader: &mut Reader<Cursor<&[u8]>>,
    part: &str,
    link: Option<Link>,
    relationships: &RelationshipIndex,
    styled: &impl Fn(Option<&str>) -> StyledRun,
    control: &WorkControl,
    warnings: &mut Warnings,
) -> Result<Vec<ParsedRun>, SafetyError> {
    let mut parsed = Vec::new();
    let mut buffer = Vec::new();
    loop {
        control.checkpoint()?;
        match next_event(reader, &mut buffer).map_err(xml_error)? {
            Event::Start(element) if named(element.name().as_ref(), "rt") => {
                warnings.unsupported(
                    part,
                    "ruby",
                    DiagnosticAction::Omitted,
                    FidelityImpact::PartialContent,
                    "The phonetic guide text of a ruby annotation was omitted; its base text was kept.",
                    DocxReason::RubyGuide.reason(),
                )?;
                skip_element(reader, element.name().as_ref())?;
            }
            Event::Start(element) if named(element.name().as_ref(), "rubyPr") => {
                skip_element(reader, element.name().as_ref())?;
            }
            Event::Start(element) if named(element.name().as_ref(), "r") => {
                parsed.extend(parse_run(
                    reader,
                    part,
                    link.clone(),
                    relationships,
                    styled,
                    control,
                    warnings,
                )?);
            }
            Event::Start(element) if is_transparent(element.name().as_ref()) => {
                note_tracked_changes(warnings, part, element.name().as_ref())?
            }
            Event::Start(element) if named(element.name().as_ref(), "rubyBase") => {}
            Event::Start(element) => {
                warn_unsupported_element(warnings, part, element.name().as_ref())?;
                skip_element(reader, element.name().as_ref())?;
            }
            Event::Empty(element)
                if named(element.name().as_ref(), "rt")
                    || named(element.name().as_ref(), "rubyPr")
                    || named(element.name().as_ref(), "rubyBase") => {}
            Event::Empty(element) => {
                warn_unsupported_element(warnings, part, element.name().as_ref())?;
            }
            Event::End(element) if named(element.name().as_ref(), "ruby") => break,
            Event::Eof => return Err(unclosed(part, "ruby")),
            _ => {}
        }
        buffer.clear();
    }
    Ok(parsed)
}

pub(super) fn enter_alternate(
    reader: &mut Reader<Cursor<&[u8]>>,
    part: &str,
) -> Result<bool, SafetyError> {
    let mut buffer = Vec::new();
    loop {
        match next_event(reader, &mut buffer).map_err(xml_error)? {
            Event::Start(element) | Event::Empty(element)
                if named(element.name().as_ref(), "Fallback") =>
            {
                return Ok(true);
            }
            Event::Start(element)
                if named(element.name().as_ref(), "Choice")
                    && attributes(&element)?.get("Requires").map(String::as_str) == Some("wpg") =>
            {
                return Ok(true);
            }
            Event::Start(element) => skip_element(reader, element.name().as_ref())?,
            Event::End(element) if named(element.name().as_ref(), "AlternateContent") => {
                return Ok(false);
            }
            Event::Eof => return Err(unclosed(part, "alternate content")),
            _ => {}
        }
        buffer.clear();
    }
}

pub(super) struct RunProperties {
    pub(super) style: TextStyle,
    pub(super) bold: Option<bool>,
    pub(super) italic: Option<bool>,
    pub(super) hidden: bool,
    pub(super) script: bool,
    pub(super) symbol_fonts: SymbolRunFonts,
}

pub(super) fn parse_run_properties(
    reader: &mut Reader<Cursor<&[u8]>>,
) -> Result<RunProperties, SafetyError> {
    let mut style = TextStyle::default();
    let mut bold = None;
    let mut italic = None;
    let mut hidden = false;
    let mut script = false;
    let mut symbol_fonts = SymbolRunFonts::default();
    let mut buffer = Vec::new();
    loop {
        match next_event(reader, &mut buffer).map_err(xml_error)? {
            Event::Empty(element) | Event::Start(element)
                if named(element.name().as_ref(), "b") =>
            {
                bold = Some(enabled(&attributes(&element)?));
            }
            Event::Empty(element) | Event::Start(element)
                if named(element.name().as_ref(), "i") =>
            {
                italic = Some(enabled(&attributes(&element)?));
            }
            Event::Empty(element) | Event::Start(element)
                if named(element.name().as_ref(), "u") =>
            {
                let attributes = attributes(&element)?;
                style.underline = attributes
                    .get("val")
                    .map(String::as_str)
                    .is_none_or(|value| value != "none");
            }
            Event::Empty(element) | Event::Start(element)
                if named(element.name().as_ref(), "rFonts") =>
            {
                let attributes = attributes(&element)?;
                symbol_fonts = SymbolRunFonts::from_attributes(&attributes);
                style.font_family = attributes
                    .get("ascii")
                    .or_else(|| attributes.get("hAnsi"))
                    .or_else(|| attributes.get("cs"))
                    .cloned();
            }
            Event::Empty(element) | Event::Start(element)
                if named(element.name().as_ref(), "sz") =>
            {
                let attributes = attributes(&element)?;
                style.font_size_half_points =
                    attributes.get("val").and_then(|value| value.parse().ok());
            }
            Event::Empty(element) | Event::Start(element)
                if named(element.name().as_ref(), "color") =>
            {
                let attributes = attributes(&element)?;
                style.color = attributes.get("val").and_then(|value| parse_rgb(value));
            }
            Event::Empty(element) | Event::Start(element)
                if named(element.name().as_ref(), "rStyle") =>
            {
                let attributes = attributes(&element)?;
                style.name = attributes.get("val").cloned();
            }
            Event::Empty(element) | Event::Start(element)
                if named(element.name().as_ref(), "vertAlign") =>
            {
                let attributes = attributes(&element)?;
                script |= matches!(
                    attributes.get("val").map(String::as_str),
                    Some("superscript" | "subscript")
                );
            }
            Event::Empty(element) | Event::Start(element)
                if named(element.name().as_ref(), "strike")
                    || named(element.name().as_ref(), "dstrike") =>
            {
                style.strikethrough |= enabled(&attributes(&element)?);
            }
            Event::Empty(element) | Event::Start(element)
                if named(element.name().as_ref(), "vanish") =>
            {
                hidden = enabled(&attributes(&element)?);
            }
            Event::Empty(element) | Event::Start(element)
                if named(element.name().as_ref(), "rtl") =>
            {
                if enabled(&attributes(&element)?) {
                    style.direction = Some(TextDirection::RightToLeft);
                }
            }
            Event::End(element) if named(element.name().as_ref(), "rPr") => break,
            Event::Eof => return Err(unclosed("word/document.xml", "run properties")),
            Event::Start(element) => skip_element(reader, element.name().as_ref())?,
            _ => {}
        }
        buffer.clear();
    }
    Ok(RunProperties {
        style,
        bold,
        italic,
        hidden,
        script,
        symbol_fonts,
    })
}
