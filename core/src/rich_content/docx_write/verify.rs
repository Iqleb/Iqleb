use std::collections::{BTreeMap, BTreeSet};
use std::io::Read;

use quick_xml::events::{BytesStart, Event};
use quick_xml::{Reader, XmlVersion};
use zip::ZipArchive;

use super::*;

const RELATIONSHIPS_CONTENT_TYPE: &str = "application/vnd.openxmlformats-package.relationships+xml";
const OFFICE_DOCUMENT: &str = "/officeDocument";
const IMAGE_RELATIONSHIP: &str = "/image";
const CHECKPOINT_EVENTS: u32 = 1024;
const MAX_PART_BYTES: u64 = 64 * 1024 * 1024;
const MAX_PART_READ: u64 = MAX_PART_BYTES + 1;
const SNIPPET_CHARS: usize = 40;

pub fn verify_docx_structure(document: &Document, docx: &Path) -> Result<(), DocxWriteError> {
    verify_staged(document, docx, &WorkControl::default())
}

pub(super) fn verify_staged(
    document: &Document,
    path: &Path,
    control: &WorkControl,
) -> Result<(), DocxWriteError> {
    let max_entries = ProcessingLimits::default().package.max_entries;
    let file = File::open(path).map_err(|source| io_error(path, source))?;
    let mut archive = ZipArchive::new(file).map_err(|error| {
        fail(
            "package",
            format!("the output is not a readable ZIP: {error}"),
        )
    })?;
    if archive.len() as u64 > max_entries {
        return Err(fail(
            "package",
            "the package holds more entries than the limit",
        ));
    }
    let mut names = BTreeSet::new();
    for index in 0..archive.len() {
        let name = archive
            .by_index_raw(index)
            .map_err(|error| fail("package", format!("an entry is unreadable: {error}")))?
            .name()
            .map_err(|error| fail("package", format!("an entry name is unreadable: {error}")))?
            .into_owned();
        if !name.ends_with('/') && !names.insert(name.clone()) {
            return Err(fail("package", format!("part '{name}' appears twice")));
        }
    }
    control.checkpoint().map_err(map_safety)?;

    let mut parts = Parts { archive };
    check_content_types(&mut parts, &names)?;
    control.checkpoint().map_err(map_safety)?;
    let relationships = check_relationships(&mut parts, &names)?;
    control.checkpoint().map_err(map_safety)?;
    let body = scan_body(&parts.read("word/document.xml")?, control)?;
    check_body_references(&body, &relationships)?;
    check_images(&mut parts, &relationships, control)?;
    check_body_text(document, &body)
}

fn fail(stage: &'static str, message: impl Into<String>) -> DocxWriteError {
    DocxWriteError::refused("verification-failed", stage, message)
}

struct Parts {
    archive: ZipArchive<File>,
}

impl Parts {
    fn read(&mut self, name: &str) -> Result<Vec<u8>, DocxWriteError> {
        let file = self
            .archive
            .by_name(name)
            .map_err(|error| fail("package", format!("part '{name}' is unreadable: {error}")))?;
        let mut bytes = Vec::new();
        file.take(MAX_PART_READ)
            .read_to_end(&mut bytes)
            .map_err(|error| fail("package", format!("part '{name}' is damaged: {error}")))?;
        if bytes.len() as u64 > MAX_PART_BYTES {
            return Err(fail(
                "package",
                format!("part '{name}' exceeds the size limit"),
            ));
        }
        Ok(bytes)
    }
}

fn attribute(element: &BytesStart<'_>, key: &str) -> Option<String> {
    element
        .attributes()
        .flatten()
        .find(|attribute| attribute.key.as_ref() == key)
        .and_then(|attribute| {
            attribute
                .normalized_value(XmlVersion::Implicit1_0)
                .ok()
                .map(|value| value.into_owned())
        })
}

