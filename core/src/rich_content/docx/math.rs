use super::*;

pub(super) fn equation_run(
    text: String,
    link: Option<Link>,
    styled: &impl Fn(Option<&str>) -> StyledRun,
    part: &str,
    warnings: &mut Warnings,
) -> Result<Option<Run>, SafetyError> {
    if text.is_empty() {
        return Ok(None);
    }
    warnings.fields.note_result();
    warnings.unsupported(
        part,
        "equation",
        DiagnosticAction::Normalized,
        FidelityImpact::Minor,
        "Equations are read as linear text, for example a/b, x^2 and \u{221a}(x); their layout and math formatting are not represented.",
        DocxReason::EquationLinear.reason(),
    )?;
    let StyledRun { bold, italic, .. } = styled(None);
    Ok(Some(Run {
        text,
        link,
        style: TextStyle {
            bold,
            italic,
            ..TextStyle::default()
        },
        image: None,
    }))
}

pub(super) fn parse_display_math(
    reader: &mut Reader<Cursor<&[u8]>>,
    part: &str,
    control: &WorkControl,
    warnings: &mut Warnings,
) -> Result<Vec<String>, SafetyError> {
    let mut equations = Vec::new();
    let mut buffer = Vec::new();
    loop {
        control.checkpoint()?;
        match next_event(reader, &mut buffer).map_err(xml_error)? {
            Event::Start(element) if named(element.name().as_ref(), "oMath") => {
                equations.push(parse_math(reader, part, "oMath", control, warnings)?);
            }
            Event::Start(element) => skip_element(reader, element.name().as_ref())?,
            Event::End(_) => break,
            Event::Eof => return Err(unclosed(part, "equation")),
            _ => {}
        }
        buffer.clear();
    }
    Ok(equations)
}

pub(super) fn parse_math(
    reader: &mut Reader<Cursor<&[u8]>>,
    part: &str,
    name: &str,
    control: &WorkControl,
    warnings: &mut Warnings,
) -> Result<String, SafetyError> {
    let mut properties = BTreeMap::new();
    let mut parts: Vec<(String, String)> = Vec::new();
    let mut buffer = Vec::new();
    loop {
        control.checkpoint()?;
        match next_event(reader, &mut buffer).map_err(xml_error)? {
            Event::Start(element) => {
                let tag = local_name(element.name().as_ref()).to_owned();
                note_tracked_changes(warnings, part, &tag)?;
                if tag.ends_with("Pr") {
                    parse_math_properties(reader, &mut properties)?;
                } else if tag == "t" {
                    let text = read_text(reader, "t")?
                        .replace("\r\n", " ")
                        .replace(['\r', '\n'], " ");
                    parts.push((tag, text));
                } else if matches!(tag.as_str(), "del" | "moveFrom") {
                    skip_element(reader, element.name().as_ref())?;
                } else {
                    let text = parse_math(reader, part, &tag, control, warnings)?;
                    parts.push((tag, text));
                }
            }
            Event::Empty(element) => {
                let tag = local_name(element.name().as_ref()).to_owned();
                if !tag.ends_with("Pr") {
                    parts.push((tag, String::new()));
                }
            }
            Event::End(_) => break,
            Event::Eof => return Err(unclosed(part, "equation")),
            _ => {}
        }
        buffer.clear();
    }
    Ok(render_math(name, &properties, &parts))
}

pub(super) fn parse_math_properties(
    reader: &mut Reader<Cursor<&[u8]>>,
    properties: &mut BTreeMap<String, String>,
) -> Result<(), SafetyError> {
    let mut buffer = Vec::new();
    loop {
        match next_event(reader, &mut buffer).map_err(xml_error)? {
            Event::Start(element) => skip_element(reader, element.name().as_ref())?,
            Event::Empty(element) => {
                let key = local_name(element.name().as_ref()).to_owned();
                if let Some(value) = attributes(&element)?.remove("val") {
                    properties.insert(key, value);
                }
            }
            Event::End(_) => return Ok(()),
            Event::Eof => return Err(unclosed("word/document.xml", "equation properties")),
            _ => {}
        }
        buffer.clear();
    }
}

pub(super) fn render_math(
    name: &str,
    properties: &BTreeMap<String, String>,
    parts: &[(String, String)],
) -> String {
    let part = |key: &str| {
        parts
            .iter()
            .find(|(tag, _)| tag == key)
            .map_or("", |(_, text)| text.as_str())
    };
    let all = |key: &str, separator: &str| {
        parts
            .iter()
            .filter(|(tag, _)| tag == key)
            .map(|(_, text)| text.as_str())
            .collect::<Vec<_>>()
            .join(separator)
    };
    let property =
        |key: &str, default: &'static str| properties.get(key).map_or(default, String::as_str);
    match name {
        "f" => {
            let separator = if property("type", "") == "noBar" {
                " "
            } else {
                "/"
            };
            format!(
                "{}{separator}{}",
                group_math(part("num")),
                group_math(part("den"))
            )
        }
        "sSup" => format!("{}{}", part("e"), script_math('^', part("sup"))),
        "sSub" => format!("{}{}", part("e"), script_math('_', part("sub"))),
        "sSubSup" => format!(
            "{}{}{}",
            part("e"),
            script_math('_', part("sub")),
            script_math('^', part("sup"))
        ),
        "sPre" => format!(
            "{}{}{}",
            script_math('_', part("sub")),
            script_math('^', part("sup")),
            part("e")
        ),
        "limLow" => format!("{}{}", part("e"), script_math('_', part("lim"))),
        "limUpp" => format!("{}{}", part("e"), script_math('^', part("lim"))),
        "rad" => format!("{}\u{221a}({})", group_math(part("deg")), part("e")),
        "nary" => {
            let body = part("e");
            format!(
                "{}{}{}{}{body}",
                property("chr", "\u{222b}"),
                script_math('_', part("sub")),
                script_math('^', part("sup")),
                if body.is_empty() { "" } else { " " }
            )
        }
        "d" => format!(
            "{}{}{}",
            property("begChr", "("),
            all("e", property("sepChr", "|")),
            property("endChr", ")")
        ),
        "m" => all("mr", "; "),
        "mr" => all("e", ", "),
        "eqArr" => all("e", "; "),
        "func" => [part("fName"), part("e")]
            .into_iter()
            .filter(|text| !text.is_empty())
            .collect::<Vec<_>>()
            .join(" "),
        "acc" => format!("{}{}", part("e"), property("chr", "\u{302}")),
        "phant" if matches!(property("show", "1"), "0" | "false" | "off") => String::new(),
        _ => parts.iter().map(|(_, text)| text.as_str()).collect(),
    }
}

pub(super) fn group_math(text: &str) -> String {
    if text.chars().nth(1).is_none() || text.chars().all(|c| c.is_ascii_digit()) {
        text.to_owned()
    } else {
        format!("({text})")
    }
}

pub(super) fn script_math(mark: char, text: &str) -> String {
    if text.is_empty() {
        String::new()
    } else {
        format!("{mark}{}", group_math(text))
    }
}
