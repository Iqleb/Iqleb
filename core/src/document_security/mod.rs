mod containment;
mod control;
mod error;
mod package;
mod pdf;
mod staging;
mod xml;
mod xml_encoding;

pub(crate) use containment::contained;
pub(crate) use control::{CancellationToken, WorkControl};
pub(crate) use error::{SafetyCode, SafetyError};
#[cfg(feature = "fuzzing")]
pub(crate) use package::validate_ooxml;
pub(crate) use package::{
    read_part, read_single_entry, validate_docx_ooxml, validate_epub, validate_odf,
    validate_presentation_ooxml, BoundedEntryReader, PackageManifest,
};
pub(crate) use pdf::{
    preflight_pdf, PdfActionKind, PdfBudget, PdfCacheGuard, PdfObjectRef, PdfReferenceGuard,
    PdfRetainGuard,
};
pub(crate) use staging::PrivateStaging;
pub(crate) use xml::{
    depth_error, is_inert_hyperlink_target, reference_text, xhtml_entity, Relationship, XmlReport,
};
pub(crate) use xml_encoding::{decode_xml_part, XmlDecoder};

pub(crate) fn validate_xml_bytes(
    part: &str,
    bytes: &[u8],
    limits: &XmlLimits,
    control: &WorkControl,
) -> Result<XmlReport, SafetyError> {
    let mut budget = xml::XmlBudget::default();
    xml::validate_xml(
        part,
        std::io::BufReader::new(std::io::Cursor::new(bytes)),
        limits,
        control,
        &mut budget,
    )
}

pub(crate) fn validate_book_xml(
    part: &str,
    bytes: &[u8],
    limits: &XmlLimits,
    control: &WorkControl,
) -> Result<XmlReport, SafetyError> {
    let mut budget = xml::XmlBudget::xhtml(std::collections::BTreeSet::new());
    xml::validate_xml(
        part,
        std::io::BufReader::new(std::io::Cursor::new(bytes)),
        limits,
        control,
        &mut budget,
    )
}

pub(crate) struct SelectedXml {
    budget: xml::XmlBudget,
    scanned: fn(&str) -> bool,
}

impl SelectedXml {
    pub(crate) fn of_office_package() -> Self {
        Self {
            budget: xml::XmlBudget::default(),
            scanned: package::is_xml_part,
        }
    }

    pub(crate) fn of_book() -> Self {
        Self {
            budget: xml::XmlBudget::xhtml(std::collections::BTreeSet::new()),
            scanned: package::is_epub_xml_part,
        }
    }

    pub(crate) fn decode(
        &mut self,
        part: &str,
        bytes: Vec<u8>,
        limits: &XmlLimits,
        control: &WorkControl,
    ) -> Result<Vec<u8>, SafetyError> {
        if !(self.scanned)(part) {
            let input = std::io::BufReader::new(std::io::Cursor::new(&bytes));
            xml::validate_xml(part, input, limits, control, &mut self.budget)?;
        }
        decode_xml_part(part, bytes)
    }
}

pub(crate) const MIB: u64 = 1024 * 1024;
pub(crate) const GIB: u64 = 1024 * MIB;

pub(crate) const MAX_EXPANSION_RATIO: u64 = 500;
pub(crate) const SMALL_EXPANSION_FLOOR: u64 = 64 * MIB;
pub(crate) const MAX_STRUCTURAL_DEPTH: usize = 32;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PackageLimits {
    pub(crate) max_input_bytes: u64,
    pub(crate) max_entries: u64,
    pub(crate) max_expanded_bytes: u64,
    pub(crate) max_entry_bytes: u64,
    pub(crate) max_name_bytes: usize,
    pub(crate) max_path_components: usize,
    pub(crate) max_component_bytes: usize,
}

impl Default for PackageLimits {
    fn default() -> Self {
        Self {
            max_input_bytes: 512 * MIB,
            max_entries: 10_000,
            max_expanded_bytes: 2 * GIB,
            max_entry_bytes: 256 * MIB,
            max_name_bytes: 1_024,
            max_path_components: MAX_STRUCTURAL_DEPTH,
            max_component_bytes: 255,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct XmlLimits {
    pub(crate) max_part_bytes: u64,
    pub(crate) max_package_xml_bytes: u64,
    pub(crate) max_text_bytes: u64,
    pub(crate) max_text_event_bytes: u64,
    pub(crate) max_depth: usize,
    pub(crate) max_events: u64,
    pub(crate) max_attributes_per_element: usize,
    pub(crate) max_relationships_per_part: u64,
    pub(crate) max_relationships: u64,
    pub(crate) max_relationship_target_bytes: usize,
    pub(crate) max_relationship_chain: usize,
}

impl Default for XmlLimits {
    fn default() -> Self {
        Self {
            max_part_bytes: 64 * MIB,
            max_package_xml_bytes: 256 * MIB,
            max_text_bytes: 64 * MIB,
            max_text_event_bytes: 8 * MIB,
            max_depth: MAX_STRUCTURAL_DEPTH,
            max_events: 1_000_000,
            max_attributes_per_element: 128,
            max_relationships_per_part: 4_096,
            max_relationships: 65_536,
            max_relationship_target_bytes: 2_048,
            max_relationship_chain: MAX_STRUCTURAL_DEPTH,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PdfLimits {
    pub(crate) max_input_bytes: u64,
    pub(crate) max_objects: u64,
    pub(crate) max_pages: u64,
    pub(crate) max_retained_bytes: u64,
    pub(crate) max_stream_bytes: u64,
    pub(crate) max_all_stream_bytes: u64,
    pub(crate) max_interpreted_content_bytes: u64,
    pub(crate) max_reference_traversals: u64,
    pub(crate) max_reference_chain: usize,
    pub(crate) max_text_bytes: u64,
}

impl Default for PdfLimits {
    fn default() -> Self {
        Self {
            max_input_bytes: 512 * MIB,
            max_objects: 250_000,
            max_pages: 10_000,
            max_retained_bytes: 512 * MIB,
            max_stream_bytes: 256 * MIB,
            max_all_stream_bytes: GIB,
            max_interpreted_content_bytes: 128 * MIB,
            max_reference_traversals: 1_000_000,
            max_reference_chain: MAX_STRUCTURAL_DEPTH,
            max_text_bytes: 64 * MIB,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct ProcessingLimits {
    pub(crate) package: PackageLimits,
    pub(crate) xml: XmlLimits,
    pub(crate) pdf: PdfLimits,
}

pub(crate) fn expansion_ceiling(compressed: u64, hard_cap: u64) -> u64 {
    compressed
        .saturating_mul(MAX_EXPANSION_RATIO)
        .max(SMALL_EXPANSION_FLOOR)
        .min(hard_cap)
}

#[cfg(test)]
mod tests;
