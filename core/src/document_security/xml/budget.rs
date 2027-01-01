use std::collections::BTreeSet;

use super::checks::record_part_text;
use crate::document_security::error::charge;
use crate::document_security::{SafetyError, XmlLimits};

#[derive(Clone, Debug, Default)]
pub(crate) struct XmlBudget {
    pub(super) package_xml_bytes: u64,
    text_bytes: u64,
    relationships: u64,
    pub(super) known_entries: BTreeSet<String>,
    pub(super) relationship_policy: RelationshipPolicy,
    pub(super) xhtml: bool,
}

impl XmlBudget {
    pub(crate) fn with_relationship_policy(
        entries: BTreeSet<String>,
        relationship_policy: RelationshipPolicy,
    ) -> Self {
        Self {
            known_entries: entries,
            relationship_policy,
            ..Self::default()
        }
    }

    pub(crate) fn xhtml(entries: BTreeSet<String>) -> Self {
        Self {
            known_entries: entries,
            xhtml: true,
            ..Self::default()
        }
    }

    pub(super) fn record_xml_bytes(
        &mut self,
        observed: u64,
        limits: &XmlLimits,
    ) -> Result<(), SafetyError> {
        charge(
            &mut self.package_xml_bytes,
            observed,
            limits.max_package_xml_bytes,
            "xml",
            "package XML bytes",
        )
    }

    pub(super) fn record_text(
        &mut self,
        observed: u64,
        limits: &XmlLimits,
    ) -> Result<(), SafetyError> {
        record_part_text(&mut self.text_bytes, observed, limits)
    }

    pub(super) fn record_relationship(&mut self, limits: &XmlLimits) -> Result<(), SafetyError> {
        charge(
            &mut self.relationships,
            1,
            limits.max_relationships,
            "relationships",
            "package relationships",
        )
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum RelationshipPolicy {
    #[default]
    RefuseAllExternal,
    AllowInertHyperlinks,
    AllowInertHyperlinksAndBackReferences,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Relationship {
    pub(super) id: String,
    pub(super) relationship_type: String,
    pub(super) target: String,
    pub(super) external_hyperlink: bool,
}

impl Relationship {
    pub(crate) fn id(&self) -> &str {
        &self.id
    }

    pub(crate) fn target(&self) -> &str {
        &self.target
    }

    pub(crate) fn relationship_type(&self) -> &str {
        &self.relationship_type
    }

    pub(crate) const fn is_external_hyperlink(&self) -> bool {
        self.external_hyperlink
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct XmlReport {
    pub(super) part: String,
    pub(super) bytes: u64,
    pub(super) text_bytes: u64,
    pub(super) max_depth: usize,
    pub(super) relationships: Vec<Relationship>,
    pub(super) deferred: Option<SafetyError>,
}

impl XmlReport {
    pub(crate) fn max_depth(&self) -> usize {
        self.max_depth
    }

    pub(crate) fn part(&self) -> &str {
        &self.part
    }

    #[cfg(test)]
    pub(crate) fn bytes(&self) -> u64 {
        self.bytes
    }

    #[cfg(test)]
    pub(crate) fn text_bytes(&self) -> u64 {
        self.text_bytes
    }

    pub(crate) fn relationships(&self) -> &[Relationship] {
        &self.relationships
    }

    pub(crate) fn deferred_error(&self) -> Option<&SafetyError> {
        self.deferred.as_ref()
    }
}
