use quick_xml::events::attributes::{Attribute, Attributes};
use quick_xml::events::BytesStart;
use std::collections::HashSet;

pub(crate) fn unchecked_attributes<'a>(tag: &'a BytesStart<'_>) -> Attributes<'a> {
    let mut attributes = tag.attributes();
    attributes.with_checks(false);
    attributes
}

pub(crate) fn first_attributes<'a>(tag: &'a BytesStart<'_>) -> impl Iterator<Item = Attribute<'a>> {
    let mut seen = HashSet::new();
    unchecked_attributes(tag)
        .flatten()
        .filter(move |attribute| seen.insert(attribute.key.into_inner()))
}
