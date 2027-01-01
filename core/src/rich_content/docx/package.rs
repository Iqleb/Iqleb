use super::*;

pub(super) fn safety_error(path: &str, error: SafetyError) -> DocxReadError {
    DocxReadError::Refused {
        path: path.to_owned(),
        code: error.code().as_str(),
        stage: error.stage(),
        message: error.detail().to_owned(),
    }
}

#[derive(Clone, Debug)]
pub(super) struct RelationshipTarget {
    pub(super) relationship_type: String,
    pub(super) target: String,
    pub(super) external_hyperlink: bool,
}

#[derive(Clone, Debug, Default)]
pub(super) struct RelationshipIndex(
    pub(super) BTreeMap<String, BTreeMap<String, RelationshipTarget>>,
);

impl RelationshipIndex {
    pub(super) fn from_manifest(
        manifest: &PackageManifest,
        input: &str,
    ) -> Result<Self, DocxReadError> {
        let mut index = BTreeMap::new();
        for report in manifest.xml_parts() {
            if !report.part().ends_with(".rels") {
                continue;
            }
            let source =
                relationship_source(report.part()).ok_or_else(|| DocxReadError::Refused {
                    path: input.to_owned(),
                    code: "malformed",
                    stage: "docx-relationships",
                    message: "validated relationship part has an invalid location".into(),
                })?;
            let relationships = index.entry(source).or_insert_with(BTreeMap::new);
            for relationship in report.relationships() {
                relationships.insert(
                    relationship.id().to_owned(),
                    RelationshipTarget {
                        relationship_type: relationship.relationship_type().to_owned(),
                        target: relationship.target().to_owned(),
                        external_hyperlink: relationship.is_external_hyperlink(),
                    },
                );
            }
        }
        Ok(Self(index))
    }

    pub(super) fn main_part(&self) -> Result<String, SafetyError> {
        let mut main = self
            .0
            .get("")
            .into_iter()
            .flat_map(BTreeMap::values)
            .filter(|relationship| {
                relationship_type_matches(&relationship.relationship_type, "officeDocument")
            });
        match (main.next(), main.next()) {
            (Some(relationship), None) if !relationship.external_hyperlink => {
                Ok(relationship.target.clone())
            }
            (Some(_), None) => Err(invalid_identity(
                "root officeDocument relationship must resolve locally to the main document part",
            )),
            _ => Err(invalid_identity(
                "DOCX package must have exactly one root officeDocument relationship",
            )),
        }
    }

    pub(super) fn alias_main_part(&mut self, main_part: &str) {
        if main_part != MAIN_PART_ALIAS {
            let relationships = self.0.remove(main_part).unwrap_or_default();
            self.0.insert(MAIN_PART_ALIAS.to_owned(), relationships);
        }
    }

    pub(super) fn first_of_type(&self, source: &str, suffix: &str) -> Option<&RelationshipTarget> {
        self.0
            .get(source)?
            .values()
            .find(|relationship| relationship_type_matches(&relationship.relationship_type, suffix))
    }

    pub(super) fn get(&self, source: &str, id: &str) -> Option<&RelationshipTarget> {
        self.0
            .get(source)
            .and_then(|relationships| relationships.get(id))
    }
}

pub(super) fn related_part(relationships: &RelationshipIndex, kind: &str, default: &str) -> String {
    relationships
        .first_of_type(MAIN_PART_ALIAS, kind)
        .filter(|relationship| !relationship.external_hyperlink)
        .map_or_else(
            || default.to_owned(),
            |relationship| relationship.target.clone(),
        )
}

pub(super) fn relationship_type_matches(relationship_type: &str, suffix: &str) -> bool {
    relationship_type == format!("{TRANSITIONAL_RELATIONSHIP_BASE}{suffix}")
        || relationship_type == format!("{STRICT_RELATIONSHIP_BASE}{suffix}")
}

pub(super) fn require_relationship_type(
    relationship: &RelationshipTarget,
    suffix: &str,
    stage: &'static str,
) -> Result<(), SafetyError> {
    if relationship_type_matches(&relationship.relationship_type, suffix) {
        Ok(())
    } else {
        Err(SafetyError::new(
            SafetyCode::Malformed,
            stage,
            format!("relationship has type incompatible with {suffix}"),
        ))
    }
}

fn invalid_identity(detail: impl Into<String>) -> SafetyError {
    SafetyError::new(SafetyCode::Malformed, "docx-identity", detail)
}

