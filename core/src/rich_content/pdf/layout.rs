use super::*;

const MAX_PREALLOCATED_ITEMS: usize = 64 * 1024;

pub(super) fn assemble_page<'a, 'c>(
    page_number: u32,
    canvas: CanvasSize,
    operations: Operations,
    resources: Rc<BTreeMap<String, ObjectId>>,
    assembly: &mut PdfAssembly<'a, 'c>,
    keep_invisible: impl FnOnce(&mut PdfAssembly<'a, 'c>) -> Result<Vec<TextItem>, SafetyError>,
) -> Result<(DocumentPageContent, Vec<Line>), SafetyError> {
    let resource_ids = resources;
    #[cfg(test)]
    COLLECTED_RULES.with(|rules| rules.borrow_mut().push(operations.paths.rules.clone()));
    let drawn = &operations.drawn;
    if drawn.drawings > 0 || (drawn.lines > 0 && operations.text.is_empty()) {
        assembly.drawn_pages.push(page_number);
    }
    if operations.vector_paints > 0 {
        assembly
            .vector_paints
            .push((page_number, operations.vector_paints));
    }
    let rules = operations.paths.rules;
    let mut page_images = Vec::new();
    let mut omitted_images = false;
    let mut first_omission: Option<String> = None;
    let mut jpeg_omitted = false;
    let mut outside_pictures = 0;
    for (index, image_use) in operations.images.into_iter().enumerate() {
        assembly.control.checkpoint()?;
        if image_use
            .bounds
            .is_some_and(|bounds| rect_outside_canvas(&bounds, canvas))
        {
            outside_pictures += 1;
            continue;
        }
        let (flip_horizontal, flip_vertical) = (image_use.flip_horizontal, image_use.flip_vertical);
        let image = match image_use.source {
            source @ (ImageSource::XObject(_) | ImageSource::FormXObject { .. }) => {
                let (id, form) = match source {
                    ImageSource::FormXObject { id, form } => (id, Some(form)),
                    ImageSource::XObject(name) => (
                        *resource_ids.get(&name).ok_or_else(|| {
                            malformed("painted XObject is not listed in page resources")
                        })?,
                        None,
                    ),
                    _ => unreachable!("outer pattern limits the source to XObjects"),
                };
                let object = assembly
                    .objects
                    .get(&id)
                    .ok_or_else(|| malformed("image XObject reference is missing"))?;
                match assembly
                    .optional
                    .entry_visibility(object.dict, assembly.control)?
                {
                    Visibility::Shown => {}
                    Visibility::Hidden => {
                        assembly.layers_hidden.add(page_number);
                        continue;
                    }
                    Visibility::Unknown => assembly.layers_unresolved.add(page_number),
                }
                match image_from_object(
                    id,
                    object,
                    image_use.bounds,
                    &mut assembly.budget,
                    &mut assembly.media,
                    &mut assembly.media_bytes,
                    &mut assembly.omitted_images,
                    assembly.control,
                )? {
                    Ok(image) => Some(image),
                    Err(reason) => {
                        jpeg_omitted |=
                            !matches!(reason, ImageOmission::Stored(_) | ImageOmission::Unfiltered);
                        first_omission.get_or_insert_with(|| reason.phrase());
                        let kind = match form {
                            Some(form) => PageWarning::FormImageOmitted(form, reason),
                            None => PageWarning::ImageOmitted(reason),
                        };
                        warn_page(assembly, page_number, kind, 1)?;
                        None
                    }
                }
            }
            ImageSource::InlineJpeg {
                width,
                height,
                bytes,
            } => Some(embed_jpeg(
                MediaId(format!("pdf-inline-image-{page_number}-{index}")),
                width,
                height,
                &bytes,
                image_use.bounds,
                &mut assembly.budget,
                &mut assembly.media,
                &mut assembly.media_bytes,
            )?),
            ImageSource::InlineOther => {
                assembly.inline_omitted.add(page_number);
                first_omission.get_or_insert_with(|| {
                    "is not a JPEG image in the bounded PDF-1 subset".to_owned()
                });
                None
            }
            ImageSource::InlineDecoded => {
                assembly.inline_decoded.add(page_number);
                jpeg_omitted = true;
                first_omission.get_or_insert_with(|| {
                    "has a non-default /D or /Decode array that remaps its colours".to_owned()
                });
                None
            }
            ImageSource::InlineUnreadable => {
                assembly.inline_unreadable.add(page_number);
                first_omission.get_or_insert_with(|| "could not be read".to_owned());
                None
            }
        };
        let Some((bounds, mut image)) = image else {
            omitted_images = true;
            continue;
        };
        image.flip_horizontal = flip_horizontal;
        image.flip_vertical = flip_vertical;
        page_images.push((bounds, image));
    }

    assembly
        .outside
        .add(page_number, operations.outside_text, outside_pictures);
    let links = std::mem::take(&mut assembly.page_links);
    let mut text = clean_page_text(page_number, operations.text, assembly)?;
    apply_links(&mut text, &links, &mut assembly.budget, assembly.control)?;
    if omitted_images && page_images.is_empty() && operations.invisible > 0 && text.is_empty() {
        text = clean_page_text(page_number, keep_invisible(assembly)?, assembly)?;
        apply_links(&mut text, &links, &mut assembly.budget, assembly.control)?;
        assembly
            .kept_invisible_text
            .add_many(page_number, operations.invisible);
        assembly.kept_invisible_pages += 1;
    } else {
        assembly
            .invisible_text
            .add_many(page_number, operations.invisible);
        assembly.invisible_pages += u64::from(operations.invisible > 0);
    }

    let (mut content, lines, columns_read, ruled) = semantic_page_content(
        text,
        page_images,
        assembly.positioned.then_some(canvas),
        canvas,
        &rules,
    )?;
    if columns_read {
        warn_page(assembly, page_number, PageWarning::ColumnOrder, 1)?;
    }
    if ruled {
        assembly.ruled_table_pages.push(page_number);
    }
    if omitted_images
        && matches!(&content, DocumentPageContent::Semantic(elements) if elements.is_empty())
    {
        return Err(unsupported_content(match first_omission.filter(|_| jpeg_omitted) {
            Some(reason) => format!(
                "page {page_number} has no text and only images that were omitted (the first: {reason}), so nothing on it could be kept"
            ),
            None => format!(
                "page {page_number} has no text and only images that are not a JPEG image in the bounded PDF-1 subset, so nothing on it could be kept"
            ),
        }));
    }
    if let DocumentPageContent::Semantic(elements) = &content {
        if elements.len() == 1 {
            if let PageElementContent::Image(image) = &elements[0].content {
                if image_covers_page(&elements[0].bounds, canvas) {
                    warn_page(assembly, page_number, PageWarning::ImageOnly, 1)?;
                    content = DocumentPageContent::ImageFallback(image.clone());
                }
            }
        }
    }
    Ok((content, lines))
}

