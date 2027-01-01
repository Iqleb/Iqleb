use super::*;

pub(super) const MAX_LINK_ANNOTATIONS: usize = 512;
pub(super) const MAX_LINK_TARGET_BYTES: usize = 2_048;
const LINK_SPAN_BYTES: u64 = 64;

pub(super) struct PageLink {
    left: i64,
    right: i64,
    top: i64,
    bottom: i64,
    link: Link,
}

pub(super) fn extent_work_bytes() -> u64 {
    MAX_PAGE_EXTENTS as u64 * EXTENT_BYTES
}

pub(super) fn link_work_bytes() -> u64 {
    extent_work_bytes() + (MAX_LINK_ANNOTATIONS * MAX_LINK_TARGET_BYTES) as u64
}

pub(super) fn read_page_links(
    page: &[u8],
    canvas: CanvasSize,
    origin: [f64; 2],
    assembly: &mut PdfAssembly<'_, '_>,
) -> Result<Vec<PageLink>, SafetyError> {
    let mut links = Vec::new();
    for id in annotation_ids(page, assembly)?
        .iter()
        .copied()
        .take(MAX_LINK_ANNOTATIONS)
    {
        let objects = assembly.objects;
        let control = assembly.control;
        let Some(object) = objects.get(&id) else {
            continue;
        };
        if dictionary_entry(object.dict, b"/Subtype", control)? != Some(b"/Link") {
            continue;
        }
        let _guard = assembly
            .budget
            .resolve(PdfObjectRef::new(id.number, id.generation))?;
        if annotation_hidden(object.dict, assembly)? {
            continue;
        }
        let Some(rect) = dictionary_entry(object.dict, b"/Rect", control)?
            .and_then(numbers_in_array)
            .map(|r| {
                [
                    r[0].min(r[2]),
                    r[1].min(r[3]),
                    r[0].max(r[2]),
                    r[1].max(r[3]),
                ]
            })
        else {
            continue;
        };
        let Some(action) = dictionary_entry(object.dict, b"/A", control)? else {
            continue;
        };
        let action = match action.starts_with(b"<<") {
            true => action,
            false => match first_reference(action).and_then(|id| objects.get(&id)) {
                Some(action) => action.dict,
                None => continue,
            },
        };
        if dictionary_entry(action, b"/S", control)? != Some(b"/URI") {
            continue;
        }
        let Some(target) = dictionary_entry(action, b"/URI", control)?
            .and_then(metadata_string_bytes)
            .filter(|bytes| bytes.len() <= MAX_LINK_TARGET_BYTES)
            .and_then(|bytes| String::from_utf8(bytes).ok())
            .filter(|target| is_inert_hyperlink_target(target))
        else {
            continue;
        };
        let boxes = dictionary_entry(object.dict, b"/QuadPoints", control)?
            .and_then(quad_boxes)
            .unwrap_or_else(|| vec![rect]);
        for rect in boxes {
            if links.len() >= MAX_LINK_ANNOTATIONS {
                break;
            }
            let (left, right) = (rect[0] - origin[0], rect[2] - origin[0]);
            let (bottom, top) = (rect[1] - origin[1], rect[3] - origin[1]);
            let edges = (|| {
                Some((
                    points_to_emu(left).ok()?,
                    points_to_emu(right).ok()?,
                    canvas.height_emu.checked_sub(points_to_emu(top).ok()?)?,
                    canvas.height_emu.checked_sub(points_to_emu(bottom).ok()?)?,
                ))
            })();
            if let Some((left, right, top, bottom)) = edges.filter(|e| e.1 > e.0 && e.3 > e.2) {
                links.push(PageLink {
                    left,
                    right,
                    top,
                    bottom,
                    link: Link {
                        target: target.clone(),
                        title: None,
                    },
                });
            }
        }
    }
    Ok(links)
}

