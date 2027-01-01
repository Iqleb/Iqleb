use std::collections::hash_map::Entry;
use std::collections::HashMap;
use std::mem::size_of;

use usvg::roxmltree::{Document, Node, NodeId, StringStorage};

use super::read_limit::{numbers, segments};
use crate::error::ImageMemoryDetail;
use crate::ImageError;

const SVG_NAMESPACE: &str = "http://www.w3.org/2000/svg";
const XLINK_NAMESPACE: &str = "http://www.w3.org/1999/xlink";
const XML_NAMESPACE: &str = "http://www.w3.org/XML/1998/namespace";
const POINT_BYTES: u64 = 8;
const NODE_BYTES: u64 = 48;
const ATTRIBUTE_BYTES: u64 = size_of::<StringStorage>() as u64 + 8;
const GROUP_BYTES: u64 = size_of::<usvg::Group>() as u64;
const FONT_ATTRIBUTES: u64 = 18;
const MAX_ELEMENTS: u64 = 1_000_000;
const STAGE: &str = "the drawing";

pub(super) fn check(document: &Document, source: &str, limit: u64) -> Result<(), ImageError> {
    let (required, count) = held_bytes(document);
    if required <= limit {
        return Ok(());
    }
    if count > MAX_ELEMENTS {
        return Err(ImageError::UnsupportedSvg {
            path: source.to_string(),
            reason: super::TOO_MANY_ELEMENTS.to_string(),
        });
    }
    Err(ImageError::NeedsMemory {
        path: source.to_string(),
        detail: ImageMemoryDetail::Charged {
            stage: STAGE.to_string(),
            required,
            limit,
        },
    })
}

fn svg_name<'a>(node: Node<'a, '_>) -> &'a str {
    match node.tag_name().namespace() {
        None | Some(SVG_NAMESPACE) => node.tag_name().name(),
        _ => "",
    }
}

fn value<'a>(node: Node<'a, '_>, name: &str) -> &'a str {
    let read = |namespace: Option<&str>| {
        matches!(
            namespace,
            None | Some(SVG_NAMESPACE | XLINK_NAMESPACE | XML_NAMESPACE)
        )
    };
    node.attributes()
        .find(|a| a.name() == name && read(a.namespace()))
        .map_or("", |a| a.value())
}

fn group(name: &str) -> bool {
    matches!(name, "svg" | "g" | "a" | "switch" | "use" | "symbol")
}

fn shape(name: &str) -> bool {
    matches!(
        name,
        "path" | "polyline" | "polygon" | "rect" | "circle" | "ellipse" | "line"
    )
}

fn definition(name: &str) -> bool {
    matches!(name, "clipPath" | "mask" | "pattern" | "marker")
}

fn target<'a, 'input>(
    node: Node<'a, 'input>,
    ids: &HashMap<&str, Node<'a, 'input>>,
) -> Option<Node<'a, 'input>> {
    let link = |namespace| {
        node.attributes()
            .find(|a| a.name() == "href" && a.namespace() == namespace)
    };
    let link = link(None).or_else(|| link(Some(XLINK_NAMESPACE)))?;
    let id = link.value().trim_ascii_start().strip_prefix('#')?;
    ids.get(id.split(' ').next()?).copied()
}

fn parts<'a, 'input>(
    node: Node<'a, 'input>,
    ids: &HashMap<&str, Node<'a, 'input>>,
) -> Vec<Node<'a, 'input>> {
    match svg_name(node) {
        "use" => target(node, ids).into_iter().collect(),
        _ => node.children().filter(Node::is_element).collect(),
    }
}

fn data_bytes(points: u64, verbs: u64) -> u64 {
    let grown = |count: u64| count.checked_next_power_of_two().unwrap_or(u64::MAX);
    grown(points)
        .saturating_mul(POINT_BYTES)
        .saturating_add(grown(verbs))
}

fn element_bytes(node: Node) -> u64 {
    let declared = node.attribute("style").unwrap_or("").split(';');
    let declared = declared.map(|text| match text.split(':').next().map(str::trim) {
        Some("font") => FONT_ATTRIBUTES,
        Some("marker") => 3,
        _ => 1,
    });
    let attributes = node.attributes().len() as u64 + declared.sum::<u64>();
    NODE_BYTES + attributes * ATTRIBUTE_BYTES
}

fn shape_bytes(node: Node) -> u64 {
    let (mut points, mut verbs) = (0u64, 0u64);
    match svg_name(node) {
        "path" => segments(value(node, "d"), |kind, pieces| {
            let (more, each) = match kind {
                b'Z' => (2, 1),
                b'S' | b'C' => (1, 3),
                b'Q' | b'T' => (1, 2),
                _ => pieces.map_or((1, 1), |pieces| (pieces, 3)),
            };
            verbs = verbs.saturating_add(more);
            points = points.saturating_add(more.saturating_mul(each));
        }),
        "polyline" | "polygon" => {
            points = numbers(value(node, "points")) / 2;
            verbs = points + 1;
        }
        _ => (points, verbs) = (16, 8),
    }
    data_bytes(points, verbs).saturating_add(size_of::<usvg::Path>() as u64 + GROUP_BYTES)
}

#[derive(Clone, Copy, Default)]
struct Held {
    count: u64,
    elements: u64,
    drawn: u64,
}

fn total(node: Node, parts: &[Node], held: &HashMap<NodeId, Held>) -> Held {
    let name = svg_name(node);
    let mut sum = Held {
        count: 1,
        elements: element_bytes(node),
        drawn: 0,
    };
    for part in parts {
        let part = held.get(&part.id()).copied().unwrap_or_default();
        sum.count = sum.count.saturating_add(part.count);
        sum.elements = sum.elements.saturating_add(part.elements);
        sum.drawn = sum.drawn.saturating_add(part.drawn);
    }
    if shape(name) {
        sum.drawn = shape_bytes(node);
    } else if group(name) {
        let clip = match name {
            "symbol" => size_of::<usvg::Path>() as u64 + 2 * GROUP_BYTES,
            _ => 0,
        };
        sum.drawn = sum.drawn.saturating_add(2 * GROUP_BYTES + clip);
    } else if !definition(name) {
        sum.drawn = 0;
    }
    sum
}

pub(super) fn held_bytes(document: &Document) -> (u64, u64) {
    let mut ids = HashMap::new();
    for node in document.descendants() {
        if let Some(id) = node.attribute("id") {
            ids.entry(id).or_insert(node);
        }
    }
    let mut held = HashMap::new();
    let mut defined = 0u64;
    let mut waiting = vec![(document.root_element(), false)];
    while let Some((node, counted)) = waiting.pop() {
        if counted {
            let mut sum = total(node, &parts(node, &ids), &held);
            if definition(svg_name(node)) {
                defined = defined.saturating_add(std::mem::take(&mut sum.drawn));
            }
            held.insert(node.id(), sum);
        } else if let Entry::Vacant(entry) = held.entry(node.id()) {
            entry.insert(Held::default());
            waiting.push((node, true));
            waiting.extend(parts(node, &ids).into_iter().map(|part| (part, false)));
        }
    }
    let root = held.get(&document.root_element().id()).copied();
    let root = root.unwrap_or_default();
    let bytes = root.elements.saturating_add(root.drawn);
    (bytes.saturating_add(defined), root.count)
}

#[cfg(test)]
mod tests;