pub(super) fn clean_page_text(
    page_number: u32,
    items: Vec<TextItem>,
    assembly: &mut PdfAssembly<'_, '_>,
) -> Result<Vec<TextItem>, SafetyError> {
    let items = if assembly.positioned {
        items
    } else {
        merge_interleaved(items)
    };
    let mut text = Vec::with_capacity(items.len().min(MAX_PREALLOCATED_ITEMS));
    let mut dropped = BTreeMap::<char, usize>::new();
    for mut item in items {
        let (cleaned, mut characters) = drop_xml_invalid(&item.text);
        let (cleaned, carriage_returns) = normalize_carriage_returns(&cleaned);
        characters.extend(carriage_returns);
        if !characters.is_empty() {
            for character in characters {
                *dropped.entry(character.character).or_default() += character.count;
            }
            item.text = cleaned.into_owned();
            item.extents.clear();
            if item.text.is_empty() {
                continue;
            }
        }
        trim_line_end(&mut item);
        text.push(item);
    }
    for (character, count) in dropped {
        warn_page(
            assembly,
            page_number,
            PageWarning::Dropped(character),
            count,
        )?;
    }
    Ok(text)
}

fn trim_line_end(item: &mut TextItem) {
    let kept = item.text.trim_end().len();
    if kept == 0
        || kept == item.text.len()
        || item
            .text
            .chars()
            .any(crate::rich_content::bidi::is_strong_rtl)
    {
        return;
    }
    let mut excess = item.text.len() - kept;
    item.text.truncate(kept);
    let mut excess_faces = excess;
    while let Some(span) = item.faces.last_mut() {
        if span.bytes > excess_faces {
            span.bytes -= excess_faces;
            break;
        }
        excess_faces -= span.bytes;
        item.faces.pop();
    }
    while let Some(extent) = item.extents.last_mut() {
        if extent.bytes > excess {
            extent.bytes -= excess;
            break;
        }
        excess -= extent.bytes;
        item.extents.pop();
    }
}

