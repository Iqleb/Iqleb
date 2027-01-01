use std::io::Cursor;

use quick_xml::events::{BytesStart, Event};
use quick_xml::name::{LocalName, ResolveResult};
use quick_xml::reader::NsReader;

use crate::document_security::{SafetyCode, SafetyError, WorkControl};

pub(super) const MAX_XML_DEPTH: usize = 128;
pub(super) const MAX_TREE_NODES: u64 = 4_000_000;

const NAMESPACES: [(&str, &str); 24] = [
    ("http://www.w3.org/XML/1998/namespace", "xml"),
    ("urn:oasis:names:tc:opendocument:xmlns:office:1.0", "office"),
    ("urn:oasis:names:tc:opendocument:xmlns:text:1.0", "text"),
    ("urn:oasis:names:tc:opendocument:xmlns:table:1.0", "table"),
    ("urn:oasis:names:tc:opendocument:xmlns:drawing:1.0", "draw"),
    ("urn:oasis:names:tc:opendocument:xmlns:style:1.0", "style"),
    (
        "urn:oasis:names:tc:opendocument:xmlns:presentation:1.0",
        "presentation",
    ),
    (
        "urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0",
        "fo",
    ),
    (
        "urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0",
        "svg",
    ),
    ("urn:oasis:names:tc:opendocument:xmlns:meta:1.0", "meta"),
    (
        "urn:oasis:names:tc:opendocument:xmlns:manifest:1.0",
        "manifest",
    ),
    ("urn:oasis:names:tc:opendocument:xmlns:script:1.0", "script"),
    (
        "urn:oasis:names:tc:opendocument:xmlns:animation:1.0",
        "anim",
    ),
    (
        "urn:oasis:names:tc:opendocument:xmlns:smil-compatible:1.0",
        "smil",
    ),
    ("http://www.w3.org/1999/xlink", "xlink"),
    ("http://purl.org/dc/elements/1.1/", "dc"),
    ("http://www.w3.org/1998/Math/MathML", "math"),
    (
        "urn:oasis:names:tc:opendocument:xmlns:datastyle:1.0",
        "number",
    ),
    ("urn:oasis:names:tc:opendocument:xmlns:form:1.0", "form"),
    ("urn:oasis:names:tc:opendocument:xmlns:chart:1.0", "chart"),
    ("urn:oasis:names:tc:opendocument:xmlns:dr3d:1.0", "dr3d"),
    ("urn:oasis:names:tc:opendocument:xmlns:of:1.2", "of"),
    (
        "urn:org:documentfoundation:names:experimental:office:xmlns:loext:1.0",
        "loext",
    ),
    ("http://openoffice.org/2009/office", "officeooo"),
];

#[derive(Clone, Debug)]
pub(super) enum Child {
    Text(String),
    Element(Node),
}

#[derive(Clone, Debug, Default)]
pub(super) struct Node {
    pub(super) name: String,
    attributes: Vec<(String, String)>,
    pub(super) children: Vec<Child>,
}

impl Node {
    pub(super) fn attr(&self, name: &str) -> Option<&str> {
        self.attributes
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    }

    pub(super) fn flag(&self, name: &str) -> Option<bool> {
        self.attr(name)
            .map(|value| matches!(value, "true" | "1" | "yes"))
    }

    pub(super) fn elements(&self) -> impl Iterator<Item = &Node> {
        self.children.iter().filter_map(|child| match child {
            Child::Element(node) => Some(node),
            Child::Text(_) => None,
        })
    }

    pub(super) fn child(&self, name: &str) -> Option<&Node> {
        self.elements().find(|child| child.name == name)
    }

    pub(super) fn all<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a Node> + 'a {
        self.elements().filter(move |child| child.name == name)
    }

    pub(super) fn text(&self) -> String {
        let mut text = String::new();
        for child in &self.children {
            match child {
                Child::Text(value) => text.push_str(value),
                Child::Element(node) => text.push_str(&node.text()),
            }
        }
        text
    }

    pub(super) fn has_text(&self) -> bool {
        self.children.iter().any(|child| match child {
            Child::Text(value) => !value.trim().is_empty(),
            Child::Element(node) => node.has_text(),
        })
    }
}

#[derive(Default)]
pub(super) struct TreeBudget {
    nodes: u64,
}

impl TreeBudget {
    fn node(&mut self) -> Result<(), SafetyError> {
        self.nodes += 1;
        if self.nodes > MAX_TREE_NODES {
            return Err(SafetyError::limit(
                "odp-xml",
                "XML nodes",
                self.nodes,
                MAX_TREE_NODES,
            ));
        }
        Ok(())
    }
}

pub(super) fn malformed(part: &str, message: impl Into<String>) -> SafetyError {
    SafetyError::new(
        SafetyCode::Malformed,
        "odp-xml",
        format!("{part}: {}", message.into()),
    )
}