fn elements(
    xml: &[u8],
    stage: &'static str,
    mut visit: impl FnMut(&Event<'_>) -> Result<(), DocxWriteError>,
) -> Result<(), DocxWriteError> {
    let mut reader = Reader::from_reader(xml);
    loop {
        let event = reader
            .read_event()
            .map_err(|error| fail(stage, format!("an XML part is malformed: {error}")))?;
        if matches!(event, Event::Eof) {
            return Ok(());
        }
        visit(&event)?;
    }
}

fn check_content_types(parts: &mut Parts, names: &BTreeSet<String>) -> Result<(), DocxWriteError> {
    if !names.contains("[Content_Types].xml") {
        return Err(fail(
            "content-types",
            "[Content_Types].xml is missing, so every part has no content type",
        ));
    }
    let mut defaults = BTreeMap::new();
    let mut overrides = BTreeMap::new();
    let xml = parts.read("[Content_Types].xml")?;
    elements(&xml, "content-types", |event| {
        if let Event::Start(element) | Event::Empty(element) = event {
            let content_type = attribute(element, "ContentType");
            match (element.local_name().as_ref(), content_type) {
                ("Default", Some(content_type)) => {
                    if let Some(extension) = attribute(element, "Extension") {
                        defaults.insert(extension.to_ascii_lowercase(), content_type);
                    }
                }
                ("Override", Some(content_type)) => {
                    if let Some(part) = attribute(element, "PartName") {
                        overrides.insert(part, content_type);
                    }
                }
                _ => {}
            }
        }
        Ok(())
    })?;
    for part in overrides.keys() {
        if !names.contains(part.trim_start_matches('/')) {
            return Err(fail(
                "content-types",
                format!("the content type override for '{part}' names a part that is not in the package"),
            ));
        }
    }
    for name in names
        .iter()
        .filter(|name| name.as_str() != "[Content_Types].xml")
    {
        let extension = name
            .rsplit_once('.')
            .map(|(_, extension)| extension.to_ascii_lowercase());
        let declared = overrides.get(&format!("/{name}")).or_else(|| {
            extension
                .as_ref()
                .and_then(|extension| defaults.get(extension))
        });
        if declared.is_none() {
            return Err(fail(
                "content-types",
                format!("part '{name}' has no content type"),
            ));
        }
    }
    if overrides.get("/word/document.xml").map(String::as_str) != Some(DOCX_MAIN_CONTENT_TYPE) {
        return Err(fail(
            "content-types",
            "word/document.xml does not declare the main document content type",
        ));
    }
    if defaults.get("rels").map(String::as_str) != Some(RELATIONSHIPS_CONTENT_TYPE) {
        return Err(fail(
            "content-types",
            "the rels extension does not declare the relationships content type",
        ));
    }
    Ok(())
}

struct Relationship {
    kind: String,
    target: Option<String>,
}

fn resolve(source_directory: &str, target: &str) -> Option<String> {
    let mut parts: Vec<&str> = if target.starts_with('/') {
        Vec::new()
    } else {
        source_directory
            .split('/')
            .filter(|part| !part.is_empty())
            .collect()
    };
    for component in target.split('/') {
        match component {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            other => parts.push(other),
        }
    }
    Some(parts.join("/"))
}

fn check_relationships(
    parts: &mut Parts,
    names: &BTreeSet<String>,
) -> Result<BTreeMap<String, Relationship>, DocxWriteError> {
    let mut document_relationships = BTreeMap::new();
    let mut office_document_target = None;
    if !names.contains("_rels/.rels") {
        return Err(fail(
            "relationships",
            "the package has no root relationships part",
        ));
    }
    for rels_name in names
        .iter()
        .filter(|name| name.ends_with(".rels") && name.contains("_rels/"))
    {
        let (folder, file) = rels_name.rsplit_once("_rels/").unwrap_or(("", rels_name));
        let source = file.trim_end_matches(".rels");
        let source_directory = folder.trim_end_matches('/').to_owned();
        let source_is_package = source.is_empty();
        let xml = parts.read(rels_name)?;
        let mut ids = BTreeSet::new();
        let mut parsed = BTreeMap::new();
        elements(&xml, "relationships", |event| {
            if let Event::Start(element) | Event::Empty(element) = event {
                if element.local_name().as_ref() != "Relationship" {
                    return Ok(());
                }
                let id = attribute(element, "Id").ok_or_else(|| {
                    fail(
                        "relationships",
                        format!("a relationship in '{rels_name}' has no Id"),
                    )
                })?;
                if !ids.insert(id.clone()) {
                    return Err(fail(
                        "relationships",
                        format!("relationship id '{id}' is repeated in '{rels_name}'"),
                    ));
                }
                let kind = attribute(element, "Type").unwrap_or_default();
                let target = attribute(element, "Target").ok_or_else(|| {
                    fail(
                        "relationships",
                        format!("relationship '{id}' in '{rels_name}' has no Target"),
                    )
                })?;
                let external = attribute(element, "TargetMode").as_deref() == Some("External");
                let resolved = if external {
                    None
                } else {
                    let resolved = resolve(&source_directory, &target).ok_or_else(|| {
                        fail(
                            "relationships",
                            format!(
                                "relationship '{id}' targets '{target}', which leaves the package"
                            ),
                        )
                    })?;
                    if !names.contains(&resolved) {
                        return Err(fail(
                            "relationships",
                            format!("relationship '{id}' in '{rels_name}' targets '{resolved}', which is not in the package"),
                        ));
                    }
                    Some(resolved)
                };
                if source_is_package && kind.ends_with(OFFICE_DOCUMENT) {
                    office_document_target = resolved.clone();
                }
                parsed.insert(
                    id,
                    Relationship {
                        kind,
                        target: resolved,
                    },
                );
            }
            Ok(())
        })?;
        if !source_is_package
            && !names.contains(&resolve(&source_directory, source).unwrap_or_default())
        {
            return Err(fail(
                "relationships",
                format!("'{rels_name}' belongs to a part that is not in the package"),
            ));
        }
        if rels_name == "word/_rels/document.xml.rels" {
            document_relationships = parsed;
        }
    }
    if office_document_target.as_deref() != Some("word/document.xml") {
        return Err(fail(
            "relationships",
            "the root relationships do not point at word/document.xml",
        ));
    }
    Ok(document_relationships)
}

#[derive(Default, PartialEq, Eq, Debug)]
struct Shape {
    tables: usize,
    cells: usize,
    images: usize,
    links: usize,
}

struct Body {
    paragraphs: Vec<String>,
    shape: Shape,
    references: Vec<String>,
}

fn scan_body(xml: &[u8], control: &WorkControl) -> Result<Body, DocxWriteError> {
    let mut body = Body {
        paragraphs: Vec::new(),
        shape: Shape::default(),
        references: Vec::new(),
    };
    let mut open: Vec<String> = Vec::new();
    let mut in_text = false;
    let mut events = 0u32;
    elements(xml, "text", |event| {
        events += 1;
        if events.is_multiple_of(CHECKPOINT_EVENTS) {
            control.checkpoint().map_err(map_safety)?;
        }
        match event {
            Event::Start(element) | Event::Empty(element) => {
                for attribute in element.attributes().flatten() {
                    if matches!(attribute.key.as_ref(), "r:id" | "r:embed" | "r:link") {
                        if let Ok(value) = attribute.normalized_value(XmlVersion::Implicit1_0) {
                            body.references.push(value.into_owned());
                        }
                    }
                }
                let is_start = matches!(event, Event::Start(_));
                match element.local_name().as_ref() {
                    "p" if is_start => open.push(String::new()),
                    "t" => in_text = is_start,
                    "tab" => open.last_mut().into_iter().for_each(|text| text.push('\t')),
                    "br" if attribute(element, "w:type").is_none() => {
                        open.last_mut().into_iter().for_each(|text| text.push('\n'));
                    }
                    "tbl" => body.shape.tables += 1,
                    "tc" => body.shape.cells += 1,
                    "blip" => body.shape.images += 1,
                    "hyperlink" => body.shape.links += 1,
                    _ => {}
                }
            }
            Event::End(element) => match element.local_name().as_ref() {
                "t" => in_text = false,
                "p" => {
                    if let Some(text) = open.pop().filter(|text| !text.is_empty()) {
                        body.paragraphs.push(text);
                    }
                }
                _ => {}
            },
            Event::Text(text) if in_text => open
                .last_mut()
                .into_iter()
                .for_each(|open| open.push_str(text)),
            Event::GeneralRef(reference) if in_text => {
                let resolved = if reference.is_char_ref() {
                    reference.resolve_char_ref().ok().flatten()
                } else {
                    let name: &str = reference;
                    quick_xml::escape::resolve_predefined_entity(name)
                        .and_then(|text| text.chars().next())
                };
                let resolved =
                    resolved.ok_or_else(|| fail("text", "a text entity cannot be resolved"))?;
                open.last_mut()
                    .into_iter()
                    .for_each(|open| open.push(resolved));
            }
            _ => {}
        }
        Ok(())
    })?;
    Ok(body)
}

fn check_body_references(
    body: &Body,
    relationships: &BTreeMap<String, Relationship>,
) -> Result<(), DocxWriteError> {
    match body.references.iter().find(|id| !relationships.contains_key(*id)) {
        Some(id) => Err(fail(
            "relationships",
            format!("word/document.xml refers to relationship '{id}', which word/_rels/document.xml.rels does not define"),
        )),
        None => Ok(()),
    }
}

fn check_images(
    parts: &mut Parts,
    relationships: &BTreeMap<String, Relationship>,
    control: &WorkControl,
) -> Result<(), DocxWriteError> {
    let mut checked = BTreeSet::new();
    for relationship in relationships
        .values()
        .filter(|relationship| relationship.kind.ends_with(IMAGE_RELATIONSHIP))
    {
        let Some(target) = relationship.target.as_deref() else {
            continue;
        };
        if !checked.insert(target.to_owned()) {
            continue;
        }
        control.checkpoint().map_err(map_safety)?;
        let bytes = parts.read(target)?;
        iqleb_image::decode_from_memory(&bytes).map_err(|error| {
            fail(
                "images",
                format!("image part '{target}' does not decode: {error}"),
            )
        })?;
    }
    Ok(())
}

fn model_text(document: &Document) -> (Vec<String>, Shape) {
    let mut paragraphs = Vec::new();
    let mut shape = Shape::default();
    let mut push = |paragraph: &Paragraph, shape: &mut Shape| {
        shape.links += paragraph
            .runs
            .iter()
            .filter(|run| run.link.is_some())
            .count();
        let text: String = paragraph.runs.iter().map(|run| run.text.as_str()).collect();
        if !text.is_empty() {
            paragraphs.push(text);
        }
    };
    for block in document.sections.iter().flat_map(|section| &section.blocks) {
        match block {
            DocumentBlock::Paragraph(paragraph) => push(paragraph, &mut shape),
            DocumentBlock::Table(table) => {
                shape.tables += 1;
                for cell in table.rows.iter().flat_map(|row| &row.cells) {
                    shape.cells += 1;
                    cell.paragraphs
                        .iter()
                        .for_each(|paragraph| push(paragraph, &mut shape));
                }
            }
            DocumentBlock::Image(_) => shape.images += 1,
            DocumentBlock::PageBreak => {}
        }
    }
    (paragraphs, shape)
}

fn snippet(text: &str) -> String {
    let head: String = text.chars().take(SNIPPET_CHARS).collect();
    if text.chars().count() > SNIPPET_CHARS {
        format!("{head}…")
    } else {
        head
    }
}

fn check_body_text(document: &Document, body: &Body) -> Result<(), DocxWriteError> {
    let (expected, shape) = model_text(document);
    if expected.len() != body.paragraphs.len() {
        return Err(fail(
            "text",
            format!(
                "the output holds {} text paragraphs but the converted document has {}",
                body.paragraphs.len(),
                expected.len()
            ),
        ));
    }
    if let Some(index) = expected
        .iter()
        .zip(&body.paragraphs)
        .position(|(want, found)| want != found)
    {
        return Err(fail(
            "text",
            format!(
                "text paragraph {} reads '{}' but the converted document has '{}'",
                index + 1,
                snippet(&body.paragraphs[index]),
                snippet(&expected[index])
            ),
        ));
    }
    if shape != body.shape {
        return Err(fail(
            "text",
            format!(
                "the output holds {:?} (tables, cells, images, links) that differ from the converted document's {:?}",
                body.shape, shape
            ),
        ));
    }
    Ok(())
}