pub(super) fn semantic_page_content(
    text: Vec<TextItem>,
    images: Vec<(CanvasRect, Image)>,
    positioned: Option<CanvasSize>,
    canvas: CanvasSize,
    rules: &[Rule],
) -> Result<(DocumentPageContent, Vec<Line>, bool, bool), SafetyError> {
    let symbols = positioned.is_none()
        && text.iter().any(is_symbol_bullet)
        && page_content(text.clone(), Vec::new(), None, canvas, rules, false).is_err();
    page_content(text, images, positioned, canvas, rules, symbols)
}

fn page_content(
    mut text: Vec<TextItem>,
    mut images: Vec<(CanvasRect, Image)>,
    positioned: Option<CanvasSize>,
    canvas: CanvasSize,
    rules: &[Rule],
    symbols: bool,
) -> Result<(DocumentPageContent, Vec<Line>, bool, bool), SafetyError> {
    text.sort_by(|left, right| {
        left.y_emu
            .cmp(&right.y_emu)
            .then_with(|| left.x_emu.cmp(&right.x_emu))
            .then_with(|| left.text.cmp(&right.text))
    });
    if positioned.is_none() {
        join_bullet_markers(&mut text, symbols, rules)?;
    }
    images.sort_by_key(|(bounds, _)| (bounds.y_emu, bounds.x_emu));
    let mut images = images.into_iter().peekable();
    let mut elements = Vec::new();
    let mut lines = Vec::new();
    let mut place = |elements: &mut Vec<PageElement>,
                     bounds: CanvasRect,
                     tolerance: i64,
                     content: PageElementContent|
     -> Result<(), SafetyError> {
        while let Some((picture, image)) =
            images.next_if(|(picture, _)| picture_precedes(picture, &bounds, tolerance))
        {
            push_element(elements, picture, PageElementContent::Image(image))?;
        }
        push_element(elements, bounds, content)
    };
    let mut tables = std::collections::VecDeque::new();
    let mut header = Vec::new();
    let mut found = detect_table_runs(&text, positioned.is_some(), &[]);
    if let Some((split, joined)) = found
        .as_ref()
        .and_then(|runs| split_adjoining_rows(&text, runs))
    {
        if let Some(runs) = detect_table_runs(&split, positioned.is_some(), &joined) {
            text = split;
            found = Some(runs);
        }
    }
    let direct = found.is_some();
    let mut ruled = false;
    if found.is_none() && side_by_side(&text) {
        if let Some((split, joined)) = split_joined_cells(&text) {
            if let Some(runs) = detect_table_runs(&split, positioned.is_some(), &joined) {
                text = split;
                found = Some(runs);
            }
        }
    }
    if found.is_none() && positioned.is_none() && side_by_side(&text) {
        let mut numbered = text.clone();
        join_markers(&mut numbered, is_ordinal_marker, None)?;
        if !side_by_side(&numbered) {
            text = numbered;
        }
    }
    if !rules.is_empty() && (found.is_none() || direct) {
        if let Some(runs) = ruled_runs(
            &mut text,
            rules,
            positioned.is_some(),
            found.as_ref(),
            false,
        ) {
            found = Some(runs);
            ruled = true;
        }
    }
    if found.is_none() && positioned.is_none() && !rules.is_empty() && side_by_side(&text) {
        let mut cut = text.clone();
        if let Some(runs) = ruled_runs(&mut cut, rules, false, None, true) {
            let rest: Vec<TextItem> = cut
                .iter()
                .enumerate()
                .filter(|(index, _)| !runs.tables.iter().any(|(.., range)| range.contains(index)))
                .map(|(_, item)| item.clone())
                .collect();
            if !side_by_side(&rest) {
                text = cut;
                found = Some(runs);
                ruled = true;
            }
        }
    }
    if let Some(runs) = found {
        let tolerance = text[0].height_emu;
        let mut removed = 0;
        for (found, bounds, range) in &runs.tables {
            tables.push_back((range.start - removed, found.clone(), *bounds, tolerance));
            removed += range.len();
        }
        for (_, _, range) in runs.tables.iter().rev() {
            #[cfg(test)]
            page_work(text.len() - range.end);
            text.drain(range.clone());
        }
        header = runs.header;
    }
    let crowded = if header.is_empty() {
        side_by_side(&text)
    } else {
        let rest: Vec<TextItem> = text
            .iter()
            .enumerate()
            .filter(|(index, _)| {
                #[cfg(test)]
                page_work(1);
                header.binary_search(index).is_err()
            })
            .map(|(_, item)| item.clone())
            .collect();
        side_by_side(&rest)
    };
    let mut columns_read = false;
    if crowded {
        match positioned {
            Some(canvas) => text = column_order(text, canvas.width_emu),
            None => match tables
                .is_empty()
                .then(|| prose_columns(&text, canvas.width_emu))
                .flatten()
            {
                Some(ordered) => {
                    text = ordered;
                    columns_read = true;
                }
                None => return Err(side_by_side_refusal()),
            },
        }
    }
    let right_aligned = right_aligned_lines(&text, canvas.width_emu);
    let logical_brackets = logical_bracket_storage(
        text.iter()
            .map(|item| item.text.as_str())
            .zip(right_aligned.iter().copied()),
    );
    for (index, (item, right_aligned)) in text.into_iter().zip(right_aligned).enumerate() {
        while tables.front().is_some_and(|(at, ..)| *at == index) {
            let (_, found, bounds, tolerance) = tables.pop_front().expect("table is pending");
            place(
                &mut elements,
                bounds,
                tolerance,
                PageElementContent::Table(found),
            )?;
        }
        let height = item.height_emu;
        let mcid = item.mcid;
        let bounds = CanvasRect {
            x_emu: item.x_emu,
            y_emu: item.y_emu,
            width_emu: item.width_emu,
            height_emu: item.height_emu,
        };
        let paragraph = match positioned {
            Some(_) => styled_paragraph(item, right_aligned, logical_brackets),
            None => linked_paragraph(item, right_aligned, logical_brackets),
        };
        let content = PageElementContent::Paragraph(paragraph);
        place(&mut elements, bounds, height, content)?;
        if positioned.is_none() {
            lines.push(Line {
                element: elements.len() - 1,
                height_emu: height,
                x_emu: bounds.x_emu,
                y_emu: bounds.y_emu,
                mcid,
                tag: None,
            });
        }
    }
    for (_, found, bounds, tolerance) in tables {
        place(
            &mut elements,
            bounds,
            tolerance,
            PageElementContent::Table(found),
        )?;
    }
    for (bounds, image) in images {
        push_element(&mut elements, bounds, PageElementContent::Image(image))?;
    }
    Ok((
        DocumentPageContent::Semantic(elements),
        lines,
        columns_read,
        ruled,
    ))
}

