use super::*;

pub(super) struct ParsedHyperlink {
    pub(super) runs: Vec<Run>,
    pub(super) splits: Vec<SplitAt>,
}

pub(super) struct LinkScope<'a> {
    pub(super) link: Option<Link>,
    pub(super) end: &'a str,
}

pub(super) fn parse_hyperlink(
    reader: &mut Reader<Cursor<&[u8]>>,
    part: &str,
    scope: LinkScope,
    relationships: &RelationshipIndex,
    styled: &impl Fn(Option<&str>) -> StyledRun,
    control: &WorkControl,
    warnings: &mut Warnings,
) -> Result<ParsedHyperlink, SafetyError> {
    let mut output = ParsedHyperlink {
        runs: Vec::new(),
        splits: Vec::new(),
    };
    let mut buffer = Vec::new();
    loop {
        control.checkpoint()?;
        match next_event(reader, &mut buffer).map_err(xml_error)? {
            Event::Start(element) if named(element.name().as_ref(), "r") => {
                for parsed in parse_run(
                    reader,
                    part,
                    scope.link.clone(),
                    relationships,
                    styled,
                    control,
                    warnings,
                )? {
                    absorb_splits(&mut output.splits, parsed.splits, output.runs.len());
                    output.runs.push(parsed.run);
                }
            }
            Event::Start(element)
                if scope.end == "fldSimple" && named(element.name().as_ref(), "hyperlink") =>
            {
                let attributes = attributes(&element)?;
                let link = hyperlink(&attributes, part, relationships, warnings)?;
                let inner = parse_hyperlink(
                    reader,
                    part,
                    LinkScope {
                        link,
                        end: "hyperlink",
                    },
                    relationships,
                    styled,
                    control,
                    warnings,
                )?;
                absorb_splits(&mut output.splits, inner.splits, output.runs.len());
                output.runs.extend(inner.runs);
            }
            Event::Start(element) if named(element.name().as_ref(), "oMath") => {
                let text = parse_math(reader, part, "oMath", control, warnings)?;
                if let Some(run) = equation_run(text, scope.link.clone(), styled, part, warnings)? {
                    output.runs.push(run);
                }
            }
            Event::Start(element) if named(element.name().as_ref(), "fldSimple") => {
                let link = scope.link.clone();
                output.runs.extend(parse_simple_symbol_field(
                    reader, part, &element, true, link, styled, warnings,
                )?);
            }
            Event::Empty(element) if named(element.name().as_ref(), "fldSimple") => {
                let link = scope.link.clone();
                if let Some(run) = parse_simple_symbol_field(
                    reader, part, &element, false, link, styled, warnings,
                )? {
                    output.runs.push(run);
                }
            }
            Event::Start(element) if is_transparent(element.name().as_ref()) => {
                note_tracked_changes(warnings, part, element.name().as_ref())?
            }
            Event::Start(element) => {
                warn_unsupported_element(warnings, part, element.name().as_ref())?;
                skip_element(reader, element.name().as_ref())?;
            }
            Event::Empty(element) => warn_empty_element(warnings, part, element.name().as_ref())?,
            Event::End(element) if named(element.name().as_ref(), scope.end) => break,
            Event::Eof => return Err(unclosed(part, "hyperlink")),
            _ => {}
        }
        buffer.clear();
    }
    Ok(output)
}

pub(super) fn hyperlink(
    attributes: &BTreeMap<String, String>,
    part: &str,
    relationships: &RelationshipIndex,
    warnings: &mut Warnings,
) -> Result<Option<Link>, SafetyError> {
    let anchor = attributes.get("anchor");
    if anchor.is_some_and(String::is_empty) {
        return Err(SafetyError::new(
            SafetyCode::Malformed,
            "docx-links",
            "bookmark hyperlink has an empty anchor",
        ));
    }
    let Some(id) = attributes.get("id") else {
        return Ok(anchor.map(|anchor| Link {
            target: format!("#{anchor}"),
            title: attributes.get("tooltip").cloned(),
        }));
    };
    let relationship = relationships.get(part, id).ok_or_else(|| {
        SafetyError::new(
            SafetyCode::Malformed,
            "docx-links",
            "hyperlink references an absent relationship",
        )
    })?;
    require_relationship_type(relationship, "hyperlink", "docx-links")?;
    if relationship.external_hyperlink && relationship.target.is_empty() {
        warn_unsafe_hyperlink(part, warnings)?;
        return Ok(None);
    }
    let target = if relationship.external_hyperlink {
        external_target(&relationship.target, anchor)
    } else {
        format!("#{}", relationship.target)
    };
    Ok(Some(Link {
        target,
        title: attributes.get("tooltip").cloned(),
    }))
}

