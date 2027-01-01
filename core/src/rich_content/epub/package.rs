use std::collections::BTreeSet;
use std::fs::File;

use quick_xml::events::Event;
use quick_xml::reader::Reader;
use zip::ZipArchive;

use crate::document_security::{
    read_part, ProcessingLimits, SafetyCode, SafetyError, SelectedXml, WorkControl,
};

use super::path::{resolve, Target};
use super::xml::{attributes, local_name, xml_error};

const OBFUSCATION_ALGORITHMS: [&str; 2] = [
    "http://www.idpf.org/2008/embedding",
    "http://ns.adobe.com/pdf/enc#RC",
];
const DRM_MARKERS: [&str; 2] = ["META-INF/rights.xml", "META-INF/sinf.xml"];
const FIXED_LAYOUT_OPTIONS: &str = "META-INF/com.apple.ibooks.display-options.xml";
const EPUB_MIMETYPE: &str = "application/epub+zip";

pub(super) struct PackageReader {
    archive: ZipArchive<File>,
    entries: BTreeSet<String>,
    input_len: u64,
    limits: ProcessingLimits,
    control: WorkControl,
    actual_read: u64,
    selected: SelectedXml,
}

impl PackageReader {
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
            selected: SelectedXml::of_book(),
        }
    }

    pub(super) fn contains(&self, part: &str) -> bool {
        self.entries.contains(part)
    }

    pub(super) fn control(&self) -> &WorkControl {
        &self.control
    }

    pub(super) fn read(&mut self, part: &str) -> Result<Vec<u8>, SafetyError> {
        read_part(
            &mut self.archive,
            part,
            "epub-package",
            self.input_len,
            &self.limits.package,
            &mut self.actual_read,
            &self.control,
        )
    }

    pub(super) fn read_xml(&mut self, part: &str) -> Result<Vec<u8>, SafetyError> {
        let bytes = self.read(part)?;
        self.selected
            .decode(part, bytes, &self.limits.xml, &self.control)
    }

    pub(super) fn check_mimetype(&mut self) -> Result<(), SafetyError> {
        if !self.contains("mimetype") {
            return Ok(());
        }
        let bytes = self.read("mimetype")?;
        if bytes.trim_ascii() == EPUB_MIMETYPE.as_bytes() {
            Ok(())
        } else {
            Err(SafetyError::target(
                SafetyCode::Malformed,
                "epub-container",
                "mimetype",
                format!("the mimetype entry is not {EPUB_MIMETYPE}, so this is not an EPUB"),
            ))
        }
    }

    pub(super) fn root_package(&mut self) -> Result<String, SafetyError> {
        const CONTAINER: &str = "META-INF/container.xml";
        if !self.contains(CONTAINER) {
            return Err(SafetyError::target(
                SafetyCode::Malformed,
                "epub-container",
                CONTAINER,
                "the EPUB has no META-INF/container.xml naming its package document",
            ));
        }
        let bytes = self.read_xml(CONTAINER)?;
        let mut reader = Reader::from_reader(bytes.as_slice());
        let mut buffer = Vec::new();
        let mut first = None;
        loop {
            self.control.checkpoint()?;
            match reader.read_event_into(&mut buffer).map_err(xml_error)? {
                Event::Start(element) | Event::Empty(element)
                    if local_name(element.name().as_ref()) == "rootfile" =>
                {
                    let values = attributes(&element)?;
                    let path = values.get("full-path").cloned();
                    let package_type = values
                        .get("media-type")
                        .is_none_or(|kind| kind == "application/oebps-package+xml");
                    if let (Some(path), true) = (path, package_type) {
                        first = Some(path);
                        break;
                    }
                }
                Event::Eof => break,
                _ => {}
            }
            buffer.clear();
        }
        let path = first.ok_or_else(|| {
            SafetyError::target(
                SafetyCode::Malformed,
                "epub-container",
                CONTAINER,
                "container.xml names no OPF package document",
            )
        })?;
        match resolve("", &path)? {
            Target::Part(part) if self.contains(&part) => Ok(part),
            _ => Err(SafetyError::target(
                SafetyCode::Malformed,
                "epub-container",
                path,
                "container.xml names a package document that is not in the archive",
            )),
        }
    }

    pub(super) fn refuse_drm_and_collect_obfuscated(
        &mut self,
    ) -> Result<BTreeSet<String>, SafetyError> {
        for marker in DRM_MARKERS {
            if self.contains(marker) {
                return Err(drm_refusal(marker));
            }
        }
        const ENCRYPTION: &str = "META-INF/encryption.xml";
        let mut obfuscated = BTreeSet::new();
        if !self.contains(ENCRYPTION) {
            return Ok(obfuscated);
        }
        let bytes = self.read_xml(ENCRYPTION)?;
        let mut reader = Reader::from_reader(bytes.as_slice());
        let mut buffer = Vec::new();
        let mut algorithm: Option<String> = None;
        let mut uri: Option<String> = None;
        loop {
            self.control.checkpoint()?;
            match reader.read_event_into(&mut buffer).map_err(xml_error)? {
                Event::Start(element) | Event::Empty(element) => {
                    let values = attributes(&element)?;
                    match local_name(element.name().as_ref()) {
                        "EncryptedData" => {
                            algorithm = None;
                            uri = None;
                        }
                        "EncryptionMethod" => algorithm = values.get("Algorithm").cloned(),
                        "CipherReference" => uri = values.get("URI").cloned(),
                        _ => {}
                    }
                }
                Event::End(element) if local_name(element.name().as_ref()) == "EncryptedData" => {
                    let method = algorithm.take().unwrap_or_default();
                    if !OBFUSCATION_ALGORITHMS.contains(&method.as_str()) {
                        return Err(drm_refusal(&method));
                    }
                    if let Some(Target::Part(part)) =
                        uri.take().map(|uri| resolve("", &uri)).transpose()?
                    {
                        obfuscated.insert(part);
                    }
                }
                Event::Eof => break,
                _ => {}
            }
            buffer.clear();
        }
        Ok(obfuscated)
    }

    pub(super) fn declares_fixed_layout_options(&mut self) -> Result<bool, SafetyError> {
        if !self.contains(FIXED_LAYOUT_OPTIONS) {
            return Ok(false);
        }
        let bytes = self.read_xml(FIXED_LAYOUT_OPTIONS)?;
        let mut reader = Reader::from_reader(bytes.as_slice());
        let mut buffer = Vec::new();
        let mut in_option = false;
        loop {
            self.control.checkpoint()?;
            match reader.read_event_into(&mut buffer).map_err(xml_error)? {
                Event::Start(element) if local_name(element.name().as_ref()) == "option" => {
                    in_option = attributes(&element)?
                        .get("name")
                        .is_some_and(|name| name == "fixed-layout");
                }
                Event::Text(text) if in_option => {
                    if text.trim() == "true" {
                        return Ok(true);
                    }
                }
                Event::End(_) => in_option = false,
                Event::Eof => return Ok(false),
                _ => {}
            }
            buffer.clear();
        }
    }
}

fn drm_refusal(detail: &str) -> SafetyError {
    SafetyError::new(
        SafetyCode::Encrypted,
        "epub-drm",
        format!(
            "this EPUB is protected by DRM ({detail}); Iqleb does not remove or circumvent DRM"
        ),
    )
}