pub(super) fn validate_docx_identity(
    content_types_xml: &[u8],
    document_xml: &[u8],
    main_part: &str,
) -> Result<(), SafetyError> {
    validate_content_types(content_types_xml, main_part)?;
    validate_wordprocessing_root(document_xml, "document", main_part)
}

pub(super) fn validate_content_types(bytes: &[u8], main_part: &str) -> Result<(), SafetyError> {
    let mut reader = Reader::from_reader(Cursor::new(bytes));
    let mut buffer = Vec::new();
    let mut depth = 0usize;
    let mut saw_root = false;
    let mut main_override = None;
    let mut main_default = false;
    let extension = main_part.rsplit_once('.').map(|(_, extension)| extension);
    loop {
        match next_event(&mut reader, &mut buffer).map_err(xml_error)? {
            Event::Start(element) if !saw_root => {
                if element.name().as_ref() != "Types"
                    || attributes(&element)?.get("xmlns").map(String::as_str)
                        != Some(CONTENT_TYPES_NAMESPACE)
                {
                    return Err(invalid_identity(
                        "[Content_Types].xml has an invalid Types root",
                    ));
                }
                saw_root = true;
                depth = 1;
            }
            Event::Start(element) | Event::Empty(element)
                if saw_root && depth == 1 && element.name().as_ref() == "Override" =>
            {
                let values = attributes(&element)?;
                if values
                    .get("PartName")
                    .and_then(|name| name.strip_prefix('/'))
                    == Some(main_part)
                {
                    main_override = Some(
                        main_override == Some(true)
                            || values.get("ContentType").map(String::as_str)
                                == Some(DOCX_MAIN_CONTENT_TYPE),
                    );
                }
            }
            Event::Start(element) | Event::Empty(element)
                if saw_root && depth == 1 && element.name().as_ref() == "Default" =>
            {
                let values = attributes(&element)?;
                if values.get("Extension").map(String::as_str) == extension
                    && values.get("ContentType").map(String::as_str) == Some(DOCX_MAIN_CONTENT_TYPE)
                {
                    main_default = true;
                }
            }
            Event::Start(_) if saw_root => depth = depth.saturating_add(1),
            Event::End(element) if saw_root && depth == 1 && element.name().as_ref() == "Types" => {
                break;
            }
            Event::End(_) if saw_root => depth = depth.saturating_sub(1),
            Event::Eof => break,
            _ => {}
        }
        buffer.clear();
    }
    if !saw_root || !main_override.unwrap_or(main_default) {
        return Err(invalid_identity(
            "[Content_Types].xml does not declare the DOCX main document content type",
        ));
    }
    Ok(())
}

pub(super) fn validate_wordprocessing_root(
    bytes: &[u8],
    expected_local_name: &str,
    part: &str,
) -> Result<(), SafetyError> {
    let mut reader = NsReader::from_reader(Cursor::new(bytes));
    reader.resolver_mut().set_max_namespace_bindings(usize::MAX);
    let mut buffer = Vec::new();
    loop {
        match reader
            .read_resolved_event_into(&mut buffer)
            .map_err(xml_error)?
        {
            (ResolveResult::Bound(namespace), Event::Start(element)) => {
                if element.local_name().as_ref() != expected_local_name
                    || !matches!(
                        namespace.as_ref(),
                        TRANSITIONAL_WORDPROCESSING_NAMESPACE | STRICT_WORDPROCESSING_NAMESPACE
                    )
                {
                    return Err(invalid_identity(format!(
                        "{part} has an invalid WordprocessingML root"
                    )));
                }
                return Ok(());
            }
            (_, Event::Start(_)) => {
                return Err(invalid_identity(format!(
                    "{part} has an unbound WordprocessingML root"
                )));
            }
            (_, Event::Eof) => {
                return Err(invalid_identity(format!("{part} has no XML root")));
            }
            _ => {}
        }
        buffer.clear();
    }
}

pub(super) fn relationship_source(part: &str) -> Option<String> {
    if part == "_rels/.rels" {
        return Some(String::new());
    }
    match part.rsplit_once("/_rels/") {
        Some((prefix, related)) => Some(format!("{prefix}/{}", related.strip_suffix(".rels")?)),
        None => part
            .strip_prefix("_rels/")?
            .strip_suffix(".rels")
            .map(str::to_owned),
    }
}

