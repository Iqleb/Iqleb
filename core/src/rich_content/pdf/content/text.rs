use super::*;

const WORD_GAP_EM: f64 = 0.15;
const SIDE_BY_SIDE_GAP_EM: f64 = 2.0;
const REPOSITIONED_GAP_EM: f64 = 1.0;
const REPOSITIONED_OVERLAP_EM: f64 = 0.2;
const BASELINE_EM: f64 = 0.1;
const CONTINUED_LINE_LOOKBACK: usize = 16;
const SIZE_CHANGE_LIFT: f64 = 0.3;
const SIZE_CHANGE_LIFT_SLACK_EM: f64 = 0.05;

const FACE_SPAN_BYTES: u64 = 64;

const MAX_LINE_EXTENTS: usize = 512;
pub(in crate::rich_content::pdf) const MAX_PAGE_EXTENTS: usize = 32_768;
pub(in crate::rich_content::pdf) const EXTENT_BYTES: u64 = 48;

fn record_extent(
    output: &mut Operations,
    extents: &mut Vec<Extent>,
    bytes: usize,
    from_emu: i64,
    to_emu: i64,
) {
    if output.extent_budget == 0 || extents.len() >= MAX_LINE_EXTENTS {
        return;
    }
    extents.push(Extent {
        bytes,
        from_emu,
        to_emu,
    });
    output.extent_budget -= 1;
}

pub(super) fn push_text(
    output: &mut Operations,
    budget: &mut PdfBudget<'_>,
    text: &str,
    x: f64,
    y: f64,
    placement: TextPlacement<'_>,
    canvas: CanvasSize,
) -> Result<(), SafetyError> {
    if text.is_empty() || output.suppressed {
        return Ok(());
    }
    if placement.font_size == 0.0 {
        if text.chars().all(char::is_whitespace) {
            return Ok(());
        }
        return Err(unsupported(format!(
            "text shown at PDF font size 0 on page {} is not supported",
            budget.current_page()
        )));
    }
    if placement.skewed {
        return Err(matrix_refusal("text"));
    }
    let face = placement.face;
    let ctm = placement.ctm;
    let vertical_scale = placement.scale_y * ctm[3];
    if placement.scale_x * ctm[0] <= 0.0 || vertical_scale == 0.0 {
        return Err(unsupported(
            "text drawn with a mirrored or degenerate matrix is not supported",
        ));
    }
    let x = x * ctm[0] + ctm[4];
    let y = y * ctm[3] + ctm[5];
    let font_size = placement.font_size * vertical_scale.abs();
    let repositioned = std::mem::take(&mut output.repositioned);
    let run_y = output.run_y;
    let run_tail = output.run_tail;
    let page_width = canvas.width_emu as f64 / EMU_PER_POINT;
    let page_height = canvas.height_emu as f64 / EMU_PER_POINT;
    let advance = placement.advance_em / 1_000.0 * font_size;
    let lift = (y - run_y).abs();
    let (big, small) = (
        font_size.max(output.run_size),
        font_size.min(output.run_size),
    );
    let allowed = (font_size * BASELINE_EM)
        .max(SIZE_CHANGE_LIFT * (big - small) + SIZE_CHANGE_LIFT_SLACK_EM * big);
    let run_end = output.run_end.take().filter(|end| {
        let gap = x - end;
        if repositioned {
            gap >= -font_size * REPOSITIONED_OVERLAP_EM - run_tail
                && gap <= font_size * REPOSITIONED_GAP_EM
        } else {
            gap <= font_size * SIDE_BY_SIDE_GAP_EM
        }
    });
    let shifted = repositioned && lift > allowed;
    if shifted && run_end.is_some() && lift < big && !output.positioned {
        return Err(side_by_side_refusal());
    }
    let run_end = run_end.filter(|_| !shifted);
    if run_end.is_none()
        && (x > page_width + font_size
            || x + advance < -font_size
            || y > page_height + font_size
            || y + font_size < -font_size)
    {
        output.outside_text += 1;
        return Ok(());
    }
    if run_end.is_none() && output.text.len() >= MAX_PAGE_ELEMENTS {
        return Err(SafetyError::limit(
            "pdf-content",
            "positioned text elements",
            output.text.len() as u64 + 1,
            MAX_PAGE_ELEMENTS as u64,
        ));
    }
    budget.retain(text.len() as u64)?;
    let height = points_to_emu(font_size)?;
    let x_emu = points_to_emu(x)?;
    let y_emu = canvas
        .height_emu
        .checked_sub(points_to_emu(y + font_size)?)
        .ok_or_else(|| malformed("text position exceeds the page canvas"))?;
    let mut following = 0;
    let run_end = match run_end {
        Some(end) => Some(end),
        None if repositioned => {
            continued_line(&mut output.text, x_emu, y_emu, height).map(|(end, after)| {
                following = after;
                end
            })
        }
        None => None,
    };
    output.run_end = Some(x + advance);
    output.run_tail = placement.tail_em / 1_000.0 * font_size;
    output.run_y = y;
    output.run_size = font_size;
    if let (Some(run_end), Some(line)) = (run_end, output.text.last_mut()) {
        let end_emu = points_to_emu(x + advance)?;
        let mut inserted = false;
        if x - run_end > font_size * WORD_GAP_EM
            && !line.text.ends_with(char::is_whitespace)
            && !text.starts_with(char::is_whitespace)
        {
            budget.retain(1)?;
            line.text.push(' ');
            inserted = true;
            if let Some(last) = line.faces.last_mut() {
                last.bytes += 1;
            }
        }
        line.text.push_str(text);
        if let Some(face) = face {
            match line.faces.last_mut() {
                Some(last) if last.face == *face => last.bytes += text.len(),
                _ => {
                    budget.retain(FACE_SPAN_BYTES)?;
                    line.faces.push(FaceSpan {
                        bytes: text.len(),
                        face: face.clone(),
                    });
                }
            }
        }
        line.y_emu = line.y_emu.min(y_emu);
        line.height_emu = line.height_emu.max(height);
        line.width_emu = line.width_emu.max(end_emu.saturating_sub(line.x_emu));
        let mut extents = std::mem::take(&mut line.extents);
        if inserted {
            record_extent(output, &mut extents, 1, points_to_emu(run_end)?, x_emu);
        }
        record_extent(output, &mut extents, text.len(), x_emu, end_emu);
        if let Some(line) = output.text.last_mut() {
            line.extents = extents;
        }
        absorb_following(output, budget, following)?;
        return Ok(());
    }
    let faces = match face {
        Some(face) => {
            budget.retain(FACE_SPAN_BYTES)?;
            vec![FaceSpan {
                bytes: text.len(),
                face: face.clone(),
            }]
        }
        None => Vec::new(),
    };
    let mut extents = Vec::new();
    let end_emu = points_to_emu(x + advance)?;
    record_extent(output, &mut extents, text.len(), x_emu, end_emu);
    output.text.push(TextItem {
        extents,
        links: Vec::new(),
        text: text.to_owned(),
        x_emu,
        y_emu,
        width_emu: points_to_emu(advance)?.max(1),
        height_emu: height,
        faces,
        mcid: output.mcid,
    });
    Ok(())
}

