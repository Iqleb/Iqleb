use super::*;

const MAX_PREALLOCATED_BYTES: usize = 1 << 20;

pub(in crate::rich_content::pdf) fn decoded_name(name: &[u8]) -> Result<Vec<u8>, SafetyError> {
    let mut decoded = Vec::with_capacity(name.len().min(MAX_PREALLOCATED_BYTES));
    let mut bytes = name.iter();
    while let Some(&byte) = bytes.next() {
        if byte != b'#' {
            decoded.push(byte);
            continue;
        }
        let mut digit = || bytes.next().and_then(|byte| (*byte as char).to_digit(16));
        let (Some(high), Some(low)) = (digit(), digit()) else {
            return Err(unsupported_content("malformed PDF name escape"));
        };
        decoded.push((high * 16 + low) as u8);
    }
    Ok(decoded)
}

pub(in crate::rich_content::pdf) fn unescaped_name(name: &str) -> String {
    if !name.contains('#') {
        return name.to_owned();
    }
    decoded_name(name.as_bytes())
        .ok()
        .and_then(|decoded| String::from_utf8(decoded).ok())
        .unwrap_or_else(|| name.to_owned())
}

pub(in crate::rich_content::pdf) fn validate_page_parent(
    page_id: ObjectId,
    objects: &BTreeMap<ObjectId, RawObject<'_>>,
    validated: &mut BTreeSet<ObjectId>,
    budget: &mut PdfBudget<'_>,
    control: &WorkControl,
) -> Result<(), SafetyError> {
    let mut current = page_id;
    let mut seen = BTreeSet::new();
    loop {
        if validated.contains(&current) {
            validated.extend(seen);
            return Ok(());
        }
        if !seen.insert(current) {
            return Err(malformed("cyclic PDF page-parent relationship"));
        }
        let _guard = budget.resolve(PdfObjectRef::new(current.number, current.generation))?;
        let object = objects
            .get(&current)
            .ok_or_else(|| malformed("page-parent object reference is missing"))?;
        let Some(parent) = object_ref_after(object.dict, b"/Parent") else {
            return if current == page_id {
                Err(malformed("page dictionary has no parent"))
            } else if page_node_kind(object, control)? == Some(b"/Pages") {
                validated.extend(seen);
                Ok(())
            } else {
                Err(malformed("page-parent chain does not end at Pages"))
            };
        };
        current = parent;
    }
}

pub(in crate::rich_content::pdf) fn page_geometry(
    crop_box: Option<&[u8]>,
    media_box: Option<&[u8]>,
    rotate: Option<&[u8]>,
    objects: &BTreeMap<ObjectId, RawObject<'_>>,
    budget: &mut PdfBudget<'_>,
    control: &WorkControl,
) -> Result<(CanvasSize, [f64; 2], u16), SafetyError> {
    let mut crop_refusal = None;
    let crop_box = match crop_box.map(|value| resolved_box(value, objects, budget, control)) {
        Some(Err(error)) if error.code() == SafetyCode::Malformed => {
            crop_refusal = Some(error);
            None
        }
        Some(result) => result?,
        None => None,
    };
    let values = match crop_box {
        Some(values) => values,
        None => match media_box {
            Some(value) => resolved_box(value, objects, budget, control)?,
            None => None,
        }
        .ok_or_else(|| {
            crop_refusal.unwrap_or_else(|| malformed("page has no valid CropBox or MediaBox"))
        })?,
    };
    let values = [
        values[0].min(values[2]),
        values[1].min(values[3]),
        values[0].max(values[2]),
        values[1].max(values[3]),
    ];
    let width = values[2] - values[0];
    let height = values[3] - values[1];
    let canvas = CanvasSize {
        width_emu: points_to_emu(width)?,
        height_emu: points_to_emu(height)?,
    };
    if canvas.width_emu <= 0 || canvas.height_emu <= 0 {
        return Err(malformed("page box has non-positive dimensions"));
    }
    let rotation = rotate
        .map(integer_value)
        .transpose()?
        .unwrap_or(0)
        .rem_euclid(360);
    if rotation % 90 != 0 {
        return Err(unsupported("page rotation is not a multiple of 90"));
    }
    Ok((canvas, [values[0], values[1]], rotation as u16))
}

pub(in crate::rich_content::pdf) fn resource_category<'a>(
    resources: Option<&'a [u8]>,
    key: &[u8],
    objects: &'a BTreeMap<ObjectId, RawObject<'a>>,
    control: &WorkControl,
) -> Result<Option<&'a [u8]>, SafetyError> {
    let Some(resources) = resources else {
        return Ok(None);
    };
    let bytes = match first_reference(resources) {
        Some(id) => {
            objects
                .get(&id)
                .ok_or_else(|| malformed("page resources reference is missing"))?
                .dict
        }
        None => resources,
    };
    let Some(entry) = dictionary_entry(bytes, key, control)? else {
        return Ok(None);
    };
    if entry.starts_with(b"<<") {
        return Ok(Some(entry));
    }
    let id = first_reference(entry)
        .ok_or_else(|| malformed("resource category dictionary is malformed"))?;
    Ok(Some(
        objects
            .get(&id)
            .ok_or_else(|| malformed("resource category dictionary reference is missing"))?
            .dict,
    ))
}

