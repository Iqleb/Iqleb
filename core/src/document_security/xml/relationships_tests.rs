use std::collections::{BTreeMap, BTreeSet};

use super::budget::{Relationship, XmlReport};
use super::relationships::{validate_embedded_workbooks, validate_relationship_chains, STEPS};
use crate::document_security::{SafetyCode, SafetyError, XmlLimits};

struct RelationshipSeed(u64);

impl RelationshipSeed {
    fn below(&mut self, bound: usize) -> usize {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) as usize % bound
    }
}

type Edges = Vec<(String, String)>;

fn reports(edges: &Edges) -> Vec<XmlReport> {
    let mut targets = BTreeMap::<&str, Vec<&str>>::new();
    for (source, target) in edges {
        targets.entry(source).or_default().push(target);
    }
    targets
        .into_iter()
        .map(|(source, targets)| {
            let (folder, file) = source.rsplit_once('/').expect("a part in a folder");
            XmlReport {
                part: format!("{folder}/_rels/{file}.rels"),
                bytes: 0,
                text_bytes: 0,
                max_depth: 0,
                relationships: targets
                    .into_iter()
                    .enumerate()
                    .map(|(index, target)| Relationship {
                        id: format!("rId{index}"),
                        relationship_type: "http://example.invalid/package".to_owned(),
                        target: target.to_owned(),
                        external_hyperlink: false,
                    })
                    .collect(),
                deferred: None,
            }
        })
        .collect()
}

fn part(index: usize) -> String {
    format!("word/part{index}.xml")
}

fn forward_edges(seed: &mut RelationshipSeed, parts: usize, count: usize) -> Edges {
    (0..count)
        .map(|_| {
            let source = seed.below(parts - 1);
            let target = source + 1 + seed.below(parts - 1 - source);
            (part(source), part(target))
        })
        .collect()
}

fn any_edges(seed: &mut RelationshipSeed, parts: usize, count: usize) -> Edges {
    (0..count)
        .map(|_| (part(seed.below(parts)), part(seed.below(parts))))
        .collect()
}

fn steps(work: impl FnOnce()) -> u64 {
    STEPS.with(|steps| steps.set(0));
    work();
    STEPS.with(|steps| steps.get())
}

fn walk_every_path(
    part: &str,
    graph: &BTreeMap<String, Vec<String>>,
    visiting: &mut BTreeSet<String>,
    depth: usize,
    limit: usize,
    explored: &mut Option<BTreeSet<String>>,
) -> Result<(), SafetyError> {
    if explored.as_ref().is_some_and(|done| done.contains(part)) {
        return Ok(());
    }
    if depth > limit {
        return Err(SafetyError::limit(
            "relationships",
            "relationship chain depth",
            depth as u64,
            limit as u64,
        ));
    }
    if !visiting.insert(part.to_owned()) {
        if explored.is_some() {
            return Ok(());
        }
        return Err(SafetyError::target(
            SafetyCode::Malformed,
            "relationships",
            part,
            "relationship cycle is refused",
        ));
    }
    for target in graph.get(part).into_iter().flatten() {
        if graph.contains_key(target) {
            walk_every_path(target, graph, visiting, depth + 1, limit, explored)?;
        }
    }
    visiting.remove(part);
    if let Some(done) = explored {
        done.insert(part.to_owned());
    }
    Ok(())
}

fn expected(edges: &Edges, limit: usize, back_references: bool) -> Result<(), SafetyError> {
    let mut graph = BTreeMap::<String, Vec<String>>::new();
    for (source, target) in edges {
        graph
            .entry(source.clone())
            .or_default()
            .push(target.clone());
    }
    let mut explored = back_references.then(BTreeSet::new);
    graph.keys().try_for_each(|source| {
        walk_every_path(
            source,
            &graph,
            &mut BTreeSet::new(),
            0,
            limit,
            &mut explored,
        )
    })
}

#[test]
fn relationship_work_grows_linearly() {
    let run = |count: usize| {
        let reports = reports(&forward_edges(&mut RelationshipSeed(7), 5, count));
        steps(|| {
            validate_relationship_chains(&reports, &XmlLimits::default(), false)
                .expect("a chain within the limit");
        })
    };
    let (small, large) = (run(20), run(160));
    assert!(large <= 8 * small, "{small} then {large} steps");
}

#[test]
fn workbook_relationship_work_grows_linearly() {
    let run = |count: usize| {
        let workbook = |index: usize| format!("word/embeddings/book{index}.xlsx");
        let edges: Edges = (0..count)
            .map(|index| (format!("word/charts/chart{index}.xml"), workbook(index)))
            .collect();
        let entries = (0..count).map(workbook).collect();
        let reports = reports(&edges);
        steps(|| {
            validate_embedded_workbooks(&entries, &reports).expect("workbooks of charts");
        })
    };
    let (small, large) = (run(20), run(160));
    assert!(large <= 8 * small, "{small} then {large} steps");
}

#[test]
fn relationship_checks_agree_with_walking_every_path() {
    let mut seed = RelationshipSeed(41);
    let mut outcomes = BTreeMap::<String, usize>::new();
    for round in 0..4_000 {
        let parts = 2 + seed.below(7);
        let count = 1 + seed.below(12);
        let edges = if round % 2 == 0 {
            forward_edges(&mut seed, parts, count)
        } else {
            any_edges(&mut seed, parts, count)
        };
        let limits = XmlLimits {
            max_relationship_chain: seed.below(5),
            ..XmlLimits::default()
        };
        let reports = reports(&edges);
        for back_references in [false, true] {
            let found = validate_relationship_chains(&reports, &limits, back_references);
            let expected = expected(&edges, limits.max_relationship_chain, back_references);
            assert_eq!(found, expected, "{edges:?} {limits:?} {back_references}");
            let outcome = found.map_or_else(|error| error.code().as_str(), |()| "accepted");
            *outcomes
                .entry(format!("{outcome} {back_references}"))
                .or_default() += 1;
        }
    }
    assert!(outcomes.len() == 5, "{outcomes:?}");
}
