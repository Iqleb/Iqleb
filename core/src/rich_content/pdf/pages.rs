use super::*;

#[cfg(test)]
pub(in crate::rich_content) fn parse_pdf(
    bytes: &[u8],
    limits: &ProcessingLimits,
    control: &WorkControl,
) -> Result<PdfImportReport, SafetyError> {
    parse_pdf_pages(bytes, limits, control, &mut |_| Ok(()), false)
}

pub(super) fn parse_pdf_pages(
    bytes: &[u8],
    limits: &ProcessingLimits,
    control: &WorkControl,
    on_page: PageCheck<'_>,
    positioned: bool,
) -> Result<PdfImportReport, SafetyError> {
    let mut budget = PdfBudget::new(limits.pdf, control);
    reject_trailer_encryption(bytes, &budget, control)?;
    let scanned = scan_objects(bytes, &mut budget, control)?;
    reject_encrypted_xref_streams(&scanned, &budget, control)?;
    let object_streams = decode_object_streams(&scanned, bytes.len() as u64, &mut budget, control)?;
    check_xref_streams(&scanned, &object_streams, &mut budget, control)?;
    let mut objects = scanned;
    join_object_streams(&mut objects, &object_streams, control)?;
    let _entry_cache = EntryCacheScope::new(
        std::iter::once(bytes).chain(object_streams.iter().map(ObjectStream::data)),
    );
    let attachments = reject_encrypted_xref_streams_and_actions(&objects, &budget, control)?;
    let catalog = find_catalog(bytes, &objects, control)?;

    let (metadata, diagnostics) =
        extract_metadata(bytes, &objects, catalog.dict, &mut budget, control)?;
    let mut pages = Vec::new();
    let mut outlines = Vec::new();

    let page_order = page_order_from_tree(catalog, &objects, &mut budget, control)?;
    let tags = match positioned {
        true => Tags::default(),
        false => read_tags(catalog, &objects, control)?,
    };
    let mut assembly = PdfAssembly {
        objects: &objects,
        budget,
        content_streams: BTreeMap::new(),
        content_stream_bytes: 0,
        page: 0,
        annotation_arrays: BTreeMap::new(),
        media: BTreeMap::new(),
        media_bytes: 0,
        omitted_images: BTreeMap::new(),
        diagnostics,
        control,
        inline_omitted: InlineTally::default(),
        inline_decoded: InlineTally::default(),
        inline_unreadable: InlineTally::default(),
        optional: OptionalContent::new(&objects, catalog.dict, control)?,
        layers_hidden: InlineTally::default(),
        layers_unresolved: InlineTally::default(),
        invisible_text: InlineTally::default(),
        invisible_pages: 0,
        kept_invisible_text: InlineTally::default(),
        kept_invisible_pages: 0,
        page_warnings: BTreeMap::new(),
        outside: OutsideTally::default(),
        validated_parents: BTreeSet::new(),
        font_entries: Rc::default(),
        xobject_names: Rc::default(),
        named_spaces: Rc::default(),
        vector_paints: Vec::new(),
        drawn_pages: Vec::new(),
        ruled_table_pages: Vec::new(),
        positioned,
        page_links: Vec::new(),
        link_extents: false,
    };

    for (page_index, (page_id, attributes)) in page_order.into_iter().enumerate() {
        control.checkpoint()?;
        assembly.budget.page()?;
        validate_page_parent(
            page_id,
            assembly.objects,
            &mut assembly.validated_parents,
            &mut assembly.budget,
            control,
        )?;
        let page_number = u32::try_from(page_index + 1).map_err(|_| {
            SafetyError::limit("pdf-pages", "pages", u64::MAX, limits.pdf.max_pages)
        })?;
        assembly.page = page_number;
        assembly.page_links = Vec::new();
        assembly.link_extents = false;
        let mut _link_work = None;
        let raw_page = assembly
            .objects
            .get(&page_id)
            .expect("page id came from object map");
        let [crop_box, media_box, rotate, resources] = attributes;
        let (canvas, origin, rotation) = page_geometry(
            crop_box,
            media_box,
            rotate,
            assembly.objects,
            &mut assembly.budget,
            control,
        )?;
        let (content, mut lines) = match dictionary_value(raw_page.dict, b"/Contents", control)? {
            Some(value) => {
                let decoded = decode_page_contents(value, &mut assembly)?;
                let links = match positioned {
                    true => Vec::new(),
                    false => read_page_links(raw_page.dict, canvas, origin, &mut assembly)?,
                };
                if !positioned {
                    let work = match links.is_empty() {
                        true => extent_work_bytes(),
                        false => link_work_bytes(),
                    };
                    _link_work = Some(assembly.budget.retain_scoped(work)?);
                    assembly.link_extents = true;
                    assembly.page_links = links;
                }
                let before_parse = assembly.budget.snapshot();
                let mut operations =
                    parse_page(&decoded, resources, canvas, origin, false, &mut assembly)?;
                assembly
                    .layers_hidden
                    .add_many(page_number, operations.hidden);
                assembly
                    .layers_unresolved
                    .add_many(page_number, operations.unresolved);
                reject_undecoded_fonts(
                    &operations.fonts,
                    resources,
                    assembly.objects,
                    &assembly.font_entries,
                    &mut assembly.budget,
                    assembly.control,
                )?;
                add_annotation_text(
                    page_number,
                    raw_page.dict,
                    canvas,
                    origin,
                    &mut operations.text,
                    &mut assembly,
                )?;
                let raw_resources = resources;
                let resources = page_resources(
                    resources,
                    assembly.objects,
                    &assembly.xobject_names,
                    &mut assembly.budget,
                    assembly.control,
                )?;
                assemble_page(
                    page_number,
                    canvas,
                    operations,
                    resources,
                    &mut assembly,
                    |assembly| {
                        assembly.budget.restore(before_parse);
                        let mut kept =
                            parse_page(&decoded, raw_resources, canvas, origin, true, assembly)?;
                        reject_undecoded_fonts(
                            &kept.fonts,
                            raw_resources,
                            assembly.objects,
                            &assembly.font_entries,
                            &mut assembly.budget,
                            assembly.control,
                        )?;
                        Ok(std::mem::take(&mut kept.text))
                    },
                )?
            }
            None => {
                let mut text = Vec::new();
                add_annotation_text(
                    page_number,
                    raw_page.dict,
                    canvas,
                    origin,
                    &mut text,
                    &mut assembly,
                )?;
                let text = clean_page_text(page_number, text, &mut assembly)?;
                let (content, lines, columns_read, _) = semantic_page_content(
                    text,
                    Vec::new(),
                    positioned.then_some(canvas),
                    canvas,
                    &[],
                )?;
                if columns_read {
                    warn_page(&mut assembly, page_number, PageWarning::ColumnOrder, 1)?;
                }
                (content, lines)
            }
        };
        for line in &mut lines {
            control.checkpoint()?;
            line.tag = line.mcid.and_then(|mcid| tags.get(page_id, mcid));
        }
        outlines.push(lines);
        let document_page = DocumentPage {
            number: page_number,
            canvas,
            rotation_degrees: rotation,
            content,
        };
        on_page(&document_page)?;
        pages.push(document_page);
    }

    if !positioned {
        infer_outline(&mut pages, &outlines, !tags.is_empty());
    }
    refresh_page_summaries(&mut assembly)?;
    warn_inline_images(&mut assembly)?;
    warn_outside_page(&mut assembly)?;
    warn_optional_content(&mut assembly)?;
    warn_invisible_text(&mut assembly)?;
    warn_attachments(&mut assembly, attachments)?;
    let document = Document {
        metadata,
        media: assembly.media,
        header_footers: BTreeMap::new(),
        sections: Vec::new(),
        pages,
        diagnostics: assembly.diagnostics,
    };
    document.validate().map_err(|error| {
        SafetyError::new(
            SafetyCode::Malformed,
            "pdf-model",
            format!("PDF subset produced an invalid canonical document: {error:?}"),
        )
    })?;
    Ok(PdfImportReport {
        input_bytes: bytes.len() as u64,
        pages: document.pages.len(),
        vector_paints: assembly.vector_paints,
        drawn_pages: assembly.drawn_pages,
        ruled_table_pages: assembly.ruled_table_pages,
        document,
    })
}