pub(super) fn is_bullet_marker(item: &TextItem) -> bool {
    lone_glyph(item).is_some_and(|glyph| BULLETS.contains(&glyph))
}

fn is_plain_bullet_marker(item: &TextItem) -> bool {
    is_bullet_marker(item) && !is_symbol_bullet(item)
}

fn is_symbol_bullet(item: &TextItem) -> bool {
    lone_glyph(item).is_some_and(|glyph| SYMBOL_BULLETS.contains(&glyph))
}

fn lone_glyph(item: &TextItem) -> Option<char> {
    let mut characters = item.text.trim().chars();
    characters.next().filter(|_| characters.next().is_none())
}

#[cfg(test)]
thread_local! {
    pub(super) static PAGE_WORK_STEPS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
pub(super) fn page_work(steps: usize) {
    PAGE_WORK_STEPS.set(PAGE_WORK_STEPS.get() + steps);
}

#[cfg(test)]
thread_local! {
    pub(super) static BULLET_JOIN_STEPS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

fn is_ordinal_marker(item: &TextItem) -> bool {
    let trimmed = item.text.trim();
    let digits = trimmed.trim_end_matches(['.', ')']);
    trimmed.len() - digits.len() <= 1
        && (1..=3).contains(&digits.len())
        && digits.bytes().all(|byte| byte.is_ascii_digit())
}

fn join_bullet_markers(
    text: &mut Vec<TextItem>,
    symbols: bool,
    rules: &[Rule],
) -> Result<(), SafetyError> {
    let cells = MarkerCells::of(text, rules);
    join_markers(
        text,
        if symbols {
            is_bullet_marker
        } else {
            is_plain_bullet_marker
        },
        Some(&cells),
    )
}

const MARKER_STEPS_PER_ITEM: usize = 256;
const MARKER_STEPS_FLOOR: usize = 4_096;

fn join_markers(
    text: &mut Vec<TextItem>,
    is_marker: fn(&TextItem) -> bool,
    cells: Option<&MarkerCells>,
) -> Result<(), SafetyError> {
    let allowed = text
        .len()
        .saturating_mul(MARKER_STEPS_PER_ITEM)
        .saturating_add(MARKER_STEPS_FLOOR);
    let mut steps = 0usize;
    let bottom = |item: &TextItem| item.y_emu.saturating_add(item.height_emu);
    let mut aligned: Vec<(i64, usize)> = Vec::new();
    let mut inverted: Vec<usize> = Vec::new();
    for (index, item) in text.iter().enumerate().filter(|(_, item)| !is_marker(item)) {
        if item.height_emu < 0 {
            inverted.push(index);
        } else {
            aligned.push((bottom(item), index));
        }
    }
    aligned.sort_unstable();
    let mut taken = std::collections::HashSet::new();
    let mut joined: Vec<(usize, usize)> = Vec::new();
    for (index, marker) in text.iter().enumerate().filter(|(_, item)| is_marker(item)) {
        let baseline = bottom(marker);
        let reach = (marker.height_emu / 4).unsigned_abs();
        let first =
            aligned.partition_point(|(at, _)| *at < baseline.saturating_sub_unsigned(reach));
        let last = baseline.saturating_add_unsigned(reach);
        let mut row_items = 0;
        let target = aligned[first..]
            .iter()
            .take_while(|(at, _)| *at <= last)
            .inspect(|_| row_items += 1)
            .map(|(_, other)| *other)
            .chain(inverted.iter().copied())
            .filter(|&other| {
                steps += 1;
                #[cfg(test)]
                BULLET_JOIN_STEPS.set(BULLET_JOIN_STEPS.get() + 1);
                let item = &text[other];
                !taken.contains(&other)
                    && item.x_emu >= marker.x_emu.saturating_add(marker.width_emu)
                    && baseline.abs_diff(bottom(item))
                        <= (marker.height_emu.min(item.height_emu) / 4).unsigned_abs()
            })
            .min_by_key(|&other| (text[other].x_emu, other))
            .filter(|&target| cells.is_none_or(|cells| !cells.hold(text, index, target)));
        if steps > allowed {
            return Err(SafetyError::limit(
                "pdf-content",
                "marker joining steps",
                steps as u64,
                allowed as u64,
            ));
        }
        if let Some(target) = target.filter(|_| row_items == 1 || !is_symbol_bullet(marker)) {
            taken.insert(target);
            joined.push((index, target));
        }
    }
    for &(marker, target) in &joined {
        let marker = text[marker].clone();
        let item = &mut text[target];
        let shift = marker.text.len() + 1;
        for span in &mut item.links {
            span.start += shift;
            span.end += shift;
        }
        let mut faces = marker.faces;
        if let Some(last) = faces.last_mut() {
            last.bytes += 1;
        }
        faces.append(&mut item.faces);
        item.faces = faces;
        item.text = format!("{} {}", marker.text, item.text);
        item.width_emu = item
            .x_emu
            .saturating_add(item.width_emu)
            .saturating_sub(marker.x_emu);
        item.x_emu = marker.x_emu;
        item.mcid = marker.mcid;
        item.extents.clear();
    }
    let consumed: std::collections::HashSet<usize> =
        joined.iter().map(|(marker, _)| *marker).collect();
    let mut position = 0;
    text.retain(|_| {
        position += 1;
        !consumed.contains(&(position - 1))
    });
    Ok(())
}

fn rect_outside_canvas(rect: &CanvasRect, canvas: CanvasSize) -> bool {
    rect.x_emu.saturating_add(rect.width_emu) <= 0
        || rect.x_emu >= canvas.width_emu
        || rect.y_emu.saturating_add(rect.height_emu) <= 0
        || rect.y_emu >= canvas.height_emu
}

fn picture_precedes(picture: &CanvasRect, bounds: &CanvasRect, tolerance: i64) -> bool {
    let offset = picture.y_emu - bounds.y_emu;
    offset < -tolerance || (offset <= tolerance && picture.x_emu < bounds.x_emu)
}

fn push_element(
    elements: &mut Vec<PageElement>,
    bounds: CanvasRect,
    content: PageElementContent,
) -> Result<(), SafetyError> {
    let reading_order = u32::try_from(elements.len()).map_err(|_| {
        SafetyError::limit(
            "pdf-content",
            "page elements",
            u64::MAX,
            MAX_PAGE_ELEMENTS as u64,
        )
    })?;
    elements.push(PageElement {
        reading_order,
        bounds,
        content,
    });
    Ok(())
}

fn right_aligned_lines(text: &[TextItem], page_width: i64) -> Vec<bool> {
    let mut lefts: Vec<i64> = text.iter().map(|item| item.x_emu).collect();
    let mut rights: Vec<i64> = text
        .iter()
        .map(|item| item.x_emu.saturating_add(item.width_emu))
        .collect();
    lefts.sort_unstable();
    rights.sort_unstable();
    let shared = |edges: &[i64], edge: i64, tolerance: i64| {
        let from = edges.partition_point(|&other| other < edge.saturating_sub(tolerance));
        let to = edges.partition_point(|&other| other <= edge.saturating_add(tolerance));
        to - from > 1
    };
    text.iter()
        .map(|item| {
            let tolerance = item.height_emu / 2;
            let right = item.x_emu.saturating_add(item.width_emu);
            let shares_right = shared(&rights, right, tolerance);
            let shares_left = shared(&lefts, item.x_emu, tolerance);
            if shares_right != shares_left {
                return shares_right;
            }
            let right_gap = page_width.saturating_sub(right).max(0);
            right_gap.saturating_mul(3) < item.x_emu
        })
        .collect()
}

pub(super) fn pdf_paragraph(
    text: String,
    right_aligned: bool,
    logical_brackets: bool,
) -> Paragraph {
    let (text, direction) = logical_order(&text, right_aligned, logical_brackets)
        .unwrap_or_else(|| (text.clone(), first_strong_direction(&text)));
    Paragraph {
        style: ParagraphStyle {
            name: Some(crate::rich_content::model::TIGHT_PARAGRAPH_STYLE.into()),
            direction,
            ..ParagraphStyle::default()
        },
        runs: vec![Run {
            text,
            style: TextStyle {
                direction: (direction == TextDirection::RightToLeft).then_some(direction),
                ..TextStyle::default()
            },
            ..Run::default()
        }],
        list: None,
        continues_item: None,
    }
}

pub(super) fn styled_paragraph(
    item: TextItem,
    right_aligned: bool,
    logical_brackets: bool,
) -> Paragraph {
    let mut paragraph = pdf_paragraph(item.text.clone(), right_aligned, logical_brackets);
    let template = paragraph.runs[0].clone();
    let covered: usize = item.faces.iter().map(|span| span.bytes).sum();
    let mut runs = Vec::new();
    if template.text == item.text && covered == item.text.len() && item.faces.len() > 1 {
        let mut start = 0;
        for span in &item.faces {
            let Some(piece) = item.text.get(start..start + span.bytes) else {
                runs.clear();
                break;
            };
            runs.push(face_run(&template, piece, &span.face));
            start += span.bytes;
        }
    }
    if runs.is_empty() {
        let face = item.faces.first().map(|span| span.face.clone());
        runs.push(face_run(
            &template,
            &template.text,
            &face.unwrap_or_default(),
        ));
    }
    paragraph.runs = runs;
    paragraph
}

pub(super) fn linked_paragraph(
    item: TextItem,
    right_aligned: bool,
    logical_brackets: bool,
) -> Paragraph {
    let mut paragraph = pdf_paragraph(item.text.clone(), right_aligned, logical_brackets);
    if item.links.is_empty() || paragraph.runs[0].text != item.text {
        return paragraph;
    }
    let template = paragraph.runs[0].clone();
    let mut runs = Vec::new();
    let mut at = 0;
    for span in &item.links {
        if span.start > at {
            runs.push(plain_run(&template, &template.text[at..span.start]));
        }
        let mut run = plain_run(&template, &template.text[span.start..span.end]);
        run.link = Some(span.link.clone());
        runs.push(run);
        at = span.end;
    }
    if at < template.text.len() {
        runs.push(plain_run(&template, &template.text[at..]));
    }
    paragraph.runs = runs;
    paragraph
}

fn plain_run(template: &Run, text: &str) -> Run {
    Run {
        text: text.to_owned(),
        ..template.clone()
    }
}

fn face_run(template: &Run, text: &str, face: &Face) -> Run {
    let mut run = template.clone();
    run.text = text.to_owned();
    run.style.font_family = face.family.as_deref().map(str::to_owned);
    run.style.bold = face.bold;
    run.style.italic = face.italic;
    run.style.color = face.color;
    run
}

fn column_order(text: Vec<TextItem>, page_width: i64) -> Vec<TextItem> {
    let mut ordered = Vec::new();
    let mut band = Vec::new();
    for item in text {
        if item.width_emu.saturating_mul(2) > page_width {
            ordered.extend(columns_of(std::mem::take(&mut band)));
            ordered.push(item);
        } else {
            band.push(item);
        }
    }
    ordered.extend(columns_of(band));
    ordered
}

fn columns_of(mut band: Vec<TextItem>) -> Vec<TextItem> {
    band.sort_by_key(|item| item.x_emu);
    let mut columns: Vec<Vec<TextItem>> = Vec::new();
    let mut right = i64::MIN;
    for item in band {
        let edge = item.x_emu.saturating_add(item.width_emu);
        match columns.last_mut() {
            Some(column) if item.x_emu <= right => {
                right = right.max(edge);
                column.push(item);
            }
            _ => {
                right = edge;
                columns.push(vec![item]);
            }
        }
    }
    let mut ordered = Vec::new();
    for mut column in columns {
        column.sort_by_key(|item| (item.y_emu, item.x_emu));
        ordered.extend(column);
    }
    ordered
}
