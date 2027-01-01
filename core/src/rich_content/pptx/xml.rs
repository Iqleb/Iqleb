use super::*;

const RELATIONSHIP_NAMESPACES: [&str; 2] = [
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships",
    "http://purl.oclc.org/ooxml/officeDocument/relationships",
];

#[derive(Clone, Debug, Default)]
pub(super) struct Node {
    pub(super) name: String,
    attributes: Vec<(String, Arc<str>)>,
    pub(super) children: Vec<Node>,
    pub(super) text: String,
}

impl Node {
    pub(super) fn attr(&self, name: &str) -> Option<&str> {
        self.attributes
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| &**value)
    }

    pub(super) fn attr_shared(&self, name: &str) -> Option<Arc<str>> {
        self.attributes
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.clone())
    }

    pub(super) fn size(&self) -> u64 {
        1 + self.children.iter().map(Node::size).sum::<u64>()
    }

    pub(super) fn relationship(&self, name: &str) -> Option<&str> {
        self.attr(&format!("r:{name}"))
    }

    pub(super) fn int(&self, name: &str) -> Option<i64> {
        self.attr(name)?.trim().parse().ok()
    }

    pub(super) fn flag(&self, name: &str) -> Option<bool> {
        self.attr(name)
            .map(|value| matches!(value, "1" | "true" | "on"))
    }

    pub(super) fn elements(&self) -> impl Iterator<Item = &Node> {
        self.children.iter().flat_map(Node::resolved)
    }

    pub(super) fn resolved(&self) -> Box<dyn Iterator<Item = &Node> + '_> {
        if self.name != "AlternateContent" {
            return Box::new(std::iter::once(self));
        }
        let branch = self
            .children
            .iter()
            .find(|child| child.name == "Fallback")
            .or_else(|| self.children.iter().find(|child| child.name == "Choice"));
        Box::new(branch.into_iter().flat_map(|branch| branch.elements()))
    }

    pub(super) fn child(&self, name: &str) -> Option<&Node> {
        self.elements().find(|child| child.name == name)
    }

    pub(super) fn path(&self, names: &[&str]) -> Option<&Node> {
        names.iter().try_fold(self, |node, name| node.child(name))
    }

    pub(super) fn all<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a Node> + 'a {
        self.elements().filter(move |child| child.name == name)
    }

    pub(super) fn weight(&self, bytes_per_unit: usize) -> u64 {
        let bytes = self.text.len()
            + self
                .attributes
                .iter()
                .map(|(_, value)| value.len())
                .sum::<usize>();
        1 + (bytes / bytes_per_unit) as u64
            + self
                .children
                .iter()
                .map(|child| child.weight(bytes_per_unit))
                .sum::<u64>()
    }

    pub(super) fn contains(&self, name: &str) -> bool {
        self.name == name || self.elements().any(|child| child.contains(name))
    }
}

pub(super) fn parse_tree(
    part: &str,
    bytes: &[u8],
    budget: &mut ReadBudget,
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
                budget.node(part)?;
                stack.push(element_node(&reader, &element, part)?);
            }
            Event::Empty(element) => {
                budget.node(part)?;
                let node = element_node(&reader, &element, part)?;
                push_child(&mut stack, node, part)?;
            }
            Event::End(_) => {
                let node = stack
                    .pop()
                    .ok_or_else(|| malformed(part, "unbalanced end tag"))?;
                push_child(&mut stack, node, part)?;
            }
            Event::Text(text) => append_text(&mut stack, &text),
            Event::CData(text) => append_text(&mut stack, &text),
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
                            "pptx-xml",
                            part,
                            "custom entity reference is refused",
                        ))
                    }
                };
                append_text(&mut stack, character.encode_utf8(&mut [0; 4]));
            }
            Event::DocType(_) => {
                return Err(SafetyError::target(
                    SafetyCode::UnsupportedFeature,
                    "pptx-xml",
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
    document
        .children
        .pop()
        .filter(|_| document.children.is_empty())
        .ok_or_else(|| malformed(part, "part has no single XML root"))
}

fn element_node(
    reader: &NsReader<Cursor<&[u8]>>,
    element: &BytesStart<'_>,
    part: &str,
) -> Result<Node, SafetyError> {
    let mut attributes = Vec::new();
    for attribute in element.attributes() {
        let attribute = attribute.map_err(|error| malformed(part, error.to_string()))?;
        let (namespace, local) = reader.resolver().resolve_attribute(attribute.key);
        let local = local.as_ref().to_owned();
        let key = match namespace {
            ResolveResult::Bound(namespace)
                if RELATIONSHIP_NAMESPACES.contains(&namespace.as_ref()) =>
            {
                format!("r:{local}")
            }
            _ => local,
        };
        let value = attribute
            .normalized_value(quick_xml::XmlVersion::Implicit1_0)
            .map_err(|error| malformed(part, error.to_string()))?;
        attributes.push((key, Arc::from(&*value)));
    }
    Ok(Node {
        name: element.local_name().as_ref().to_owned(),
        attributes,
        children: Vec::new(),
        text: String::new(),
    })
}

fn push_child(stack: &mut [Node], node: Node, part: &str) -> Result<(), SafetyError> {
    stack
        .last_mut()
        .ok_or_else(|| malformed(part, "unbalanced end tag"))?
        .children
        .push(node);
    Ok(())
}

fn append_text(stack: &mut [Node], text: &str) {
    if let [_, .., node] = stack {
        node.text.push_str(text);
    }
}

pub(super) fn malformed(part: &str, message: impl Into<String>) -> SafetyError {
    SafetyError::new(
        SafetyCode::Malformed,
        "pptx-xml",
        format!("{part}: {}", message.into()),
    )
}
