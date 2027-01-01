use super::*;

pub(in crate::rich_content::pdf) fn resolved_box(
    value: &[u8],
    objects: &BTreeMap<ObjectId, RawObject<'_>>,
    budget: &mut PdfBudget<'_>,
    control: &WorkControl,
) -> Result<Option<[f64; 4]>, SafetyError> {
    let mut guards = Vec::new();
    let Some(array) = resolved_value(value, objects, budget, control, &mut guards)?
        .and_then(|value| value.strip_prefix(b"["))
        .and_then(|value| value.strip_suffix(b"]"))
        .and_then(|array| std::str::from_utf8(array).ok())
    else {
        return Ok(None);
    };
    let tokens = array.split_ascii_whitespace().take(13).collect::<Vec<_>>();
    let mut values = [0.0; 4];
    let mut position = 0usize;
    for slot in &mut values {
        let Some(token) = tokens.get(position) else {
            return Ok(None);
        };
        position += 1;
        let number = match (tokens.get(position), tokens.get(position + 1)) {
            (Some(generation), Some(&"R")) => {
                position += 2;
                let id = token
                    .parse()
                    .ok()
                    .zip(generation.parse().ok())
                    .map(|(number, generation)| ObjectId { number, generation });
                let Some(id) = id else {
                    return Ok(None);
                };
                let mut element_guards = Vec::new();
                let element = resolve_object(id, objects, budget, control, &mut element_guards)?;
                element
                    .and_then(|element| std::str::from_utf8(element).ok().map(str::trim))
                    .and_then(|element| element.parse::<f64>().ok())
            }
            _ => token.parse::<f64>().ok(),
        };
        match number.filter(|number| number.is_finite()) {
            Some(number) => *slot = number,
            None => return Ok(None),
        }
    }
    Ok((position == tokens.len()).then_some(values))
}

pub(super) fn resolved_value<'a>(
    value: &'a [u8],
    objects: &BTreeMap<ObjectId, RawObject<'a>>,
    budget: &mut PdfBudget<'_>,
    control: &WorkControl,
    guards: &mut Vec<PdfReferenceGuard>,
) -> Result<Option<&'a [u8]>, SafetyError> {
    let value = trim_pdf_whitespace(value);
    match reference_only(value, control)? {
        Some(id) => resolve_object(id, objects, budget, control, guards),
        None => Ok(Some(value)),
    }
}

pub(super) fn resolve_object<'a>(
    mut id: ObjectId,
    objects: &BTreeMap<ObjectId, RawObject<'a>>,
    budget: &mut PdfBudget<'_>,
    control: &WorkControl,
    guards: &mut Vec<PdfReferenceGuard>,
) -> Result<Option<&'a [u8]>, SafetyError> {
    loop {
        guards.push(budget.resolve(PdfObjectRef::new(id.number, id.generation))?);
        let Some(object) = objects.get(&id) else {
            return Ok(None);
        };
        match reference_only(object.dict, control)? {
            Some(next) => id = next,
            None => return Ok(Some(object.dict)),
        }
    }
}

pub(super) fn reference_only(
    value: &[u8],
    control: &WorkControl,
) -> Result<Option<ObjectId>, SafetyError> {
    let mut lexer = Lexer {
        bytes: value,
        position: 0,
    };
    let number = lexer.syntax_token(control)?.and_then(parse_u32);
    let generation = lexer.syntax_token(control)?.and_then(parse_u16);
    let (Some(number), Some(generation), Some(b"R"), None) = (
        number,
        generation,
        lexer.syntax_token(control)?,
        lexer.syntax_token(control)?,
    ) else {
        return Ok(None);
    };
    Ok(Some(ObjectId { number, generation }))
}

pub(in crate::rich_content::pdf) fn numbers_in_array(value: &[u8]) -> Option<[f64; 4]> {
    let array = value.strip_prefix(b"[")?.strip_suffix(b"]")?;
    let mut tokens = std::str::from_utf8(array).ok()?.split_ascii_whitespace();
    let mut values = [0.0; 4];
    for value in &mut values {
        *value = tokens.next()?.parse::<f64>().ok()?;
        if !(*value).is_finite() {
            return None;
        }
    }
    tokens.next().is_none().then_some(values)
}
