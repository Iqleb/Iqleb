use super::*;

const MAX_FORM_DEPTH: usize = 4;

#[allow(clippy::too_many_arguments)]
pub(super) fn parse_form<'a>(
    name: &str,
    id: ObjectId,
    (ctm, matrix): ([f64; 6], Option<[f64; 6]>),
    skewed: bool,
    layers: &mut PageLayers<'a, '_>,
    budget: &mut PdfBudget<'_>,
    control: &WorkControl,
    scope: &mut FormScope<'a>,
    operations: &mut Operations,
) -> Result<(), SafetyError> {
    let object = scope
        .objects
        .get(&id)
        .expect("form id came from the object map");
    match layers.entry_visibility(object.dict, control)? {
        Visibility::Shown => {}
        Visibility::Hidden => {
            operations.hidden += 1;
            return Ok(());
        }
        Visibility::Unknown => operations.unresolved += 1,
    }
    if scope.depth >= MAX_FORM_DEPTH {
        return Err(SafetyError::limit(
            "pdf-content",
            "Form XObject nesting depth",
            scope.depth as u64 + 1,
            MAX_FORM_DEPTH as u64,
        ));
    }
    if skewed {
        return Err(matrix_refusal(format!("a form ({})", printable_name(name))));
    }
    let _guard = budget.resolve(PdfObjectRef::new(id.number, id.generation))?;
    let mut decoded = Vec::new();
    let origin = StreamOrigin {
        object: id.number,
        page: Some(scope.page),
    };
    decode_stream(object, origin, scope.objects, &mut decoded, budget, control)?;
    budget.interpreted(decoded.len() as u64)?;
    let outer_view = operations.drawn.view;
    let (ctm, matrix) = match dictionary_entry(object.dict, b"/Matrix", control)? {
        Some(entry) => {
            let values = form_matrix(entry);
            if let Some(values) = values {
                operations.drawn.view.compose(values);
            }
            let values = values.and_then(|values| compose_transform(&values, ctm));
            let ctm = values.ok_or_else(|| {
                matrix_refusal(format!("a form ({}) with a /Matrix", printable_name(name)))
            })?;
            (ctm, Some(ctm))
        }
        None => (ctm, matrix),
    };
    let resources = dictionary_entry(object.dict, b"/Resources", control)?.or(scope.page_resources);
    let mut fonts = FontDecoder::new(
        resource_category(resources, b"/Font", scope.objects, control)?,
        scope.objects,
        budget.clone(),
        scope.font_cache.clone(),
    );
    let outer_fill = operations.fill;
    let outer_clip = operations.paths.clip;
    let outer_fonts = std::mem::take(&mut operations.fonts);
    let outer_resources = std::mem::replace(&mut scope.resources, resources);
    let outer_form = std::mem::replace(&mut scope.form, printable_name(name));
    scope.depth += 1;
    operations.run_end = None;
    let mut form_layers = layers.within(resources);
    parse_content(
        &decoded,
        ctm,
        matrix,
        &mut fonts,
        &mut form_layers,
        budget,
        control,
        scope,
        operations,
    )?;
    scope.depth -= 1;
    scope.form = outer_form;
    scope.resources = outer_resources;
    operations.run_end = None;
    operations.suppressed = false;
    reject_undecoded_fonts(
        &operations.fonts,
        resources,
        scope.objects,
        scope.font_cache.entries(),
        budget,
        control,
    )?;
    operations.fonts = outer_fonts;
    operations.fill = outer_fill;
    operations.paths.clip = outer_clip;
    operations.drawn.view = outer_view;
    Ok(())
}

fn form_matrix(entry: &[u8]) -> Option<[f64; 6]> {
    let array = entry.strip_prefix(b"[")?.strip_suffix(b"]")?;
    let mut tokens = std::str::from_utf8(array).ok()?.split_ascii_whitespace();
    let mut values = [0.0; 6];
    for value in &mut values {
        *value = tokens
            .next()?
            .parse::<f64>()
            .ok()
            .filter(|value| value.is_finite())?;
    }
    tokens.next().is_none().then_some(values)
}

fn printable_name(name: &str) -> String {
    name.chars()
        .filter(|character| !character.is_control())
        .take(64)
        .collect()
}
