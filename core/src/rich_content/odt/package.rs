use std::collections::BTreeSet;
use std::fs::File;

use zip::ZipArchive;

use crate::document_security::{
    decode_xml_part, read_part, ProcessingLimits, SafetyCode, SafetyError, WorkControl,
};

const TEXT_MIMETYPES: [&str; 3] = [
    "application/vnd.oasis.opendocument.text",
    "application/vnd.oasis.opendocument.text-web",
    "application/vnd.oasis.opendocument.text-template",
];
const ODF_MIMETYPE_PREFIX: &str = "application/vnd.oasis.opendocument.";
const MAX_IMAGE_BYTES: u64 = 32 * 1024 * 1024;
const ACTIVE_ROOTS: [&str; 2] = ["Basic/", "Scripts/"];

pub(super) struct Package {
    archive: ZipArchive<File>,
    entries: BTreeSet<String>,
    input_len: u64,
    limits: ProcessingLimits,
    control: WorkControl,
    actual_read: u64,
    pub(super) held: u64,
    pub(super) hold_limit: u64,
}

impl Package {
    pub(super) fn new(
        archive: ZipArchive<File>,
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
            held: 0,
            hold_limit: crate::convert::resources::memory_share() as u64,
        }
    }

    pub(super) fn hold(&mut self, bytes: usize) -> Result<(), SafetyError> {
        self.held = self.held.saturating_add(bytes as u64);
        if self.held > self.hold_limit {
            return Err(SafetyError::limit(
                "odt-content",
                "bytes of document text held in memory",
                self.held,
                self.hold_limit,
            ));
        }
        Ok(())
    }

    pub(super) fn contains(&self, part: &str) -> bool {
        self.entries.contains(part)
    }

    pub(super) fn control(&self) -> &WorkControl {
        &self.control
    }

    pub(super) fn fits_image(&mut self, part: &str) -> bool {
        self.archive
            .by_name(part)
            .is_ok_and(|file| file.size() <= MAX_IMAGE_BYTES)
    }

    pub(super) fn read(&mut self, part: &str) -> Result<Vec<u8>, SafetyError> {
        read_part(
            &mut self.archive,
            part,
            "odt-package",
            self.input_len,
            &self.limits.package,
            &mut self.actual_read,
            &self.control,
        )
    }

    pub(super) fn read_xml(&mut self, part: &str) -> Result<Vec<u8>, SafetyError> {
        let bytes = self.read(part)?;
        decode_xml_part(part, bytes)
    }

    pub(super) fn check_identity(&mut self) -> Result<(), SafetyError> {
        if !self.contains("mimetype") {
            return Err(SafetyError::target(
                SafetyCode::Malformed,
                "odt-package",
                "mimetype",
                "the package has no mimetype entry, so it is not an OpenDocument file",
            ));
        }
        let bytes = self.read("mimetype")?;
        let declared = String::from_utf8_lossy(bytes.trim_ascii()).into_owned();
        if TEXT_MIMETYPES.contains(&declared.as_str()) {
            return Ok(());
        }
        let message = if declared.starts_with(ODF_MIMETYPE_PREFIX) {
            format!("the package is {declared}, not an OpenDocument text document")
        } else {
            "the mimetype entry does not name an OpenDocument package".to_owned()
        };
        Err(SafetyError::target(
            SafetyCode::UnsupportedContent,
            "odt-package",
            "mimetype",
            message,
        ))
    }

    pub(super) fn refuse_active_content(&self) -> Result<(), SafetyError> {
        for entry in &self.entries {
            if ACTIVE_ROOTS.iter().any(|root| entry.starts_with(root)) {
                return Err(SafetyError::target(
                    SafetyCode::ActiveContent,
                    "odt-package",
                    entry,
                    "macros and scripts are refused and never run",
                ));
            }
        }
        Ok(())
    }
}
