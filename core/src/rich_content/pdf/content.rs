use super::*;

mod color;
mod drawn;
mod form;
mod matrix;
mod operations;
mod paths;
mod text;

pub(super) use self::color::NamedSpaces;
use self::color::{device_space, Fill, Space};
use self::drawn::Drawn;
use self::form::parse_form;
use self::matrix::{compose_transform, matrix_refusal};
pub(super) use self::operations::{
    Extent, Face, FaceSpan, ImageSource, ImageUse, LinkSpan, Operations, TextItem, Token,
};
use self::operations::{FormScope, TextPlacement, TextSpacing};
use self::paths::Paths;
pub(super) use self::paths::{Rule, RuleAxis};
#[cfg(test)]
pub(super) use self::paths::{COLLECTED_RULES, MAX_PAGE_RULES, RULE_STEPS};
use self::text::{numeric_operands, push_text};
pub(super) use self::text::{reserve_literal_byte, EXTENT_BYTES, MAX_PAGE_EXTENTS};

const MAX_CONTENT_TOKENS: usize = 200_000;
pub(super) const MAX_MARKED_CONTENT_DEPTH: usize = 64;

fn marked_content_depth_refusal() -> SafetyError {
    SafetyError::limit(
        "pdf-content",
        "marked-content depth",
        MAX_MARKED_CONTENT_DEPTH as u64 + 1,
        MAX_MARKED_CONTENT_DEPTH as u64,
    )
    .with_detail("page content nests marked-content sections deeper than supported")
}

fn restore_bracket(text: &str, actual: Option<char>) -> String {
    match actual {
        Some(bracket) if text.chars().eq([mirror(bracket)]) => bracket.to_string(),
        _ => text.to_string(),
    }
}

fn current_face(
    operations: &Operations,
    fonts: &mut FontDecoder<'_, '_>,
    font_name: Option<&str>,
    control: &WorkControl,
) -> Result<Option<Face>, SafetyError> {
    if !operations.positioned {
        return Ok(None);
    }
    let mut face = fonts.face(font_name, control)?;
    face.color = operations.fill.color;
    Ok(Some(face))
}

pub(super) fn parse_page<'a>(
    decoded: &[u8],
    resources: Option<&'a [u8]>,
    canvas: CanvasSize,
    origin: [f64; 2],
    keep_invisible: bool,
    assembly: &mut PdfAssembly<'a, '_>,
) -> Result<Operations, SafetyError> {
    let positioned = assembly.positioned;
    let font_cache = Rc::new(FontCache::new(assembly.font_entries.clone()));
    let mut fonts = FontDecoder::new(
        resource_category(resources, b"/Font", assembly.objects, assembly.control)?,
        assembly.objects,
        assembly.budget.clone(),
        font_cache.clone(),
    );
    let mut layers = PageLayers::new(&mut assembly.optional, resources);
    let mut operations = Operations {
        keep_invisible,
        positioned,
        extent_budget: if assembly.link_extents {
            MAX_PAGE_EXTENTS
        } else {
            0
        },
        ..Operations::default()
    };
    let start = [1.0, 0.0, 0.0, 1.0, -origin[0], -origin[1]];
    operations.drawn.view.compose(start);
    let mut scope = FormScope {
        objects: assembly.objects,
        canvas,
        page: assembly.page,
        page_resources: resources,
        resources,
        form: String::new(),
        depth: 0,
        tokens: 0,
        font_cache,
        xobject_names: assembly.xobject_names.clone(),
        named_spaces: assembly.named_spaces.clone(),
    };
    parse_content(
        decoded,
        start,
        None,
        &mut fonts,
        &mut layers,
        &mut assembly.budget,
        assembly.control,
        &mut scope,
        &mut operations,
    )?;
    Ok(operations)
}

