use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use quick_xml::events::BytesStart;

use super::budget::{Relationship, RelationshipPolicy, XmlBudget, XmlReport};
use crate::document_security::package::is_embedded_workbook;
use crate::document_security::{SafetyCode, SafetyError, XmlLimits};

#[cfg(test)]
thread_local! {
    pub(super) static STEPS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
fn count_step() {
    STEPS.with(|steps| steps.set(steps.get() + 1));
}

fn relationship_graph(reports: &[XmlReport]) -> Result<BTreeMap<String, Vec<String>>, SafetyError> {
    let mut graph: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for report in reports {
        if report.relationships.is_empty() {
            continue;
        }
        let source = relationship_source_part(report.part())?;
        let edges = graph.entry(source).or_default();
        for relationship in report.relationships() {
            if !relationship.is_external_hyperlink() {
                edges.push(relationship.target().to_owned());
            }
        }
    }
    Ok(graph)
}

pub(crate) fn reachable_parts(reports: &[XmlReport]) -> Result<BTreeSet<String>, SafetyError> {
    let graph = relationship_graph(reports)?;
    let mut reached = BTreeSet::new();
    let mut pending = graph.get("").cloned().unwrap_or_default();
    while let Some(part) = pending.pop() {
        if reached.insert(part.clone()) {
            pending.extend(graph.get(&part).cloned().unwrap_or_default());
        }
    }
    Ok(reached)
}

pub(crate) fn validate_relationship_chains(
    reports: &[XmlReport],
    limits: &XmlLimits,
    back_references: bool,
) -> Result<(), SafetyError> {
    let graph = relationship_graph(reports)?;
    let mut walk = ChainWalk {
        graph: &graph,
        limit: limits.max_relationship_chain,
        back_references,
        visiting: BTreeSet::new(),
        heights: BTreeMap::new(),
    };
    for source in graph.keys() {
        walk.height(source, 0)?;
    }
    Ok(())
}

pub(crate) fn validate_embedded_workbooks(
    entries: &BTreeSet<String>,
    reports: &[XmlReport],
) -> Result<(), SafetyError> {
    let mut only_chart_data = HashMap::new();
    for report in reports {
        for relationship in report.relationships() {
            #[cfg(test)]
            count_step();
            if relationship.is_external_hyperlink() || !is_embedded_workbook(relationship.target())
            {
                continue;
            }
            let source = relationship_source_part(report.part())?;
            *only_chart_data.entry(relationship.target()).or_insert(true) &= source
                .rsplit('/')
                .nth(1)
                .is_some_and(|folder| folder.eq_ignore_ascii_case("charts"))
                && relationship.relationship_type().ends_with("/package");
        }
    }
    for workbook in entries.iter().filter(|entry| is_embedded_workbook(entry)) {
        if only_chart_data.get(workbook.as_str()) != Some(&true) {
            return Err(SafetyError::target(
                SafetyCode::ActiveContent,
                "relationships",
                workbook,
                "macros, ActiveX, embedded objects, and executable content are refused",
            ));
        }
    }
    Ok(())
}

struct ChainWalk<'a> {
    graph: &'a BTreeMap<String, Vec<String>>,
    limit: usize,
    back_references: bool,
    visiting: BTreeSet<&'a str>,
    heights: BTreeMap<&'a str, usize>,
}

impl<'a> ChainWalk<'a> {
    fn height(&mut self, part: &'a str, depth: usize) -> Result<usize, SafetyError> {
        let known = self.heights.get(part).copied();
        if let Some(height) = known {
            if self.back_references || depth + height <= self.limit {
                return Ok(height);
            }
        }
        if known.is_some() || depth > self.limit {
            return Err(SafetyError::limit(
                "relationships",
                "relationship chain depth",
                self.limit as u64 + 1,
                self.limit as u64,
            ));
        }
        if !self.visiting.insert(part) {
            if self.back_references {
                return Ok(0);
            }
            return Err(SafetyError::target(
                SafetyCode::Malformed,
                "relationships",
                part,
                "relationship cycle is refused",
            ));
        }
        let graph = self.graph;
        let mut height = 0;
        for target in graph.get(part).into_iter().flatten() {
            #[cfg(test)]
            count_step();
            if graph.contains_key(target) {
                height = height.max(self.height(target, depth + 1)? + 1);
            }
        }
        self.visiting.remove(part);
        self.heights.insert(part, height);
        Ok(height)
    }
}