fn prefix(namespace: &ResolveResult<'_>) -> &'static str {
    match namespace {
        ResolveResult::Bound(bound) => NAMESPACES
            .iter()
            .find(|(uri, _)| bound.as_ref() == *uri)
            .map_or("other", |(_, prefix)| prefix),
        _ => "none",
    }
}

fn key(namespace: &ResolveResult<'_>, local: LocalName<'_>) -> String {
    format!("{}:{}", prefix(namespace), local.as_ref())
}

pub(super) fn parse_tree(
    part: &str,
    bytes: &[u8],
    budget: &mut TreeBudget,
    control: &WorkControl,
) -> Result<Node, SafetyError> {
    let mut reader = NsReader::from_reader(Cursor::new(bytes));
    reader.resolver_mut().set_max_namespace_bindings(usize::MAX);
    let mut stack = vec![Node::default()];
    let mut buffer = Vec::new();
    loop {
        control.checkpoint()?;
        let event = reader
            .read_event_into(&mut buffer)
            .map_err(|error| malformed(part, error.to_string()))?;
        match event {
            Event::Start(element) => {
                budget.node()?;
                if stack.len() > MAX_XML_DEPTH {
                    return Err(SafetyError::limit(
                        "odp-xml",
                        "XML depth",
                        stack.len() as u64,
                        MAX_XML_DEPTH as u64,
                    ));
                }
                stack.push(element_node(&reader, &element, part)?);
            }
            Event::Empty(element) => {
                budget.node()?;
                let node = element_node(&reader, &element, part)?;
                push_child(&mut stack, node, part)?;
            }
            Event::End(_) => {
                let node = stack
                    .pop()
                    .ok_or_else(|| malformed(part, "unbalanced end tag"))?;
                push_child(&mut stack, node, part)?;
            }
            Event::Text(text) => append_text(&mut stack, &text, budget)?,
            Event::CData(text) => append_text(&mut stack, &text, budget)?,
            Event::GeneralRef(reference) => {
                let character = match reference.as_ref() {
                    "amp" => '&',
                    "lt" => '<',
                    "gt" => '>',
                    "apos" => '\'',
                    "quot" => '"',
                    _ if reference.is_char_ref() => reference
                        .resolve_char_ref()
                        .ok()
                        .flatten()
                        .ok_or_else(|| malformed(part, "invalid character reference"))?,
                    _ => {
                        return Err(SafetyError::target(
                            SafetyCode::UnsupportedFeature,
                            "odp-xml",
                            part,
                            "custom entity reference is refused",
                        ))
                    }
                };
                append_text(&mut stack, character.encode_utf8(&mut [0; 4]), budget)?;
            }
            Event::DocType(_) => {
                return Err(SafetyError::target(
                    SafetyCode::UnsupportedFeature,
                    "odp-xml",
                    part,
                    "document type declarations are refused",
                ))
            }
            Event::Eof => break,
            _ => {}
        }
        buffer.clear();
    }
    let mut document = stack
        .pop()
        .filter(|_| stack.is_empty())
        .ok_or_else(|| malformed(part, "unclosed element"))?;
    match document.children.pop() {
        Some(Child::Element(root)) if document.children.is_empty() => Ok(root),
        _ => Err(malformed(part, "part has no single XML root")),
    }
}

fn element_node(
    reader: &NsReader<Cursor<&[u8]>>,
    element: &BytesStart<'_>,
    part: &str,
) -> Result<Node, SafetyError> {
    let (namespace, local) = reader.resolver().resolve_element(element.name());
    let mut attributes = Vec::new();
    for attribute in element.attributes() {
        let attribute = attribute.map_err(|error| malformed(part, error.to_string()))?;
        let (attribute_namespace, local) = reader.resolver().resolve_attribute(attribute.key);
        let value = attribute
            .normalized_value(quick_xml::XmlVersion::Implicit1_0)
            .map_err(|error| malformed(part, error.to_string()))?
            .into_owned();
        attributes.push((key(&attribute_namespace, local), value));
    }
    Ok(Node {
        name: key(&namespace, local),
        attributes,
        children: Vec::new(),
    })
}

fn push_child(stack: &mut [Node], node: Node, part: &str) -> Result<(), SafetyError> {
    stack
        .last_mut()
        .ok_or_else(|| malformed(part, "unbalanced end tag"))?
        .children
        .push(Child::Element(node));
    Ok(())
}

fn append_text(stack: &mut [Node], text: &str, budget: &mut TreeBudget) -> Result<(), SafetyError> {
    if let [_, .., node] = stack {
        match node.children.last_mut() {
            Some(Child::Text(existing)) => existing.push_str(text),
            _ => {
                budget.node()?;
                node.children.push(Child::Text(text.to_owned()));
            }
        }
    }
    Ok(())
}