#[allow(clippy::too_many_arguments)]
fn parse_content<'a>(
    bytes: &[u8],
    start: [f64; 6],
    start_matrix: Option<[f64; 6]>,
    fonts: &mut FontDecoder<'_, '_>,
    layers: &mut PageLayers<'a, '_>,
    budget: &mut PdfBudget<'_>,
    control: &WorkControl,
    scope: &mut FormScope<'a>,
    operations: &mut Operations,
) -> Result<(), SafetyError> {
    let canvas = scope.canvas;
    let mut lexer = Lexer { bytes, position: 0 };
    let mut operands = Vec::new();
    let mut xobject_ids: Option<Rc<BTreeMap<String, ObjectId>>> = None;
    let mut in_text = false;
    let mut text_x = 0.0;
    let mut text_y = 0.0;
    let mut line_x = 0.0;
    let mut line_y = 0.0;
    let mut font_size = 12.0;
    let mut font_name: Option<String> = None;
    let mut text_scale_x = 1.0;
    let mut text_scale_y = 1.0;
    let mut spacing = TextSpacing::default();
    let mut ctm = start;
    let mut matrix = start_matrix;
    let mut skewed = false;
    let mut matrix_stack = Vec::new();
    let mut inline_scan = InlineScan::default();
    let mut marked_depth = 0u32;
    let mut marked_ids: Vec<Option<u32>> = Vec::new();
    let mut marked_brackets: Vec<Option<char>> = Vec::new();
    let mut hidden_at = None;
    let mut render_mode = 0u8;
    while let Some(token) = lexer.next(budget, control, 0)? {
        control.checkpoint()?;
        scope.tokens += 1;
        if scope.tokens > MAX_CONTENT_TOKENS {
            return Err(SafetyError::limit(
                "pdf-content",
                "content tokens",
                scope.tokens as u64,
                MAX_CONTENT_TOKENS as u64,
            )
            .with_detail(format!(
                "page {} has more than 200,000 content tokens (operands and operators)",
                budget.current_page()
            )));
        }
        match token {
            Token::Operator(operator) => {
                let has_properties = operands
                    .iter()
                    .any(|operand| matches!(operand, Token::Properties(..)));
                if has_properties
                    && !(operator == "BDC"
                        && matches!(operands.as_slice(), [Token::Name(_), Token::Properties(..)]))
                {
                    return Err(marked_properties_refusal(&format!(
                        "a dictionary before {operator}"
                    )));
                }
                let invisible = matches!(render_mode, 3 | 7) && !operations.keep_invisible;
                if in_text && !invisible && matches!(operator.as_str(), "Tj" | "TJ" | "'" | "\"") {
                    operations.fonts.extend(font_name.clone());
                }
                operations.drawn.handle(
                    &operator,
                    &operands,
                    canvas,
                    operations.fill.is_white(),
                    !operations.suppressed,
                );
                operations.paths.handle(
                    &operator,
                    &operands,
                    ctm,
                    skewed,
                    !operations.suppressed,
                    budget,
                    canvas,
                )?;
                match operator.as_str() {
                    "BT" => {
                        in_text = true;
                        text_x = 0.0;
                        text_y = 0.0;
                        line_x = 0.0;
                        line_y = 0.0;
                        text_scale_x = 1.0;
                        text_scale_y = 1.0;
                        operations.repositioned = true;
                    }
                    "ET" => in_text = false,
                    "Tc" => spacing.character = numeric_operands(&operands, 1)?[0],
                    "Tw" => spacing.word = numeric_operands(&operands, 1)?[0],
                    "Tr" => {
                        let mode = numeric_operands(&operands, 1)?[0];
                        if !(0.0..=7.0).contains(&mode) || mode.fract() != 0.0 {
                            return Err(unsupported(format!(
                                "PDF text rendering mode {mode} is outside the bounded subset"
                            )));
                        }
                        render_mode = mode as u8;
                    }
                    "TL" => spacing.leading = numeric_operands(&operands, 1)?[0],
                    "Tz" => {
                        let percent = numeric_operands(&operands, 1)?[0];
                        if percent <= 0.0 {
                            return Err(unsupported(
                                "PDF horizontal scaling is outside the bounded subset",
                            ));
                        }
                        spacing.scale = percent / 100.0;
                    }
                    "Tf" => {
                        if let Some(Token::Name(name)) = operands.first() {
                            font_name = Some(name.clone());
                        }
                        if let Some(Token::Number(size)) = operands.last() {
                            if size.is_finite() && *size >= 0.0 && *size <= 1_000.0 {
                                font_size = *size;
                            } else {
                                return Err(unsupported(format!(
                                    "PDF font size {size} is outside the bounded subset"
                                )));
                            }
                        }
                    }
                    "Td" | "TD" => {
                        let values = numeric_operands(&operands, 2)?;
                        if operator == "TD" {
                            spacing.leading = -values[1];
                        }
                        line_x += values[0] * text_scale_x;
                        line_y += values[1] * text_scale_y;
                        text_x = line_x;
                        text_y = line_y;
                        operations.repositioned = true;
                    }
                    "Tm" => {
                        let values = numeric_operands(&operands, 6)?;
                        if values[1] != 0.0 {
                            return Err(unsupported(
                                "text drawn with a rotated or skewed text matrix is not supported",
                            ));
                        }
                        text_scale_x = values[0];
                        text_scale_y = values[3];
                        line_x = values[4];
                        line_y = values[5];
                        text_x = line_x;
                        text_y = line_y;
                        operations.repositioned = true;
                    }
                    "T*" => {
                        line_y -= spacing.leading * text_scale_y;
                        text_x = line_x;
                        text_y = line_y;
                        operations.repositioned = true;
                    }
                    "Tj" => {
                        if in_text {
                            if let Some(Token::Text(text, hex)) = operands.last() {
                                let advance_em = spacing.advance_em(
                                    fonts.advance(font_name.as_deref(), text, control)?,
                                    text,
                                    font_size,
                                );
                                if invisible {
                                    operations.omit_invisible(text);
                                } else {
                                    let decoded =
                                        fonts.decode(font_name.as_deref(), text, *hex, control)?;
                                    let text = restore_bracket(
                                        &decoded,
                                        marked_brackets.last().copied().flatten(),
                                    );
                                    let text = text.as_str();
                                    let face = current_face(
                                        operations,
                                        fonts,
                                        font_name.as_deref(),
                                        control,
                                    )?;
                                    push_text(
                                        operations,
                                        budget,
                                        text,
                                        text_x,
                                        text_y,
                                        TextPlacement {
                                            ctm,
                                            skewed,
                                            scale_x: text_scale_x,
                                            scale_y: text_scale_y,
                                            font_size,
                                            advance_em,
                                            tail_em: spacing.tail_em(font_size),
                                            face: face.as_ref(),
                                        },
                                        canvas,
                                    )?;
                                }
                                text_x += advance_em / 1_000.0 * font_size * text_scale_x;
                            }
                        }
                    }
                    "TJ" => {
                        if in_text {
                            if let Some(Token::Array(items)) = operands.last() {
                                for item in items {
                                    control.checkpoint()?;
                                    match item {
                                        Token::Text(text, hex) => {
                                            let advance_em = spacing.advance_em(
                                                fonts.advance(
                                                    font_name.as_deref(),
                                                    text,
                                                    control,
                                                )?,
                                                text,
                                                font_size,
                                            );
                                            if invisible {
                                                operations.omit_invisible(text);
                                            } else {
                                                let decoded = fonts.decode(
                                                    font_name.as_deref(),
                                                    text,
                                                    *hex,
                                                    control,
                                                )?;
                                                let text = restore_bracket(
                                                    &decoded,
                                                    marked_brackets.last().copied().flatten(),
                                                );
                                                let text = text.as_str();
                                                let face = current_face(
                                                    operations,
                                                    fonts,
                                                    font_name.as_deref(),
                                                    control,
                                                )?;
                                                push_text(
                                                    operations,
                                                    budget,
                                                    text,
                                                    text_x,
                                                    text_y,
                                                    TextPlacement {
                                                        ctm,
                                                        skewed,
                                                        scale_x: text_scale_x,
                                                        scale_y: text_scale_y,
                                                        font_size,
                                                        advance_em,
                                                        tail_em: spacing.tail_em(font_size),
                                                        face: face.as_ref(),
                                                    },
                                                    canvas,
                                                )?;
                                            }
                                            text_x +=
                                                advance_em / 1_000.0 * font_size * text_scale_x;
                                        }
                                        Token::Number(adjustment) if adjustment.is_finite() => {
                                            text_x -= adjustment * font_size / 1_000.0
                                                * spacing.scale
                                                * text_scale_x;
                                        }
                                        Token::Number(_) => {
                                            return Err(malformed(
                                                "PDF operator has an invalid numeric operand",
                                            ));
                                        }
                                        _ => {}
                                    }
                                }
                            }
                        }
                    }
                    "'" | "\"" => {
                        if in_text {
                            if operator == "\"" {
                                let values = numeric_operands(
                                    &operands[..operands.len().saturating_sub(1)],
                                    2,
                                )?;
                                spacing.word = values[0];
                                spacing.character = values[1];
                            }
                            line_y -= spacing.leading * text_scale_y;
                            text_x = line_x;
                            text_y = line_y;
                            operations.run_end = None;
                            operations.repositioned = false;
                            if let Some(Token::Text(text, hex)) = operands.last() {
                                let advance_em = spacing.advance_em(
                                    fonts.advance(font_name.as_deref(), text, control)?,
                                    text,
                                    font_size,
                                );
                                if invisible {
                                    operations.omit_invisible(text);
                                } else {
                                    let decoded =
                                        fonts.decode(font_name.as_deref(), text, *hex, control)?;
                                    let text = restore_bracket(
                                        &decoded,
                                        marked_brackets.last().copied().flatten(),
                                    );
                                    let text = text.as_str();
                                    let face = current_face(
                                        operations,
                                        fonts,
                                        font_name.as_deref(),
                                        control,
                                    )?;
                                    push_text(
                                        operations,
                                        budget,
                                        text,
                                        text_x,
                                        text_y,
                                        TextPlacement {
                                            ctm,
                                            skewed,
                                            scale_x: text_scale_x,
                                            scale_y: text_scale_y,
                                            font_size,
                                            advance_em,
                                            tail_em: spacing.tail_em(font_size),
                                            face: face.as_ref(),
                                        },
                                        canvas,
                                    )?;
                                }
                                text_x += advance_em / 1_000.0 * font_size * text_scale_x;
                            }
                        }
                    }
                    "q" => {
                        if matrix_stack.len() >= 32 {
                            return Err(SafetyError::limit(
                                "pdf-content",
                                "graphics-state depth",
                                33,
                                32,
                            ));
                        }
                        matrix_stack.push((
                            matrix,
                            ctm,
                            skewed,
                            font_name.clone(),
                            font_size,
                            spacing,
                            render_mode,
                            operations.fill,
                            operations.paths.clip,
                            operations.drawn.view,
                        ));
                    }
                    "Q" => {
                        if let Some(saved) = matrix_stack.pop() {
                            (
                                matrix,
                                ctm,
                                skewed,
                                font_name,
                                font_size,
                                spacing,
                                render_mode,
                                operations.fill,
                                operations.paths.clip,
                                operations.drawn.view,
                            ) = saved;
                        }
                    }
                    "cm" => {
                        let values = numeric_operands(&operands, 6)?;
                        match compose_transform(&values, ctm) {
                            Some(composed) if !skewed => {
                                ctm = composed;
                                matrix = Some(ctm);
                            }
                            _ => skewed = true,
                        }
                    }
                    "g" => {
                        operations.fill = Fill::set(Space::Gray, &operands);
                    }
                    "rg" => {
                        operations.fill = Fill::set(Space::Rgb, &operands);
                    }
                    "k" => {
                        operations.fill = Fill::set(Space::Cmyk, &operands);
                    }
                    "cs" => {
                        let space = match operands.as_slice() {
                            [Token::Name(name)] => match device_space(name) {
                                Some(space) => space,
                                None => scope.named_spaces.find(
                                    name,
                                    scope.resources,
                                    scope.objects,
                                    control,
                                )?,
                            },
                            _ => Space::Other,
                        };
                        operations.fill = Fill::initial(space);
                    }
                    "sc" | "scn" => {
                        operations.fill = Fill::set(operations.fill.space, &operands);
                    }
                    "BMC" => {
                        if marked_ids.len() >= MAX_MARKED_CONTENT_DEPTH {
                            return Err(marked_content_depth_refusal());
                        }
                        marked_depth = marked_depth.saturating_add(1);
                        marked_ids.push(None);
                        marked_brackets.push(None);
                    }
                    "BDC" => {
                        if marked_ids.len() >= MAX_MARKED_CONTENT_DEPTH {
                            return Err(marked_content_depth_refusal());
                        }
                        marked_depth = marked_depth.saturating_add(1);
                        marked_ids.push(match operands.as_slice() {
                            [_, Token::Properties(mcid, _)] => *mcid,
                            _ => None,
                        });
                        marked_brackets.push(match operands.as_slice() {
                            [_, Token::Properties(_, bracket)] => *bracket,
                            _ => None,
                        });
                        operations.mcid = marked_ids.iter().rev().find_map(|mcid| *mcid);
                        if hidden_at.is_none() {
                            if let [Token::Name(tag), Token::Name(property)] = operands.as_slice() {
                                if tag == "OC" {
                                    match layers.property(property, budget, control)? {
                                        Visibility::Shown => {}
                                        Visibility::Hidden => {
                                            hidden_at = Some(marked_depth);
                                            operations.suppressed = true;
                                            operations.hidden += 1;
                                        }
                                        Visibility::Unknown => operations.unresolved += 1,
                                    }
                                }
                            }
                        }
                    }
                    "EMC" => {
                        if hidden_at == Some(marked_depth) {
                            hidden_at = None;
                            operations.suppressed = false;
                        }
                        marked_depth = marked_depth.saturating_sub(1);
                        marked_ids.pop();
                        marked_brackets.pop();
                        operations.mcid = marked_ids.iter().rev().find_map(|mcid| *mcid);
                    }
                    "Do" => {
                        if let (false, Some(Token::Name(name))) =
                            (operations.suppressed, operands.last())
                        {
                            if xobject_ids.is_none() {
                                xobject_ids = Some(page_resources(
                                    scope.resources,
                                    scope.objects,
                                    &scope.xobject_names,
                                    budget,
                                    control,
                                )?);
                            }
                            let Some(target) =
                                xobject_ids.as_ref().and_then(|ids| ids.get(name)).copied()
                            else {
                                operands.clear();
                                continue;
                            };
                            let form = match scope.objects.get(&target) {
                                Some(object)
                                    if object.stream.is_some()
                                        && dictionary_entry(object.dict, b"/Subtype", control)?
                                            == Some(b"/Form") =>
                                {
                                    Some(target)
                                }
                                _ => None,
                            };
                            if skewed && form.is_none() {
                                return Err(matrix_refusal("an image"));
                            }
                            match form {
                                Some(id) => parse_form(
                                    name,
                                    id,
                                    (ctm, matrix),
                                    skewed,
                                    layers,
                                    budget,
                                    control,
                                    scope,
                                    operations,
                                )?,
                                None if scope.depth > 0 => {
                                    operations.images.push(ImageUse::new(
                                        ImageSource::FormXObject {
                                            id: target,
                                            form: scope.form.clone(),
                                        },
                                        matrix,
                                        canvas,
                                    ));
                                }
                                _ => operations.images.push(ImageUse::new(
                                    ImageSource::XObject(name.clone()),
                                    matrix,
                                    canvas,
                                )),
                            }
                        }
                    }
                    "BI" => {
                        let source = lexer.inline_image(control, &mut inline_scan)?;
                        if !operations.suppressed {
                            if skewed {
                                return Err(matrix_refusal("an image"));
                            }
                            operations
                                .images
                                .push(ImageUse::new(source, matrix, canvas));
                        }
                    }
                    "S" | "s" | "f" | "F" | "f*" | "B" | "B*" | "b" | "b*" | "sh"
                        if !operations.suppressed =>
                    {
                        operations.vector_paints += 1;
                    }
                    _ => {}
                }
                operands.clear();
            }
            other => {
                if operands.len() >= 64 {
                    return Err(SafetyError::limit(
                        "pdf-content",
                        "operator operands",
                        65,
                        64,
                    ));
                }
                operands.push(other);
            }
        }
    }
    Ok(())
}
