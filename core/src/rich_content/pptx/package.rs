use super::*;

pub(super) struct Package {
    pub(super) archive: ZipArchive<File>,
    pub(super) relationships: Relationships,
    pub(super) manifest: PackageManifest,
    pub(super) input_len: u64,
    pub(super) limits: ProcessingLimits,
    pub(super) actual_read: u64,
    pub(super) selected: SelectedXml,
    pub(super) budget: ReadBudget,
    pub(super) retain_media: bool,
}

impl Package {
    pub(super) fn tree(&mut self, part: &str, control: &WorkControl) -> Result<Node, SafetyError> {
        let bytes = self.bytes(part, control)?;
        let bytes = self
            .selected
            .decode(part, bytes, &self.limits.xml, control)?;
        parse_tree(part, &bytes, &mut self.budget, control)
    }

    pub(super) fn bytes(
        &mut self,
        part: &str,
        control: &WorkControl,
    ) -> Result<Vec<u8>, SafetyError> {
        control.checkpoint()?;
        if !self.manifest.entries().contains(part) {
            return Err(SafetyError::target(
                SafetyCode::Malformed,
                "pptx-package",
                part,
                "a relationship names a part the package does not contain",
            ));
        }
        let file = self.archive.by_name(part).map_err(|error| {
            SafetyError::target(
                SafetyCode::Malformed,
                "pptx-package",
                part,
                error.to_string(),
            )
        })?;
        let entry_limit =
            expansion_ceiling(file.compressed_size(), self.limits.package.max_entry_bytes);
        let package_limit =
            expansion_ceiling(self.input_len, self.limits.package.max_expanded_bytes);
        let expected = file.size();
        let mut reader = BoundedEntryReader::new(
            file,
            part,
            entry_limit,
            package_limit,
            &mut self.actual_read,
            control,
        );
        let mut bytes = Vec::new();
        std::io::copy(&mut reader, &mut bytes).map_err(|error| {
            error
                .get_ref()
                .and_then(|source| source.downcast_ref::<SafetyError>())
                .cloned()
                .unwrap_or_else(|| {
                    SafetyError::target(
                        SafetyCode::Malformed,
                        "pptx-package",
                        part,
                        error.to_string(),
                    )
                })
        })?;
        if reader.entry_bytes() != expected {
            return Err(SafetyError::target(
                SafetyCode::Malformed,
                "pptx-package",
                part,
                "decoded byte count disagrees with the central-directory size",
            ));
        }
        Ok(bytes)
    }

    pub(super) fn hold_styled_text(&mut self, bytes: usize) -> Result<(), SafetyError> {
        let limit = expansion_ceiling(self.input_len, MAX_STYLED_TEXT_BYTES);
        self.budget.styled_text(bytes as u64, limit)
    }

    pub(super) fn head(&mut self, part: &str) -> Result<Vec<u8>, SafetyError> {
        let file = self.archive.by_name(part).map_err(|error| {
            SafetyError::target(
                SafetyCode::Malformed,
                "pptx-package",
                part,
                error.to_string(),
            )
        })?;
        let mut head = Vec::with_capacity(64);
        file.take(64).read_to_end(&mut head).map_err(|error| {
            SafetyError::target(
                SafetyCode::Malformed,
                "pptx-package",
                part,
                error.to_string(),
            )
        })?;
        Ok(head)
    }

    pub(super) fn retain(
        &mut self,
        part: &str,
        control: &WorkControl,
    ) -> Result<Vec<u8>, SafetyError> {
        if !self.retain_media {
            return Ok(Vec::new());
        }
        let bytes = self.bytes(part, control)?;
        self.budget.media_bytes = self.budget.media_bytes.saturating_add(bytes.len() as u64);
        if self.budget.media_bytes > MAX_RETAINED_MEDIA_BYTES {
            return Err(SafetyError::limit(
                "pptx-model",
                "retained picture bytes",
                self.budget.media_bytes,
                MAX_RETAINED_MEDIA_BYTES,
            ));
        }
        Ok(bytes)
    }
}

#[derive(Default)]
pub(super) struct ReadBudget {
    nodes: u64,
    media_bytes: u64,
    filled_cells: u64,
    styled_text_bytes: u64,
}

impl ReadBudget {
    pub(super) fn node(&mut self, _part: &str) -> Result<(), SafetyError> {
        self.nodes += 1;
        if self.nodes > MAX_TREE_NODES {
            return Err(SafetyError::limit(
                "pptx-model",
                "XML elements read",
                self.nodes,
                MAX_TREE_NODES,
            ));
        }
        Ok(())
    }

    pub(super) fn styled_text(&mut self, bytes: u64, limit: u64) -> Result<(), SafetyError> {
        self.styled_text_bytes = self.styled_text_bytes.saturating_add(bytes);
        if self.styled_text_bytes > limit {
            return Err(SafetyError::limit(
                "pptx-model",
                "bytes of styled text",
                self.styled_text_bytes,
                limit,
            ));
        }
        Ok(())
    }

