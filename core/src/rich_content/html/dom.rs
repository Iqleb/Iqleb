use std::borrow::Cow;
use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::rc::Rc;

use html5ever::tendril::StrTendril;
use html5ever::tree_builder::{ElemName, ElementFlags, NodeOrText, QuirksMode, TreeSink};
use html5ever::{local_name, ns, Attribute, LocalName, Namespace, QualName};

use super::limits::{
    MAX_ATTRIBUTE_BYTES, MAX_ATTRIBUTE_TOTAL_BYTES, MAX_DATA_URI_BYTES, MAX_DEPTH,
    MAX_ELEMENT_NAMES, MAX_NODES, MAX_TEXT_BYTES,
};
use super::pages::FOLDED;

#[cfg(test)]
thread_local! {
    pub(super) static STEPS: Cell<usize> = const { Cell::new(0) };
}

pub(super) type NodeId = usize;

pub(super) const DOCUMENT: NodeId = 0;

pub(super) enum NodeData {
    Document,
    Element(Element),
    Text(String),
    Other,
}

pub(super) struct Element {
    pub namespace: Namespace,
    pub name: LocalName,
    pub attributes: Vec<(LocalName, String)>,
    pub event_attributes: u32,
    pub template_contents: Option<NodeId>,
}

impl Element {
    pub(super) fn is_html(&self, name: &LocalName) -> bool {
        self.namespace == ns!(html) && self.name == *name
    }

    pub(super) fn attribute(&self, name: &LocalName) -> Option<&str> {
        self.attributes
            .iter()
            .find(|(candidate, _)| candidate == name)
            .map(|(_, value)| value.as_str())
    }
}

pub(super) struct Node {
    pub data: NodeData,
    pub parent: Option<NodeId>,
    pub children: Vec<NodeId>,
}

pub(super) struct Dom {
    pub nodes: Vec<Node>,
    pub attributes_dropped: usize,
}

#[derive(Default)]
pub(super) struct Budget {
    exceeded: Cell<Option<(&'static str, usize)>>,
}

impl Budget {
    pub(super) fn exceeded(&self) -> Option<(&'static str, usize)> {
        self.exceeded.get()
    }

    pub(super) fn trip(&self, resource: &'static str, limit: usize) {
        if self.exceeded.get().is_none() {
            self.exceeded.set(Some((resource, limit)));
        }
    }
}

pub(super) struct Sink {
    nodes: RefCell<Vec<Node>>,
    names: RefCell<HashSet<LocalName>>,
    budget: Rc<Budget>,
    text_bytes: Cell<usize>,
    attribute_bytes: Cell<usize>,
    attributes_dropped: Cell<usize>,
}

pub(super) struct OwnedName {
    namespace: Namespace,
    local: LocalName,
}

impl std::fmt::Debug for OwnedName {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", &*self.local)
    }
}

impl ElemName for OwnedName {
    fn ns(&self) -> &Namespace {
        &self.namespace
    }

    fn local_name(&self) -> &LocalName {
        &self.local
    }
}

impl Sink {
    pub(super) fn new(budget: Rc<Budget>) -> Self {
        Self {
            nodes: RefCell::new(vec![Node {
                data: NodeData::Document,
                parent: None,
                children: Vec::new(),
            }]),
            names: RefCell::default(),
            budget,
            text_bytes: Cell::new(0),
            attribute_bytes: Cell::new(0),
            attributes_dropped: Cell::new(0),
        }
    }

    fn push(&self, data: NodeData) -> NodeId {
        let mut nodes = self.nodes.borrow_mut();
        if nodes.len() >= MAX_NODES {
            self.budget.trip("node count", MAX_NODES);
        }
        nodes.push(Node {
            data,
            parent: None,
            children: Vec::new(),
        });
        nodes.len() - 1
    }

    fn keep_attribute(&self, name: &LocalName, value: &str) -> bool {
        let limit = if *name == local_name!("src") {
            MAX_DATA_URI_BYTES
        } else {
            MAX_ATTRIBUTE_BYTES
        };
        if value.len() > limit {
            self.attributes_dropped
                .set(self.attributes_dropped.get() + 1);
            return false;
        }
        let total = self.attribute_bytes.get() + value.len();
        if total > MAX_ATTRIBUTE_TOTAL_BYTES {
            self.budget
                .trip("attribute bytes", MAX_ATTRIBUTE_TOTAL_BYTES);
            return false;
        }
        self.attribute_bytes.set(total);
        true
    }

