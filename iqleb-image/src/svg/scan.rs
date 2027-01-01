use std::collections::HashSet;

use usvg::roxmltree::{Document, Node};

use super::pictures::{self, Tally};
use crate::ImageError;

pub(super) const MAX_XML_NODES: u32 = 200_000;
const SVG_NAMESPACE: &str = "http://www.w3.org/2000/svg";

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum SvgIgnored {
    Script,
    Animation,
    ForeignObject,
}

impl SvgIgnored {
    pub fn label(self) -> &'static str {
        match self {
            SvgIgnored::Script => "scripts and event handlers",
            SvgIgnored::Animation => "animation",
            SvgIgnored::ForeignObject => "foreignObject content",
        }
    }
}

fn refuse(source: &str, reason: impl Into<String>) -> ImageError {
    ImageError::UnsupportedSvg {
        path: source.to_string(),
        reason: reason.into(),
    }
}

pub(super) fn check(document: &Document, source: &str) -> Result<Vec<SvgIgnored>, ImageError> {
    let root = document.root_element();
    if root.tag_name().namespace() != Some(SVG_NAMESPACE) || root.tag_name().name() != "svg" {
        return Err(super::invalid(source, "its root element is not <svg>"));
    }
    check_size(root, source)?;
    let mut ignored = Vec::new();
    let mut tally = Tally::default();
    let used = pictures::used_ids(document.descendants());
    for element in document.descendants().filter(Node::is_element) {
        if element.tag_name().namespace() != Some(SVG_NAMESPACE) {
            continue;
        }
        check_element(element, source, &mut ignored, &mut tally, &used)?;
    }
    ignored.sort();
    ignored.dedup();
    Ok(ignored)
}

fn check_size(root: Node, source: &str) -> Result<(), ImageError> {
    let absolute = |name: &str| {
        root.attribute(name)
            .is_some_and(|value| !value.trim().ends_with('%'))
    };
    let view_box = root.attribute("viewBox").is_some_and(|value| {
        let numbers: Vec<f64> = value
            .split(|c: char| c.is_whitespace() || c == ',')
            .filter(|part| !part.is_empty())
            .filter_map(|part| part.parse().ok())
            .collect();
        numbers.len() == 4 && numbers[2] > 0.0 && numbers[3] > 0.0
    });
    if view_box || (absolute("width") && absolute("height")) {
        return Ok(());
    }
    Err(refuse(
        source,
        "it declares neither a viewBox nor an absolute width and height, so it has no size to render at",
    ))
}

fn check_element(
    element: Node,
    source: &str,
    ignored: &mut Vec<SvgIgnored>,
    tally: &mut Tally,
    used: &HashSet<&str>,
) -> Result<(), ImageError> {
    match element.tag_name().name() {
        "text" | "tspan" | "textPath" | "tref" => {
            return Err(refuse(
                source,
                "it contains text, and SVG text is not supported; convert the text to outlines or paths in the drawing program first",
            ))
        }
        "feImage" => {
            return Err(refuse(
                source,
                "it embeds or links a picture, which Iqleb does not render",
            ))
        }
        "script" => ignored.push(SvgIgnored::Script),
        "animate" | "animateColor" | "animateMotion" | "animateTransform" | "set" | "discard" => {
            ignored.push(SvgIgnored::Animation)
        }
        "foreignObject" => ignored.push(SvgIgnored::ForeignObject),
        "style" => {
            let sheet: String = element.children().filter_map(|child| child.text()).collect();
            if sheet.contains("@import") {
                return Err(refuse(source, "its stylesheet uses @import"));
            }
            check_urls(&sheet, source)?;
        }
        _ => {}
    }
    for attribute in element.attributes() {
        let name = attribute.name();
        let value = attribute.value();
        if name == "href" && element.tag_name().name() == "image" {
            pictures::check_href(element, value, source, tally, used)?;
        } else if name == "href"
            && element.tag_name().name() != "a"
            && !value.trim().starts_with('#')
        {
            return Err(refuse(source, "it references a resource outside the file"));
        }
        if name.len() > 2 && name.starts_with("on") && attribute.namespace().is_none() {
            ignored.push(SvgIgnored::Script);
        }
        check_urls(value, source)?;
    }
    Ok(())
}

fn check_urls(value: &str, source: &str) -> Result<(), ImageError> {
    let mut rest = value;
    while let Some(start) = rest.find("url(") {
        rest = &rest[start + 4..];
        let target = rest.trim_start_matches(|c: char| c.is_whitespace() || c == '\'' || c == '"');
        if !target.starts_with('#') {
            return Err(refuse(source, "it references a resource outside the file"));
        }
    }
    Ok(())
}
