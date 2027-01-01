use std::collections::{BTreeMap, BTreeSet};
use std::fs::File;

use zip::ZipArchive;

use crate::document_security::{
    decode_xml_part, read_part, ProcessingLimits, SafetyCode, SafetyError, WorkControl,
};

use super::tree::{parse_tree, Node, TreeBudget};

pub(super) const PRESENTATION_MIMETYPES: [&str; 2] = [
    "application/vnd.oasis.opendocument.presentation",
    "application/vnd.oasis.opendocument.presentation-template",
];
const ODF_MIMETYPE_PREFIX: &str = "application/vnd.oasis.opendocument.";
const ACTIVE_ROOTS: [&str; 2] = ["Basic/", "Scripts/"];
const MANIFEST: &str = "META-INF/manifest.xml";
pub(super) const MAX_PICTURE_BYTES: u64 = 32 * 1024 * 1024;

pub(super) struct Package {
    archive: Option<ZipArchive<File>>,
    entries: BTreeSet<String>,
    input_len: u64,
    limits: ProcessingLimits,
    control: WorkControl,
    actual_read: u64,
    media_types: BTreeMap<String, String>,
    pub(super) budget: TreeBudget,
    pub(super) held: u64,
    pub(super) hold_limit: u64,
}

impl Package {
    pub(super) fn new(
        archive: Option<ZipArchive<File>>,
        entries: BTreeSet<String>,
        input_len: u64,
        limits: ProcessingLimits,
        control: WorkControl,
    ) -> Self {
        Self {
            archive,
            entries,
            input_len,
            limits,
            control,
            actual_read: 0,
            media_types: BTreeMap::new(),
            budget: TreeBudget::default(),
            held: 0,
            hold_limit: crate::convert::resources::memory_share() as u64,
        }
    }

    pub(super) fn contains(&self, part: &str) -> bool {
        self.entries.contains(part)
    }

    pub(super) fn control(&self) -> &WorkControl {
        &self.control
    }

    pub(super) fn media_type(&self, part: &str) -> Option<&str> {
        self.media_types
            .get(part)
            .or_else(|| self.media_types.get(&format!("{part}/")))
            .map(String::as_str)
    }

    pub(super) fn part_size(&mut self, part: &str) -> Option<u64> {
        self.archive
            .as_mut()?
            .by_name(part)
            .ok()
            .map(|file| file.size())
    }

    pub(super) fn read(&mut self, part: &str) -> Result<Vec<u8>, SafetyError> {
        self.control.checkpoint()?;
        let archive = self.archive.as_mut().ok_or_else(|| {
            SafetyError::target(
                SafetyCode::Malformed,
                "odp-package",
                part,
                "a flat presentation has no package parts",
            )
        })?;
        read_part(
            archive,
            part,
            "odp-package",
            self.input_len,
            &self.limits.package,
            &mut self.actual_read,
            &self.control,
        )
    }

    pub(super) fn tree(&mut self, part: &str) -> Result<Node, SafetyError> {
        let bytes = self.read(part)?;
        self.tree_of(part, bytes)
    }

    pub(super) fn tree_of(&mut self, part: &str, bytes: Vec<u8>) -> Result<Node, SafetyError> {
        let bytes = decode_xml_part(part, bytes)?;
        parse_tree(part, &bytes, &mut self.budget, &self.control)
    }

    pub(super) fn check_identity(&mut self) -> Result<(), SafetyError> {
        if !self.contains("mimetype") {
            return Err(SafetyError::target(
                SafetyCode::Malformed,
                "odp-package",
                "mimetype",
                "the package has no mimetype entry, so it is not an OpenDocument file",
            ));
        }
        let bytes = self.read("mimetype")?;
        let declared = String::from_utf8_lossy(bytes.trim_ascii()).into_owned();
        if PRESENTATION_MIMETYPES.contains(&declared.as_str()) {
            return Ok(());
        }
        let message = if declared.starts_with(ODF_MIMETYPE_PREFIX) {
            format!("the package is {declared}, not an OpenDocument presentation")
        } else {
            "the mimetype entry does not name an OpenDocument package".to_owned()
        };
        Err(SafetyError::target(
            SafetyCode::UnsupportedContent,
            "odp-package",
            "mimetype",
            message,
        ))
    }

    pub(super) fn refuse_active_content(&self) -> Result<(), SafetyError> {
        for entry in &self.entries {
            if ACTIVE_ROOTS.iter().any(|root| entry.starts_with(root)) {
                return Err(SafetyError::target(
                    SafetyCode::ActiveContent,
                    "odp-package",
                    entry,
                    "macros and scripts are refused and never run",
                ));
            }
        }
        Ok(())
    }

    pub(super) fn read_manifest(&mut self) -> Result<(), SafetyError> {
        if !self.contains(MANIFEST) {
            return Ok(());
        }
        let root = self.tree(MANIFEST)?;
        for entry in root.all("manifest:file-entry") {
            if let (Some(path), Some(kind)) = (
                entry.attr("manifest:full-path"),
                entry.attr("manifest:media-type"),
            ) {
                self.media_types.insert(path.to_owned(), kind.to_owned());
            }
        }
        Ok(())
    }
}