    fn collect_attributes(
        &self,
        attributes: Vec<Attribute>,
        into: &mut Vec<(LocalName, String)>,
        events: &mut u32,
    ) {
        #[cfg(test)]
        STEPS.with(|steps| steps.set(steps.get() + attributes.len()));
        for attribute in attributes {
            if attribute.name.ns != ns!() {
                continue;
            }
            let name = attribute.name.local;
            if let Some(folded) = name.strip_prefix(FOLDED) {
                *events += folded.parse::<u32>().unwrap_or(0);
            } else if is_event_attribute(&name) {
                *events += 1;
            } else if is_kept_attribute(&name)
                && !into.iter().any(|(existing, _)| *existing == name)
            {
                let value: &str = &attribute.value;
                if self.keep_attribute(&name, value) {
                    into.push((name, value.to_owned()));
                }
            }
        }
    }

    fn attach(&self, parent: NodeId, child: NodeId, index: Option<usize>) {
        let mut nodes = self.nodes.borrow_mut();
        let depth = std::iter::successors(Some(parent), |id| nodes[*id].parent)
            .filter(|id| !matches!(nodes[*id].data, NodeData::Other))
            .take(MAX_DEPTH + 1)
            .count();
        if depth > MAX_DEPTH {
            self.budget.trip("nesting depth", MAX_DEPTH);
        }
        nodes[child].parent = Some(parent);
        match index {
            Some(index) => nodes[parent].children.insert(index, child),
            None => nodes[parent].children.push(child),
        }
    }

    fn detach(&self, child: NodeId) {
        let mut nodes = self.nodes.borrow_mut();
        if let Some(parent) = nodes[child].parent.take() {
            let children = &mut nodes[parent].children;
            if let Some(index) = children.iter().rposition(|candidate| *candidate == child) {
                children.remove(index);
            }
        }
    }

    fn add_text(&self, parent: NodeId, index: Option<usize>, text: &str) {
        let total = self.text_bytes.get() + text.len();
        self.text_bytes.set(total);
        if total > MAX_TEXT_BYTES {
            self.budget.trip("text bytes", MAX_TEXT_BYTES);
            return;
        }
        let neighbour = {
            let nodes = self.nodes.borrow();
            let children = &nodes[parent].children;
            let before = match index {
                Some(0) => None,
                Some(index) => children.get(index - 1),
                None => children.last(),
            };
            before.copied()
        };
        if let Some(neighbour) = neighbour {
            if let NodeData::Text(existing) = &mut self.nodes.borrow_mut()[neighbour].data {
                existing.push_str(text);
                return;
            }
        }
        let node = self.push(NodeData::Text(text.to_owned()));
        self.attach(parent, node, index);
    }

    fn insert(&self, parent: NodeId, index: Option<usize>, child: NodeOrText<NodeId>) {
        match child {
            NodeOrText::AppendText(text) => self.add_text(parent, index, &text),
            NodeOrText::AppendNode(node) => {
                self.detach(node);
                self.attach(parent, node, index);
            }
        }
    }
}

pub(super) fn is_event_attribute(name: &LocalName) -> bool {
    let name: &str = name;
    name.len() > 2 && name.starts_with("on") && name.bytes().all(|b| b.is_ascii_lowercase())
}

pub(super) fn is_kept_attribute(name: &LocalName) -> bool {
    matches!(
        *name,
        local_name!("href")
            | local_name!("src")
            | local_name!("alt")
            | local_name!("title")
            | local_name!("dir")
            | local_name!("lang")
            | local_name!("colspan")
            | local_name!("rowspan")
            | local_name!("start")
            | local_name!("reversed")
            | local_name!("type")
            | local_name!("value")
            | local_name!("name")
            | local_name!("content")
            | local_name!("linethickness")
            | local_name!("open")
            | local_name!("close")
            | local_name!("separators")
    )
}

impl TreeSink for Sink {
    type Handle = NodeId;
    type Output = Dom;
    type ElemName<'a> = OwnedName;

    fn finish(self) -> Dom {
        Dom {
            nodes: self.nodes.into_inner(),
            attributes_dropped: self.attributes_dropped.get(),
        }
    }

