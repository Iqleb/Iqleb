use super::*;

pub(in crate::rich_content::pdf) fn page_order_from_tree<'a>(
    catalog: &RawObject<'a>,
    objects: &'a BTreeMap<ObjectId, RawObject<'a>>,
    budget: &mut PdfBudget<'_>,
    control: &WorkControl,
) -> Result<Vec<(ObjectId, PageAttributes<'a>)>, SafetyError> {
    let root = object_ref_after(catalog.dict, b"/Pages")
        .ok_or_else(|| malformed("PDF catalog has no direct Pages reference"))?;
    let mut pages = Vec::new();
    let mut seen = BTreeSet::new();
    collect_page_tree(
        root, [None; 4], objects, budget, control, &mut seen, &mut pages,
    )?;
    if pages.is_empty() {
        return Err(malformed("PDF page tree contains no page dictionaries"));
    }
    Ok(pages)
}

pub(super) fn page_node_kind(
    object: &RawObject<'_>,
    control: &WorkControl,
) -> Result<Option<&'static [u8]>, SafetyError> {
    match object.kind {
        Some(b"/Page") => return Ok(Some(b"/Page")),
        Some(b"/Pages") => return Ok(Some(b"/Pages")),
        Some(_) => return Ok(None),
        None => {}
    }
    if dictionary_has_key(object.dict, b"Kids", control)? {
        return Ok(Some(b"/Pages"));
    }
    if !dictionary_has_key(object.dict, b"Parent", control)? {
        return Ok(None);
    }
    for key in [&b"Contents"[..], b"MediaBox", b"Resources"] {
        if dictionary_has_key(object.dict, key, control)? {
            return Ok(Some(b"/Page"));
        }
    }
    Ok(None)
}

pub(super) fn collect_page_tree<'a>(
    id: ObjectId,
    mut attributes: PageAttributes<'a>,
    objects: &'a BTreeMap<ObjectId, RawObject<'a>>,
    budget: &mut PdfBudget<'_>,
    control: &WorkControl,
    seen: &mut BTreeSet<ObjectId>,
    pages: &mut Vec<(ObjectId, PageAttributes<'a>)>,
) -> Result<(), SafetyError> {
    if !seen.insert(id) {
        return Err(malformed("duplicate or cyclic PDF page-tree object"));
    }
    let _guard = budget.resolve(PdfObjectRef::new(id.number, id.generation))?;
    let object = objects
        .get(&id)
        .ok_or_else(|| malformed("page-tree object reference is missing"))?;
    let node = page_node_kind(object, control)?
        .ok_or_else(|| malformed("page tree contains an object that is not Page or Pages"))?;
    for (value, key) in attributes.iter_mut().zip(INHERITABLE_PAGE_KEYS) {
        *value = dictionary_entry(object.dict, key, control)?.or(*value);
    }
    if node == b"/Page" {
        pages.push((id, attributes));
        return Ok(());
    }
    let kids_reference = dictionary_entry(object.dict, b"/Kids", control)?
        .filter(|value| !value.starts_with(b"["))
        .and_then(first_reference);
    let children = match kids_reference {
        Some(kids) => {
            let array = objects
                .get(&kids)
                .map(|object| object.dict)
                .filter(|dict| dict.starts_with(b"["))
                .ok_or_else(|| malformed("Pages /Kids reference is not an array"))?;
            references_in_array(array)?
        }
        None => direct_references_in_array_after(object.dict, b"/Kids")?,
    };
    budget.retain((children.len() * std::mem::size_of::<ObjectId>()) as u64)?;
    if children.is_empty() {
        return Err(malformed("Pages dictionary has an empty Kids array"));
    }
    for child in children {
        collect_page_tree(child, attributes, objects, budget, control, seen, pages)?;
    }
    Ok(())
}