    pub(super) fn fill_table(
        &mut self,
        rows: usize,
        columns: usize,
        cells: usize,
    ) -> Result<(), SafetyError> {
        let filled = (rows as u64 * columns as u64).saturating_sub(cells as u64);
        self.filled_cells = self.filled_cells.saturating_add(filled);
        if self.filled_cells > MAX_FILLED_CELLS {
            return Err(SafetyError::limit(
                "pptx-model",
                "table cells",
                self.filled_cells,
                MAX_FILLED_CELLS,
            ));
        }
        Ok(())
    }
}

#[derive(Clone, Debug)]
pub(super) struct Target {
    kind: String,
    pub(super) target: String,
    external: bool,
}

#[derive(Default)]
pub(super) struct Relationships(BTreeMap<String, BTreeMap<String, Target>>);

impl Relationships {
    pub(super) fn from_manifest(manifest: &PackageManifest) -> Self {
        let mut index = BTreeMap::<String, BTreeMap<String, Target>>::new();
        for report in manifest.xml_parts() {
            let Some(source) = relationship_source(report.part()) else {
                continue;
            };
            let entries = index.entry(source).or_default();
            for relationship in report.relationships() {
                entries.insert(
                    relationship.id().to_owned(),
                    Target {
                        kind: relationship
                            .relationship_type()
                            .rsplit('/')
                            .next()
                            .unwrap_or_default()
                            .to_owned(),
                        target: relationship.target().to_owned(),
                        external: relationship.is_external_hyperlink(),
                    },
                );
            }
        }
        Self(index)
    }

    pub(super) fn main_part(&self) -> Result<String, SafetyError> {
        let mut main = self
            .0
            .get("")
            .into_iter()
            .flat_map(BTreeMap::values)
            .filter(|target| target.kind == "officeDocument" && !target.external);
        match (main.next(), main.next()) {
            (Some(target), None) => Ok(target.target.clone()),
            _ => Err(SafetyError::new(
                SafetyCode::Malformed,
                "pptx-identity",
                "a PPTX package must have exactly one local root officeDocument relationship",
            )),
        }
    }

    pub(super) fn get(&self, source: &str, id: &str) -> Option<&Target> {
        self.0.get(source)?.get(id)
    }

    pub(super) fn local_target(
        &self,
        source: &str,
        id: &str,
        kind: &str,
    ) -> Result<String, SafetyError> {
        self.get(source, id)
            .filter(|target| target.kind == kind && !target.external)
            .map(|target| target.target.clone())
            .ok_or_else(|| {
                SafetyError::target(
                    SafetyCode::Malformed,
                    "pptx-relationships",
                    format!("{source}#{id}"),
                    format!("relationship does not resolve to a local {kind} part"),
                )
            })
    }

    pub(super) fn first_of(&self, source: &str, kind: &str) -> Option<String> {
        self.0
            .get(source)?
            .values()
            .find(|target| target.kind == kind && !target.external)
            .map(|target| target.target.clone())
    }

    pub(super) fn kind(&self, source: &str, id: &str) -> Option<&str> {
        self.get(source, id).map(|target| target.kind.as_str())
    }
}

fn relationship_source(part: &str) -> Option<String> {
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

#[derive(Default)]
pub(crate) struct Diagnostics {
    seen: BTreeSet<(String, Option<u32>)>,
    list: Vec<Diagnostic>,
    omitted: usize,
}

impl Diagnostics {
    pub(crate) fn record(
        &mut self,
        slide: Option<u32>,
        part: &str,
        construct: &str,
        action: DiagnosticAction,
        impact: FidelityImpact,
        message: &str,
    ) {
        if !self.seen.insert((construct.to_owned(), slide)) {
            return;
        }
        if self.list.len() >= MAX_DIAGNOSTICS {
            self.omitted += 1;
            return;
        }
        let location = DiagnosticLocation {
            package_part: Some(part.to_owned()),
            slide,
            ..DiagnosticLocation::default()
        };
        if let Ok(diagnostic) =
            Diagnostic::unsupported(location, construct, action, impact, message)
        {
            self.list.push(diagnostic);
        }
    }

    pub(crate) fn finish(&mut self) -> Vec<Diagnostic> {
        let mut list = std::mem::take(&mut self.list);
        if self.omitted > 0 {
            if let Ok(diagnostic) = Diagnostic::unsupported(
                DiagnosticLocation::default(),
                "diagnostics",
                DiagnosticAction::Omitted,
                FidelityImpact::Minor,
                format!("{} further warnings were not listed", self.omitted),
            ) {
                list.push(diagnostic);
            }
        }
        list
    }
}

#[cfg(test)]
mod tests;
