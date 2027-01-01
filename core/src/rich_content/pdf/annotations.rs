use super::*;

const MAX_PREALLOCATED_ITEMS: usize = 64 * 1024;

const ANNOTATION_FONT_SIZE: f64 = 12.0;
const HIDDEN_ANNOTATION_FLAGS: i64 = 0b10_0010;
const PASSWORD_FIELD_FLAG: i64 = 1 << 13;

#[cfg(test)]
thread_local! {
    pub(super) static MERGE_COPY_BYTES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

pub(super) fn add_annotation_text(
    page_number: u32,
    page: &[u8],
    canvas: CanvasSize,
    origin: [f64; 2],
    text: &mut Vec<TextItem>,
    assembly: &mut PdfAssembly<'_, '_>,
) -> Result<(), SafetyError> {
    let mut extra = Vec::new();
    let mut repaired_values = 0;
    for id in annotation_ids(page, assembly)?.iter().copied() {
        assembly.control.checkpoint()?;
        extra.extend(annotation_item(
            id,
            canvas,
            origin,
            assembly,
            &mut repaired_values,
        )?);
    }
    if repaired_values > 0 {
        warn_page(
            assembly,
            page_number,
            PageWarning::Repaired,
            repaired_values,
        )?;
    }
    if extra.is_empty() {
        return Ok(());
    }
    extra.sort_by_key(|item| (item.y_emu, item.x_emu));
    text.sort_by_key(|item| item.y_emu);
    let sorted = text.len();
    let mut fresh: Vec<TextItem> = Vec::new();
    let mut text_pieces: HashMap<usize, Pieces> = HashMap::new();
    let mut fresh_pieces: HashMap<usize, Pieces> = HashMap::new();
    for item in extra {
        assembly.control.checkpoint()?;
        let tolerance = item.height_emu / 2;
        let start = text[..sorted].partition_point(|line| line.y_emu < item.y_emu - tolerance);
        let target = if text[start..sorted]
            .first()
            .is_some_and(|line| line.y_emu <= item.y_emu + tolerance)
        {
            Some((&mut text[start], text_pieces.entry(start).or_default()))
        } else {
            let last = fresh.len().checked_sub(1);
            match last {
                Some(last) if (fresh[last].y_emu - item.y_emu).abs() <= tolerance => {
                    Some((&mut fresh[last], fresh_pieces.entry(last).or_default()))
                }
                _ => None,
            }
        };
        match target {
            Some((line, pieces)) => {
                line.extents.clear();
                if item.x_emu < line.x_emu {
                    pieces.front.push(item.text);
                    line.width_emu += line.x_emu - item.x_emu;
                    line.x_emu = item.x_emu;
                } else {
                    pieces.back.push(item.text);
                    line.width_emu = line.width_emu.max(item.x_emu + item.width_emu - line.x_emu);
                }
            }
            None => {
                if text.len() + fresh.len() >= MAX_PAGE_ELEMENTS {
                    return Err(SafetyError::limit(
                        "pdf-content",
                        "positioned text elements",
                        (text.len() + fresh.len()) as u64 + 1,
                        MAX_PAGE_ELEMENTS as u64,
                    ));
                }
                fresh.push(item);
            }
        }
    }
    for (index, pieces) in text_pieces {
        pieces.join_into(&mut text[index]);
    }
    for (index, pieces) in fresh_pieces {
        pieces.join_into(&mut fresh[index]);
    }
    text.extend(fresh);
    Ok(())
}

#[derive(Default)]
struct Pieces {
    front: Vec<String>,
    back: Vec<String>,
}

impl Pieces {
    fn join_into(self, line: &mut TextItem) {
        let mut joined = String::new();
        for piece in self.front.iter().rev() {
            joined.push_str(piece);
            joined.push(' ');
        }
        joined.push_str(&line.text);
        for piece in &self.back {
            joined.push(' ');
            joined.push_str(piece);
        }
        #[cfg(test)]
        MERGE_COPY_BYTES.set(MERGE_COPY_BYTES.get() + joined.len());
        line.text = joined;
    }
}

pub(super) fn annotation_ids(
    page: &[u8],
    assembly: &mut PdfAssembly<'_, '_>,
) -> Result<Rc<Vec<ObjectId>>, SafetyError> {
    let Some(annots) = dictionary_entry(page, b"/Annots", assembly.control)? else {
        return Ok(Rc::default());
    };
    if annots.first() == Some(&b'[') {
        return Ok(Rc::new(array_ids(annots, assembly)?));
    }
    let Some(array_id) = first_reference(annots) else {
        return Ok(Rc::default());
    };
    if let Some(ids) = assembly.annotation_arrays.get(&array_id) {
        return Ok(Rc::clone(ids));
    }
    let Some(object) = assembly.objects.get(&array_id) else {
        return Ok(Rc::default());
    };
    let ids = Rc::new(array_ids(object.dict, assembly)?);
    assembly.annotation_arrays.insert(array_id, Rc::clone(&ids));
    Ok(ids)
}

fn array_ids(array: &[u8], assembly: &PdfAssembly<'_, '_>) -> Result<Vec<ObjectId>, SafetyError> {
    let mut lexer = Lexer {
        bytes: array,
        position: 0,
    };
    let mut previous: [&[u8]; 2] = [b"", b""];
    let mut ids = Vec::new();
    let mut seen = BTreeSet::new();
    while let Some(token) = lexer.syntax_token(assembly.control)? {
        if let (b"R", Some(number), Some(generation)) =
            (token, parse_u32(previous[0]), parse_u16(previous[1]))
        {
            let id = ObjectId { number, generation };
            if seen.insert(id) {
                ids.push(id);
            }
        }
        previous = [previous[1], token];
    }
    Ok(ids)
}

pub(super) fn annotation_hidden(
    dict: &[u8],
    assembly: &PdfAssembly<'_, '_>,
) -> Result<bool, SafetyError> {
    let objects = assembly.objects;
    let flags = dictionary_entry(dict, b"/F", assembly.control)?;
    let flags = match flags.map(integer_value) {
        Some(Err(_)) => flags
            .and_then(first_reference)
            .and_then(|id| objects.get(&id))
            .map(|flags| flags.dict),
        _ => flags,
    };
    let flags = flags.and_then(|value| integer_value(value).ok());
    Ok(flags.unwrap_or(0) & HIDDEN_ANNOTATION_FLAGS != 0)
}

fn annotation_item(
    id: ObjectId,
    canvas: CanvasSize,
    origin: [f64; 2],
    assembly: &mut PdfAssembly<'_, '_>,
    repaired_values: &mut usize,
) -> Result<Option<TextItem>, SafetyError> {
    let _guard = assembly
        .budget
        .resolve(PdfObjectRef::new(id.number, id.generation))?;
    let control = assembly.control;
    let Some(object) = assembly.objects.get(&id) else {
        return Ok(None);
    };
    let integer = |value: Option<&[u8]>| value.and_then(|value| integer_value(value).ok());
    if annotation_hidden(object.dict, assembly)? {
        return Ok(None);
    }
    let value = match dictionary_entry(object.dict, b"/Subtype", control)? {
        Some(b"/FreeText") => dictionary_entry(object.dict, b"/Contents", control)?,
        Some(b"/Widget") => {
            let parent = dictionary_entry(object.dict, b"/Parent", control)?
                .and_then(first_reference)
                .and_then(|id| assembly.objects.get(&id))
                .map(|parent| parent.dict);
            let inherited = |key: &[u8]| -> Result<Option<&[u8]>, SafetyError> {
                match dictionary_entry(object.dict, key, control)? {
                    Some(value) => Ok(Some(value)),
                    None => {
                        parent.map_or(Ok(None), |parent| dictionary_entry(parent, key, control))
                    }
                }
            };
            let text_field = matches!(inherited(b"/FT")?, Some(b"/Tx" | b"/Ch"));
            let password = integer(inherited(b"/Ff")?).unwrap_or(0) & PASSWORD_FIELD_FLAG != 0;
            if !text_field || password {
                return Ok(None);
            }
            inherited(b"/V")?
        }
        _ => return Ok(None),
    };
    let Some(rect) = dictionary_entry(object.dict, b"/Rect", control)?.and_then(numbers_in_array)
    else {
        return Ok(None);
    };
    let strings = match value {
        Some(value) => annotation_strings(value, assembly)?,
        None => Vec::new(),
    };
    if strings.is_empty() {
        return Ok(None);
    }
    let mut repaired = false;
    let mut decoded = Vec::with_capacity(strings.len().min(MAX_PREALLOCATED_ITEMS));
    for raw in &strings {
        control.checkpoint()?;
        let (string, lossy) = decode_text_string_lossy(raw);
        repaired |= lossy;
        decoded.push(string);
    }
    let decoded = decoded.join(", ");
    let text = decoded.split_whitespace().collect::<Vec<_>>().join(" ");
    let (left, right) = (
        rect[0].min(rect[2]) - origin[0],
        rect[0].max(rect[2]) - origin[0],
    );
    let (bottom, top) = (
        rect[1].min(rect[3]) - origin[1],
        rect[1].max(rect[3]) - origin[1],
    );
    let page_width = canvas.width_emu as f64 / EMU_PER_POINT;
    let page_height = canvas.height_emu as f64 / EMU_PER_POINT;
    if text.is_empty()
        || right <= left
        || top <= bottom
        || right <= 0.0
        || top <= 0.0
        || left >= page_width
        || bottom >= page_height
    {
        return Ok(None);
    }
    *repaired_values += usize::from(repaired);
    assembly.budget.text(text.len() as u64)?;
    assembly.budget.retain(text.len() as u64 + 1)?;
    let font_size = (top - bottom).min(ANNOTATION_FONT_SIZE);
    let baseline = (top + bottom) / 2.0 - font_size * 0.35;
    let item = (|| -> Result<TextItem, SafetyError> {
        Ok(TextItem {
            x_emu: points_to_emu(left.max(0.0))?,
            y_emu: (canvas.height_emu - points_to_emu(baseline + font_size)?).max(0),
            width_emu: points_to_emu(approximate_width(&text, font_size))?.max(1),
            height_emu: points_to_emu(font_size)?,
            faces: Vec::new(),
            extents: Vec::new(),
            links: Vec::new(),
            mcid: None,
            text,
        })
    })();
    Ok(item.ok())
}