const MAX_RETAINED_TABLES: usize = 64;
const MAX_SEEN_DICTIONARIES: usize = 1 << 16;

pub(in crate::rich_content::pdf) trait RetainedBytes {
    fn retained_bytes(&self) -> u64;
}

impl<V> RetainedBytes for BTreeMap<String, V> {
    fn retained_bytes(&self) -> u64 {
        let per_entry = 2 * (std::mem::size_of::<String>() + std::mem::size_of::<V>()) as u64 + 16;
        self.keys().map(|name| per_entry + name.len() as u64).sum()
    }
}

struct RetainedTable<T> {
    key: (usize, usize),
    table: Rc<T>,
    only_page: Option<u64>,
    _charge: PdfCacheGuard,
}

struct CacheState<T> {
    generation: u64,
    seen: HashMap<(usize, usize), u64, PairState>,
    retained: VecDeque<RetainedTable<T>>,
}

pub(in crate::rich_content::pdf) struct CategoryCache<T>(std::cell::RefCell<CacheState<T>>);

impl<T> Default for CategoryCache<T> {
    fn default() -> Self {
        Self(std::cell::RefCell::new(CacheState {
            generation: 0,
            seen: HashMap::default(),
            retained: VecDeque::new(),
        }))
    }
}

impl<T: RetainedBytes> CategoryCache<T> {
    pub(in crate::rich_content::pdf) fn get(
        &self,
        category: &[u8],
        budget: &mut PdfBudget<'_>,
        build: impl FnOnce() -> Result<T, SafetyError>,
    ) -> Result<Rc<T>, SafetyError> {
        let key = (category.as_ptr() as usize, category.len());
        let mut state = self.0.borrow_mut();
        let generation = budget.cache_generation();
        if state.generation != generation {
            state.generation = generation;
            state.retained.clear();
        }
        let page = budget.current_page();
        state.retained.retain_mut(|entry| {
            if entry.key == key && entry.only_page != Some(page) {
                entry.only_page = None;
            }
            entry.only_page.unwrap_or(page) == page
        });
        if let Some(hit) = state.retained.iter().find(|entry| entry.key == key) {
            return Ok(hit.table.clone());
        }
        let table = Rc::new(build()?);
        let first_page = state.seen.get(&key).copied();
        if first_page.is_none() && state.seen.len() < MAX_SEEN_DICTIONARIES {
            state.seen.insert(key, page);
        }
        if let Some(first_page) = first_page {
            if let Some(charge) = budget.cache_reserve(table.retained_bytes()) {
                if state.retained.len() == MAX_RETAINED_TABLES {
                    state.retained.pop_front();
                }
                state.retained.push_back(RetainedTable {
                    key,
                    table: table.clone(),
                    only_page: (first_page == page).then_some(page),
                    _charge: charge,
                });
            }
        }
        Ok(table)
    }
}

#[cfg(test)]
thread_local! {
    pub(in crate::rich_content::pdf) static CATEGORY_BUILDS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

pub(in crate::rich_content::pdf) type XObjectNames = CategoryCache<BTreeMap<String, ObjectId>>;

pub(in crate::rich_content::pdf) fn page_resources<'a>(
    resources: Option<&'a [u8]>,
    objects: &'a BTreeMap<ObjectId, RawObject<'a>>,
    cache: &XObjectNames,
    budget: &mut PdfBudget<'_>,
    control: &WorkControl,
) -> Result<Rc<BTreeMap<String, ObjectId>>, SafetyError> {
    let Some(entry) = resource_category(resources, b"/XObject", objects, control)? else {
        return Ok(Rc::default());
    };
    cache.get(entry, budget, || xobject_names(entry))
}

fn xobject_names(entry: &[u8]) -> Result<BTreeMap<String, ObjectId>, SafetyError> {
    #[cfg(test)]
    CATEGORY_BUILDS.set(CATEGORY_BUILDS.get() + 1);
    let nested = dictionary_after(entry)
        .ok_or_else(|| malformed("XObject resource dictionary is malformed"))?;
    let mut output = BTreeMap::new();
    let mut position = 0usize;
    while position < nested.len() {
        let Some(slash) = nested[position..].iter().position(|byte| *byte == b'/') else {
            break;
        };
        let name_start = position + slash + 1;
        let name_end = nested[name_start..]
            .iter()
            .position(|byte| is_pdf_delimiter(*byte))
            .map(|offset| name_start + offset)
            .unwrap_or(nested.len());
        if name_end - name_start > MAX_LITERAL_BYTES {
            return Err(SafetyError::limit(
                "pdf-resources",
                "XObject resource name bytes",
                (name_end - name_start) as u64,
                MAX_LITERAL_BYTES as u64,
            ));
        }
        let name = unescaped_name(
            std::str::from_utf8(&nested[name_start..name_end])
                .map_err(|_| unsupported("non-UTF-8 XObject resource name"))?,
        );
        if let Some(reference) = first_reference(&nested[name_end..]) {
            output.insert(name, reference);
        }
        position = name_end;
    }
    Ok(output)
}