pub(super) struct Reads {
    bytes: u64,
    selected: SelectedXml,
}

impl Default for Reads {
    fn default() -> Self {
        Self {
            bytes: 0,
            selected: SelectedXml::of_office_package(),
        }
    }
}

pub(super) fn read_optional_part(
    archive: &mut ZipArchive<File>,
    manifest: &PackageManifest,
    part: &str,
    input_len: u64,
    limits: &ProcessingLimits,
    control: &WorkControl,
    reads: &mut Reads,
) -> Result<Option<Vec<u8>>, SafetyError> {
    if manifest.entries().contains(part) {
        read_xml_part(archive, part, input_len, limits, control, reads).map(Some)
    } else {
        Ok(None)
    }
}

pub(super) fn part_read_error(error: std::io::Error) -> SafetyError {
    if let Some(safety) = error
        .get_ref()
        .and_then(|source| source.downcast_ref::<SafetyError>())
    {
        return safety.clone();
    }
    SafetyError::damaged_stream("docx-package", &error)
}

pub(super) fn read_xml_part(
    archive: &mut ZipArchive<File>,
    part: &str,
    input_len: u64,
    limits: &ProcessingLimits,
    control: &WorkControl,
    reads: &mut Reads,
) -> Result<Vec<u8>, SafetyError> {
    let bytes = read_part(archive, part, input_len, limits, control, reads)?;
    reads.selected.decode(part, bytes, &limits.xml, control)
}

pub(super) fn read_part(
    archive: &mut ZipArchive<File>,
    part: &str,
    input_len: u64,
    limits: &ProcessingLimits,
    control: &WorkControl,
    reads: &mut Reads,
) -> Result<Vec<u8>, SafetyError> {
    control.checkpoint()?;
    let file = archive.by_name(part).map_err(|_| {
        SafetyError::new(
            SafetyCode::Malformed,
            "docx-package",
            format!("required package part {part} could not be opened"),
        )
    })?;
    let entry_limit = expansion_ceiling(file.compressed_size(), limits.package.max_entry_bytes);
    let package_limit = expansion_ceiling(input_len, limits.package.max_expanded_bytes);
    let expected = file.size();
    let mut reader = BoundedEntryReader::new(
        file,
        part,
        entry_limit,
        package_limit,
        &mut reads.bytes,
        control,
    );
    let mut bytes = Vec::new();
    reader.read_to_end(&mut bytes).map_err(part_read_error)?;
    if reader.entry_bytes() != expected {
        return Err(SafetyError::target(
            SafetyCode::Malformed,
            "docx-package",
            part,
            "selected part's decoded byte count disagrees with its central-directory size",
        ));
    }
    Ok(bytes)
}

pub(super) fn part_size(archive: &mut ZipArchive<File>, part: &str) -> Result<u64, SafetyError> {
    archive
        .by_name(part)
        .map(|entry| entry.size())
        .map_err(|_| {
            SafetyError::new(
                SafetyCode::Malformed,
                "docx-package",
                format!("required package part {part} could not be measured"),
            )
        })
}

pub(super) fn parse_metadata(bytes: &[u8], control: &WorkControl) -> Result<Metadata, SafetyError> {
    let mut reader = Reader::from_reader(Cursor::new(bytes));
    let mut metadata = Metadata::default();
    let mut buffer = Vec::new();
    loop {
        control.checkpoint()?;
        match next_event(&mut reader, &mut buffer).map_err(xml_error)? {
            Event::Start(element) => {
                let field = local_name(element.name().as_ref()).to_owned();
                if matches!(
                    field.as_str(),
                    "title" | "subject" | "creator" | "keywords" | "description" | "language"
                ) {
                    let text = read_text(&mut reader, &field)?;
                    match field.as_str() {
                        "title" => metadata.title = nonempty(text),
                        "subject" => metadata.subject = nonempty(text),
                        "creator" => {
                            if let Some(author) = nonempty(text) {
                                metadata.authors.push(author);
                            }
                        }
                        "keywords" => metadata.keywords.extend(
                            text.split(',')
                                .map(str::trim)
                                .filter(|value| !value.is_empty())
                                .map(ToOwned::to_owned),
                        ),
                        "description" => metadata.description = nonempty(text),
                        "language" => metadata.language = nonempty(text),
                        _ => {}
                    }
                }
            }
            Event::Eof => break,
            _ => {}
        }
        buffer.clear();
    }
    Ok(metadata)
}