pub(super) fn apply_links(
    text: &mut [TextItem],
    links: &[PageLink],
    budget: &mut PdfBudget<'_>,
    control: &WorkControl,
) -> Result<(), SafetyError> {
    if links.is_empty() {
        return Ok(());
    }
    for item in text {
        control.checkpoint()?;
        let extents = std::mem::take(&mut item.extents);
        let (top, bottom) = (item.y_emu, item.y_emu.saturating_add(item.height_emu));
        let candidates: Vec<&PageLink> = links
            .iter()
            .filter(|link| {
                let overlap = bottom.min(link.bottom) - top.max(link.top);
                overlap.saturating_mul(2) >= item.height_emu && overlap > 0
            })
            .collect();
        if extents.is_empty() || candidates.is_empty() {
            continue;
        }
        let Some(words) = words_of(&item.text, &extents) else {
            continue;
        };
        let mut spans: Vec<(usize, usize, usize)> = Vec::new();
        for (start, end, left, right) in words {
            let centre = (left + right) / 2;
            let Some(index) = candidates
                .iter()
                .position(|link| link.left <= centre && centre <= link.right)
            else {
                continue;
            };
            match spans.last_mut() {
                Some(last)
                    if last.2 == index
                        && item
                            .text
                            .get(last.1..start)
                            .is_some_and(|gap| gap.chars().all(char::is_whitespace)) =>
                {
                    last.1 = end;
                }
                _ => spans.push((start, end, index)),
            }
        }
        for (start, end, index) in spans {
            let link = candidates[index].link.clone();
            budget.retain(link.target.len() as u64 + LINK_SPAN_BYTES)?;
            item.links.push(LinkSpan { start, end, link });
        }
    }
    Ok(())
}

pub(super) fn words_of(text: &str, extents: &[Extent]) -> Option<Vec<(usize, usize, i64, i64)>> {
    let mut words = Vec::new();
    let mut open: Option<(usize, usize, f64, f64)> = None;
    let mut offset: usize = 0;
    for extent in extents {
        let piece = text.get(offset..offset.checked_add(extent.bytes)?)?;
        let count = piece.chars().count().max(1) as f64;
        let width = (extent.to_emu - extent.from_emu) as f64;
        for (index, (at, character)) in piece.char_indices().enumerate() {
            let left = extent.from_emu as f64 + width * index as f64 / count;
            let right = extent.from_emu as f64 + width * (index + 1) as f64 / count;
            if character.is_whitespace() {
                words.extend(open.take().map(close_word));
                continue;
            }
            let end = offset + at + character.len_utf8();
            open = Some(match open {
                Some((start, _, first, _)) => (start, end, first, right),
                None => (offset + at, end, left, right),
            });
        }
        offset += extent.bytes;
    }
    words.extend(open.map(close_word));
    Some(words)
}

fn close_word((start, end, left, right): (usize, usize, f64, f64)) -> (usize, usize, i64, i64) {
    (start, end, left as i64, right as i64)
}

fn quad_boxes(value: &[u8]) -> Option<Vec<[f64; 4]>> {
    let array = value.strip_prefix(b"[")?.strip_suffix(b"]")?;
    let numbers = std::str::from_utf8(array)
        .ok()?
        .split_ascii_whitespace()
        .take(8 * MAX_LINK_ANNOTATIONS + 1)
        .map(|token| {
            token
                .parse::<f64>()
                .ok()
                .filter(|number| number.is_finite())
        })
        .collect::<Option<Vec<f64>>>()?;
    if numbers.is_empty() || numbers.len() % 8 != 0 || numbers.len() > 8 * MAX_LINK_ANNOTATIONS {
        return None;
    }
    Some(
        numbers
            .chunks(8)
            .map(|quad| {
                let (xs, ys) = (
                    quad.iter().step_by(2).copied(),
                    quad.iter().skip(1).step_by(2).copied(),
                );
                [
                    xs.clone().fold(f64::INFINITY, f64::min),
                    ys.clone().fold(f64::INFINITY, f64::min),
                    xs.fold(f64::NEG_INFINITY, f64::max),
                    ys.fold(f64::NEG_INFINITY, f64::max),
                ]
            })
            .collect(),
    )
}

#[cfg(test)]
mod tests;
