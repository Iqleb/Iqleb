use quick_xml::escape::resolve_predefined_entity;
use quick_xml::events::{BytesRef, Event};
use quick_xml::reader::Reader;

use super::table::MAX_CELL_BYTES;

pub(crate) const MAX_ELEMENT_DEPTH: usize = 128;
pub(crate) const MAX_ATTRIBUTES: usize = 256;
const TEXT_ELEMENTS: [&str; 4] = ["name", "description", "value", "SimpleData"];

#[derive(Debug, Default)]
pub(crate) struct Node {
    pub(crate) name: String,
    pub(crate) attrs: Vec<(String, String)>,
    pub(crate) text: String,
    pub(crate) children: Vec<Node>,
    content_start: usize,
}

impl Node {
    pub(crate) fn attr(&self, name: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    }

    pub(crate) fn child(&self, name: &str) -> Option<&Node> {
        self.children.iter().find(|child| child.name == name)
    }

    pub(crate) fn children_named<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a Node> {
        self.children.iter().filter(move |child| child.name == name)
    }

    pub(crate) fn child_text(&self, name: &str) -> Option<&str> {
        self.child(name)
            .map(|child| child.text.trim())
            .filter(|text| !text.is_empty())
    }

    pub(crate) fn child_value(&self, name: &str) -> Option<&str> {
        self.child(name).map(|child| child.text.as_str())
    }
}

fn resolve(reference: &BytesRef) -> Result<char, String> {
    if reference.is_char_ref() {
        return reference
            .resolve_char_ref()
            .map_err(|e| format!("a character reference is invalid: {e}"))?
            .ok_or_else(|| "a character reference is unterminated".to_owned());
    }
    let name: &str = reference;
    resolve_predefined_entity(name)
        .and_then(|text| text.chars().next())
        .ok_or_else(|| {
            format!("the entity &{name}; is not defined; entity declarations are refused")
        })
}

fn push_text(node: &mut Node, text: &str) -> Result<(), String> {
    if node.text.len() + text.len() > MAX_CELL_BYTES {
        return Err(format!(
            "the text of an element is above the {MAX_CELL_BYTES}-byte limit"
        ));
    }
    node.text.push_str(text);
    Ok(())
}

fn open_node(tag: &quick_xml::events::BytesStart) -> Result<Node, String> {
    let name = tag.local_name().as_ref().to_owned();
    let mut attrs = Vec::new();
    for (position, attribute) in tag.attributes().enumerate() {
        let attribute = attribute.map_err(|e| format!("an attribute is malformed: {e}"))?;
        if position >= MAX_ATTRIBUTES {
            return Err(format!(
                "an element has more than {MAX_ATTRIBUTES} attributes"
            ));
        }
        if attribute.key.as_namespace_binding().is_some() {
            continue;
        }
        let key = attribute.key.local_name().as_ref().to_owned();
        let value = attribute
            .normalized_value(quick_xml::XmlVersion::Implicit1_0)
            .map_err(|e| format!("an attribute value is malformed: {e}"))?
            .into_owned();
        attrs.push((key, value));
    }
    Ok(Node {
        name,
        attrs,
        ..Node::default()
    })
}

fn holds_markup(node: &Node, above: &[Node]) -> bool {
    let is_text = |node: &Node| TEXT_ELEMENTS.contains(&node.name.as_str());
    !node.children.is_empty()
        && is_text(node)
        && !above.iter().any(is_text)
        && above.first().is_some_and(|root| root.name != "gpx")
}

fn check_declaration(declaration: &quick_xml::events::BytesDecl) -> Result<(), String> {
    if let Some(Ok(encoding)) = declaration.encoding() {
        let encoding = encoding.to_ascii_lowercase();
        if encoding != "utf-8" && encoding != "utf8" {
            return Err(format!(
                "the XML declares the encoding {encoding}; only UTF-8 is read"
            ));
        }
    }
    Ok(())
}

pub(super) fn check_root(root: &Node, expected: &str) -> Result<(), String> {
    if root.name != expected {
        return Err(format!(
            "the root element is <{}>, not <{expected}>",
            if root.name.is_empty() {
                "?"
            } else {
                &root.name
            }
        ));
    }
    Ok(())
}

pub(crate) fn parse(bytes: &[u8]) -> Result<Node, String> {
    parse_below(bytes, 0)
}

pub(super) fn parse_below(bytes: &[u8], levels_above: usize) -> Result<Node, String> {
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    if bytes.starts_with(&[0xFF, 0xFE]) || bytes.starts_with(&[0xFE, 0xFF]) {
        return Err("the XML is UTF-16; only UTF-8 is read".to_owned());
    }
    let mut reader = Reader::from_reader(bytes);
    let mut stack: Vec<Node> = Vec::new();
    let mut root: Option<Node> = None;
    loop {
        let event = reader.read_event().map_err(|e| {
            format!(
                "the XML is malformed at byte {}: {e}",
                reader.error_position()
            )
        })?;
        match event {
            Event::Decl(declaration) => check_declaration(&declaration)?,
            Event::DocType(doctype) => {
                let text = doctype.into_inner().to_ascii_uppercase();
                if text.contains("ENTITY") || text.contains('[') {
                    return Err("the XML declares entities in a DOCTYPE; entity declarations and external entities are refused".to_owned());
                }
            }
            Event::Start(tag) => {
                if levels_above + stack.len() >= MAX_ELEMENT_DEPTH {
                    return Err(format!(
                        "elements are nested deeper than {MAX_ELEMENT_DEPTH} levels"
                    ));
                }
                let mut node = open_node(&tag)?;
                node.content_start = reader.buffer_position() as usize;
                stack.push(node);
            }
            Event::Empty(tag) => {
                let node = open_node(&tag)?;
                match stack.last_mut() {
                    Some(parent) => parent.children.push(node),
                    None if root.is_none() => root = Some(node),
                    None => return Err("the XML has more than one root element".to_owned()),
                }
            }
            Event::End(_) => {
                let mut node = stack
                    .pop()
                    .ok_or_else(|| "an end tag has no start tag".to_owned())?;
                let holds_elements = !node.children.is_empty();
                if holds_markup(&node, &stack) {
                    let source = &bytes[node.content_start..reader.buffer_position() as usize];
                    let end = source.windows(2).rposition(|pair| pair == b"</");
                    let markup =
                        String::from_utf8_lossy(&source[..end.unwrap_or(0)]).replace("\r\n", "\n");
                    node.text.clear();
                    push_text(&mut node, &markup)?;
                    node.children.clear();
                }
                node.text = if holds_elements {
                    node.text.trim().to_owned()
                } else {
                    node.text.as_str().to_owned()
                };
                match stack.last_mut() {
                    Some(parent) => parent.children.push(node),
                    None if root.is_none() => root = Some(node),
                    None => return Err("the XML has more than one root element".to_owned()),
                }
            }
            Event::Text(text) => {
                if let Some(node) = stack.last_mut() {
                    push_text(node, &text.xml10_content())?;
                }
            }
            Event::CData(text) => {
                if let Some(node) = stack.last_mut() {
                    push_text(node, &text.xml10_content())?;
                }
            }
            Event::GeneralRef(reference) => {
                if let Some(node) = stack.last_mut() {
                    let mut buffer = [0u8; 4];
                    push_text(node, resolve(&reference)?.encode_utf8(&mut buffer))?;
                }
            }
            Event::Eof => break,
            _ => {}
        }
    }
    if !stack.is_empty() {
        return Err("the XML ends before every element is closed".to_owned());
    }
    root.ok_or_else(|| "the XML has no root element".to_owned())
}