pub(super) fn validate_relationship(
    part: &str,
    element: &BytesStart<'_>,
    limits: &XmlLimits,
    budget: &mut XmlBudget,
    ids: &mut HashSet<String>,
) -> Result<Option<Relationship>, SafetyError> {
    let mut attributes = HashMap::new();
    for attribute in element.attributes() {
        let attribute =
            attribute.map_err(|_| damaged(part, "a relationship attribute is damaged"))?;
        let name: &str = attribute.key.as_ref();
        let value = attribute
            .normalized_value(quick_xml::XmlVersion::Implicit1_0)
            .map_err(|_| damaged(part, "a relationship attribute value is damaged"))?
            .into_owned();
        attributes.insert(name.to_owned(), value);
    }

    let id = attributes
        .remove("Id")
        .ok_or_else(|| damaged(part, "Relationship has no Id"))?;
    if id.is_empty() || !ids.insert(id.clone()) {
        return Err(SafetyError::target(
            SafetyCode::Malformed,
            "relationships",
            id,
            "relationship identifiers must be non-empty and unique",
        ));
    }
    let external = attributes
        .get("TargetMode")
        .is_some_and(|mode| mode.eq_ignore_ascii_case("external"));
    let relationship_type = attributes
        .get("Type")
        .filter(|value| !value.is_empty())
        .cloned()
        .ok_or_else(|| damaged(part, "Relationship has no non-empty Type"))?;
    let target = attributes
        .remove("Target")
        .ok_or_else(|| damaged(part, "Relationship has no Target"))?;
    let target_bytes = u64::try_from(target.len()).unwrap_or(u64::MAX);
    if target_bytes > limits.max_relationship_target_bytes as u64 {
        return Err(SafetyError::limit(
            "relationships",
            "relationship target bytes",
            target_bytes,
            limits.max_relationship_target_bytes as u64,
        ));
    }
    let (resolved, external_hyperlink) = if external {
        if budget.relationship_policy == RelationshipPolicy::RefuseAllExternal {
            return Err(SafetyError::target(
                SafetyCode::ExternalResource,
                "relationships",
                id,
                "TargetMode=External is refused unless it is a safe inert hyperlink",
            ));
        }
        if matches!(
            relationship_type.as_str(),
            TRANSITIONAL_ATTACHED_TEMPLATE_RELATIONSHIP | STRICT_ATTACHED_TEMPLATE_RELATIONSHIP
        ) {
            budget.record_relationship(limits)?;
            return Ok(None);
        }
        if !is_hyperlink(&relationship_type) {
            return Err(SafetyError::target(
                SafetyCode::ExternalResource,
                "relationships",
                id,
                "TargetMode=External is refused for every relationship but a hyperlink or an attached template",
            ));
        }
        if is_inert_hyperlink_target(&target) {
            (target, true)
        } else {
            (String::new(), true)
        }
    } else {
        (
            resolve_relationship_target(part, &target, &budget.known_entries)?,
            false,
        )
    };
    budget.record_relationship(limits)?;
    Ok(Some(Relationship {
        id,
        relationship_type,
        target: resolved,
        external_hyperlink,
    }))
}

pub(super) const TRANSITIONAL_HYPERLINK_RELATIONSHIP: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink";
const STRICT_HYPERLINK_RELATIONSHIP: &str =
    "http://purl.oclc.org/ooxml/officeDocument/relationships/hyperlink";
pub(super) const TRANSITIONAL_ATTACHED_TEMPLATE_RELATIONSHIP: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/attachedTemplate";
const STRICT_ATTACHED_TEMPLATE_RELATIONSHIP: &str =
    "http://purl.oclc.org/ooxml/officeDocument/relationships/attachedTemplate";

