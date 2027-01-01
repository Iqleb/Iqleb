use std::io::{Read, Seek};

use quick_xml::events::Event;
use quick_xml::Reader;

use super::single_entry::read_entry;
use super::{validate_ooxml, PackageManifest};
use crate::document_security::{
    decode_xml_part, ProcessingLimits, SafetyCode, SafetyError, WorkControl,
};

const MANIFEST: &str = "META-INF/manifest.xml";

pub(crate) fn validate_odf<R: Read + Seek>(
    input: &mut R,
    limits: &ProcessingLimits,
    control: &WorkControl,
) -> Result<PackageManifest, SafetyError> {
    let manifest = read_entry(input, MANIFEST, MANIFEST, limits, control, |entry| {
        entry.normalized_name == MANIFEST
    })
    .and_then(|bytes| decode_xml_part(MANIFEST, bytes));
    if let Ok(manifest) = manifest {
        if declares_encryption(&manifest, control)? {
            return Err(SafetyError::target(
                SafetyCode::Encrypted,
                "odf-manifest",
                MANIFEST,
                "the file is password-protected; remove the password and try again",
            ));
        }
    }
    validate_ooxml(input, limits, control)
}

fn declares_encryption(manifest: &[u8], control: &WorkControl) -> Result<bool, SafetyError> {
    let mut reader = Reader::from_reader(manifest);
    let mut buffer = Vec::new();
    loop {
        control.checkpoint()?;
        match reader.read_event_into(&mut buffer) {
            Ok(Event::Start(tag) | Event::Empty(tag))
                if matches!(tag.local_name().as_ref(), "encryption-data" | "algorithm") =>
            {
                return Ok(true);
            }
            Ok(Event::Eof) | Err(_) => return Ok(false),
            Ok(_) => buffer.clear(),
        }
    }
}