    fn parse_error(&self, _message: Cow<'static, str>) {}

    fn get_document(&self) -> NodeId {
        DOCUMENT
    }

    fn elem_name<'a>(&'a self, target: &'a NodeId) -> OwnedName {
        match &self.nodes.borrow()[*target].data {
            NodeData::Element(element) => OwnedName {
                namespace: element.namespace.clone(),
                local: element.name.clone(),
            },
            _ => OwnedName {
                namespace: ns!(),
                local: local_name!(""),
            },
        }
    }

    fn create_element(
        &self,
        name: QualName,
        attributes: Vec<Attribute>,
        flags: ElementFlags,
    ) -> NodeId {
        let mut names = self.names.borrow_mut();
        if !names.contains(&name.local) {
            names.insert(name.local.clone());
            if names.len() > MAX_ELEMENT_NAMES {
                self.budget.trip("element names", MAX_ELEMENT_NAMES);
            }
        }
        let mut kept = Vec::new();
        let mut event_attributes = 0;
        self.collect_attributes(attributes, &mut kept, &mut event_attributes);
        let template_contents = flags.template.then(|| self.push(NodeData::Other));
        let element = self.push(NodeData::Element(Element {
            namespace: name.ns,
            name: name.local,
            attributes: kept,
            event_attributes,
            template_contents,
        }));
        if let Some(contents) = template_contents {
            self.nodes.borrow_mut()[contents].parent = Some(element);
        }
        element
    }

    fn create_comment(&self, _text: StrTendril) -> NodeId {
        self.push(NodeData::Other)
    }

    fn create_pi(&self, _target: StrTendril, _data: StrTendril) -> NodeId {
        self.push(NodeData::Other)
    }

    fn append(&self, parent: &NodeId, child: NodeOrText<NodeId>) {
        self.insert(*parent, None, child);
    }

    fn append_based_on_parent_node(
        &self,
        element: &NodeId,
        previous: &NodeId,
        child: NodeOrText<NodeId>,
    ) {
        if self.nodes.borrow()[*element].parent.is_some() {
            self.append_before_sibling(element, child);
        } else {
            self.append(previous, child);
        }
    }

    fn append_doctype_to_document(&self, _: StrTendril, _: StrTendril, _: StrTendril) {}

    fn get_template_contents(&self, target: &NodeId) -> NodeId {
        match &self.nodes.borrow()[*target].data {
            NodeData::Element(Element {
                template_contents: Some(contents),
                ..
            }) => *contents,
            _ => DOCUMENT,
        }
    }

    fn same_node(&self, x: &NodeId, y: &NodeId) -> bool {
        x == y
    }

    fn set_quirks_mode(&self, _mode: QuirksMode) {}

    fn append_before_sibling(&self, sibling: &NodeId, child: NodeOrText<NodeId>) {
        let location = {
            let nodes = self.nodes.borrow();
            nodes[*sibling].parent.map(|parent| {
                let index = nodes[parent]
                    .children
                    .iter()
                    .rposition(|candidate| candidate == sibling)
                    .unwrap_or(0);
                (parent, index)
            })
        };
        let Some((parent, mut index)) = location else {
            return;
        };
        if let NodeOrText::AppendNode(node) = &child {
            let nodes = self.nodes.borrow();
            if nodes[*node].parent == Some(parent) {
                if let Some(old) = nodes[parent].children.iter().rposition(|c| c == node) {
                    if old < index {
                        index -= 1;
                    }
                }
            }
        }
        self.insert(parent, Some(index), child);
    }

    fn add_attrs_if_missing(&self, target: &NodeId, attributes: Vec<Attribute>) {
        let mut kept = Vec::new();
        let mut events = 0;
        self.collect_attributes(attributes, &mut kept, &mut events);
        if let NodeData::Element(element) = &mut self.nodes.borrow_mut()[*target].data {
            element.event_attributes += events;
            for (name, value) in kept {
                if element.attribute(&name).is_none() {
                    element.attributes.push((name, value));
                }
            }
        }
    }

    fn remove_from_parent(&self, target: &NodeId) {
        self.detach(*target);
    }

    fn reparent_children(&self, node: &NodeId, new_parent: &NodeId) {
        let moved = std::mem::take(&mut self.nodes.borrow_mut()[*node].children);
        for child in moved {
            self.nodes.borrow_mut()[child].parent = None;
            self.attach(*new_parent, child, None);
        }
    }
}