pub(super) fn warn_unsafe_hyperlink(
    part: &str,
    warnings: &mut Warnings,
) -> Result<(), SafetyError> {
    warnings.warn(
        DiagnosticCode::ExternalResource,
        part,
        "unsafe hyperlink target",
        DiagnosticAction::Omitted,
        FidelityImpact::PartialContent,
        "Only inert http, https, and simple mailto links are retained; link text remains local.",
        DocxReason::UnsafeHyperlink.reason(),
    )
}

pub(super) enum HyperlinkField<'a> {
    Other,
    Unparsable,
    Target {
        target: Option<&'a str>,
        fragment: Option<&'a str>,
    },
}

pub(super) fn field_token<'a>(rest: &mut &'a str) -> Option<Option<(bool, &'a str)>> {
    *rest = rest.trim_start();
    if rest.is_empty() {
        return None;
    }
    if let Some(quoted) = rest.strip_prefix('"') {
        let Some((inner, tail)) = quoted.split_once('"') else {
            return Some(None);
        };
        *rest = tail;
        return Some(Some((true, inner)));
    }
    let (word, tail) = rest.split_at(rest.find(char::is_whitespace).unwrap_or(rest.len()));
    *rest = tail;
    Some(Some((false, word)))
}

pub(super) fn hyperlink_field(instruction: &str) -> HyperlinkField<'_> {
    let instruction = instruction.trim();
    let (keyword, mut rest) = instruction.split_at(
        instruction
            .find(char::is_whitespace)
            .unwrap_or(instruction.len()),
    );
    if !keyword.eq_ignore_ascii_case("HYPERLINK") {
        return HyperlinkField::Other;
    }
    let (mut target, mut fragment) = (None, None);
    while let Some(token) = field_token(&mut rest) {
        match token {
            Some((false, switch)) if switch.starts_with('\\') => match &switch[1..] {
                "l" | "L" => match field_token(&mut rest) {
                    Some(Some((true, name))) if !name.is_empty() => fragment = Some(name),
                    _ => return HyperlinkField::Unparsable,
                },
                "o" | "O" | "t" | "T" => {
                    let mut ahead = rest;
                    if let Some(Some((true, _))) = field_token(&mut ahead) {
                        rest = ahead;
                    }
                }
                _ => {}
            },
            Some((true, "")) | Some((false, _)) | None => return HyperlinkField::Unparsable,
            Some((true, text)) => target = target.or(Some(text)),
        }
    }
    if target.is_none() && fragment.is_none() {
        return HyperlinkField::Unparsable;
    }
    HyperlinkField::Target { target, fragment }
}

pub(super) fn field_hyperlink(
    instruction: &str,
    part: &str,
    warnings: &mut Warnings,
) -> Result<Option<Option<Link>>, SafetyError> {
    let link = |target: String| {
        Ok(Some(Some(Link {
            target,
            title: None,
        })))
    };
    match hyperlink_field(instruction) {
        HyperlinkField::Other => Ok(None),
        HyperlinkField::Target {
            target: None,
            fragment: Some(fragment),
        } => link(format!("#{fragment}")),
        HyperlinkField::Target {
            target: Some(target),
            fragment,
        } if is_inert_hyperlink_target(target) => link(external_target(
            target,
            fragment.map(str::to_owned).as_ref(),
        )),
        HyperlinkField::Target { .. } => {
            warn_unsafe_hyperlink(part, warnings)?;
            Ok(Some(None))
        }
        HyperlinkField::Unparsable => {
            let shown = instruction
                .chars()
                .map(|character| {
                    if character.is_control() {
                        ' '
                    } else {
                        character
                    }
                })
                .take(120)
                .collect::<String>();
            warnings.warn(
                DiagnosticCode::ExternalResource,
                part,
                "hyperlink field without a target",
                DiagnosticAction::Omitted,
                FidelityImpact::PartialContent,
                &format!(
                    "The simple field instruction \"{shown}\" has no readable quoted target; its text was kept without a link."
                ),
                DocxReason::HyperlinkFieldNoTarget
                    .reason()
                    .with("instruction", shown.as_str()),
            )?;
            Ok(Some(None))
        }
    }
}

pub(super) fn external_target(target: &str, anchor: Option<&String>) -> String {
    let Some(anchor) = anchor else {
        return target.to_owned();
    };
    if target.contains('#')
        || anchor.chars().any(|character| {
            character.is_whitespace() || character.is_control() || character == '#'
        })
    {
        return target.to_owned();
    }
    format!("{target}#{anchor}")
}