fn is_hyperlink(relationship_type: &str) -> bool {
    matches!(
        relationship_type,
        TRANSITIONAL_HYPERLINK_RELATIONSHIP | STRICT_HYPERLINK_RELATIONSHIP
    )
}

pub(super) fn is_custom_xml_part(part: &str) -> bool {
    part.split_once('/')
        .is_some_and(|(folder, _)| folder.eq_ignore_ascii_case("customXml"))
}

pub(crate) fn is_inert_hyperlink_target(target: &str) -> bool {
    if target.is_empty()
        || target.contains('\\')
        || target.contains('\0')
        || target.chars().any(|character| character.is_ascii_control())
        || target.starts_with("//")
    {
        return false;
    }

    let Some((scheme, rest)) = target.split_once(':') else {
        return false;
    };
    match scheme.to_ascii_lowercase().as_str() {
        "https" | "http" => {
            let Some(authority_and_path) = rest.strip_prefix("//") else {
                return false;
            };
            let authority = authority_and_path
                .split(['/', '?', '#'])
                .next()
                .unwrap_or_default();
            !authority.is_empty() && !authority.contains('@')
        }
        "mailto" => {
            let Some((local, domain)) = rest.split_once('@') else {
                return false;
            };
            !local.is_empty()
                && !domain.is_empty()
                && !domain.contains('@')
                && !rest.contains(['/', '?', '#'])
        }
        _ => false,
    }
}

fn resolve_relationship_target(
    part: &str,
    target: &str,
    known_entries: &BTreeSet<String>,
) -> Result<String, SafetyError> {
    if target.is_empty()
        || target.contains('\0')
        || target.contains('\\')
        || target.starts_with("//")
        || target.contains(':')
    {
        return Err(SafetyError::target(
            SafetyCode::ExternalResource,
            "relationships",
            target,
            "external, UNC, file, and URI relationship targets are refused",
        ));
    }

    let base = split_relationship_part(part)?.0;
    let (base, relative) = match target.strip_prefix('/') {
        Some(relative) => ("", relative),
        None => (base, target),
    };
    let mut components = base
        .split('/')
        .filter(|component| !component.is_empty())
        .map(ToOwned::to_owned)
        .collect::<Vec<_>>();
    for component in relative.split('/') {
        match component {
            "" | "." => {
                return Err(SafetyError::target(
                    SafetyCode::UnsafePath,
                    "relationships",
                    target,
                    "empty and current-directory relationship path components are refused",
                ));
            }
            ".." => {
                components.pop().ok_or_else(|| {
                    SafetyError::target(
                        SafetyCode::UnsafePath,
                        "relationships",
                        target,
                        "relationship target escapes the package root",
                    )
                })?;
            }
            component => components.push(component.to_owned()),
        }
    }
    let resolved = components.join("/");
    if !known_entries.contains(&resolved) {
        return Err(SafetyError::target(
            SafetyCode::Malformed,
            "relationships",
            target,
            "internal relationship target is absent from the package",
        ));
    }
    Ok(resolved)
}

fn relationship_source_part(part: &str) -> Result<String, SafetyError> {
    let (prefix, source_name) = split_relationship_part(part)?;
    Ok(if prefix.is_empty() {
        source_name.to_owned()
    } else {
        format!("{prefix}/{source_name}")
    })
}

fn split_relationship_part(part: &str) -> Result<(&str, &str), SafetyError> {
    let (prefix, related) = part
        .rsplit_once("/_rels/")
        .or_else(|| part.strip_prefix("_rels/").map(|related| ("", related)))
        .ok_or_else(|| damaged(part, "relationship part is not in a _rels directory"))?;
    let source_name = related
        .strip_suffix(".rels")
        .ok_or_else(|| damaged(part, "relationship part does not end in .rels"))?;
    Ok((prefix, source_name))
}

fn damaged(part: &str, detail: &str) -> SafetyError {
    SafetyError::new(
        SafetyCode::Malformed,
        "relationships",
        format!("{part}: {detail}"),
    )
}