fn continued_line(
    text: &mut [TextItem],
    x_emu: i64,
    y_emu: i64,
    height: i64,
) -> Option<(f64, usize)> {
    let from = text.len().saturating_sub(CONTINUED_LINE_LOOKBACK);
    let found = text[from..].iter().rposition(|line| {
        let gap = x_emu - (line.x_emu + line.width_emu);
        line.y_emu == y_emu
            && line.height_emu == height
            && gap as f64 >= -(height as f64) * REPOSITIONED_OVERLAP_EM
            && gap as f64 <= height as f64 * REPOSITIONED_GAP_EM
    })?;
    let line = &mut text[from + found..];
    line.rotate_left(1);
    let after = line.len() - 1;
    line.last()
        .map(|line| ((line.x_emu + line.width_emu) as f64 / EMU_PER_POINT, after))
}

fn absorb_following(
    output: &mut Operations,
    budget: &mut PdfBudget<'_>,
    mut following: usize,
) -> Result<(), SafetyError> {
    let Some(mut line) = output.text.pop() else {
        return Ok(());
    };
    while following > 0 {
        let end = line.x_emu + line.width_emu;
        let tolerance = line.height_emu as f64;
        let first = output.text.len() - following;
        let Some(at) = output.text[first..]
            .iter()
            .enumerate()
            .filter(|(_, other)| {
                let gap = (other.x_emu - end) as f64;
                other.y_emu == line.y_emu
                    && other.height_emu == line.height_emu
                    && gap >= -tolerance * REPOSITIONED_OVERLAP_EM
                    && gap <= tolerance * REPOSITIONED_GAP_EM
            })
            .min_by_key(|(_, other)| other.x_emu)
            .map(|(at, _)| first + at)
        else {
            break;
        };
        let other = output.text.remove(at);
        following -= 1;
        let gap = (other.x_emu - end) as f64 / EMU_PER_POINT;
        if gap > tolerance / EMU_PER_POINT * WORD_GAP_EM
            && !line.text.ends_with(char::is_whitespace)
            && !other.text.starts_with(char::is_whitespace)
        {
            budget.retain(1)?;
            line.text.push(' ');
            if let Some(last) = line.faces.last_mut() {
                last.bytes += 1;
            }
            let mut extents = std::mem::take(&mut line.extents);
            record_extent(output, &mut extents, 1, end, other.x_emu);
            line.extents = extents;
        }
        line.text.push_str(&other.text);
        for span in other.faces {
            match line.faces.last_mut() {
                Some(last) if last.face == span.face => last.bytes += span.bytes,
                _ => {
                    budget.retain(FACE_SPAN_BYTES)?;
                    line.faces.push(span);
                }
            }
        }
        let room = MAX_LINE_EXTENTS.saturating_sub(line.extents.len());
        line.extents.extend(other.extents.into_iter().take(room));
        line.width_emu = line
            .width_emu
            .max(other.x_emu + other.width_emu - line.x_emu);
    }
    output.text.push(line);
    Ok(())
}

pub(in crate::rich_content::pdf) fn reserve_literal_byte(
    raw_len: usize,
    budget: &mut PdfBudget<'_>,
) -> Result<(), SafetyError> {
    if raw_len >= MAX_LITERAL_BYTES {
        return Err(SafetyError::limit(
            "pdf-content",
            "literal string bytes",
            raw_len as u64 + 1,
            MAX_LITERAL_BYTES as u64,
        )
        .with_detail(format!(
            "a string on page {} is longer than 4,096 bytes",
            budget.current_page()
        )));
    }
    budget.text(1)
}

pub(super) fn numeric_operands(operands: &[Token], count: usize) -> Result<Vec<f64>, SafetyError> {
    if operands.len() < count {
        return Err(malformed("PDF operator is missing numeric operands"));
    }
    operands[operands.len() - count..]
        .iter()
        .map(|token| match token {
            Token::Number(value) if value.is_finite() => Ok(*value),
            _ => Err(malformed("PDF operator has an invalid numeric operand")),
        })
        .collect()
}
