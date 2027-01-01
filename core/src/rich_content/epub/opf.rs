use std::collections::BTreeMap;

use quick_xml::events::{BytesStart, Event};
use quick_xml::reader::Reader;

use crate::document_security::{SafetyCode, SafetyError, WorkControl};

use super::path::{directory_of, resolve, Target};
use super::xml::{attributes, local_name, reference_text, xml_error};

pub(super) struct ManifestItem {
    pub(super) href: Option<String>,
    pub(super) media_type: String,
}

pub(super) struct SpineEntry {
    pub(super) idref: String,
    pub(super) fixed_layout: bool,
}

#[derive(Default)]
pub(super) struct Opf {
    pub(super) version: String,
    pub(super) titles: Vec<String>,
    pub(super) creators: Vec<String>,
    pub(super) languages: Vec<String>,
    pub(super) items: BTreeMap<String, ManifestItem>,
    pub(super) spine: Vec<SpineEntry>,
    pub(super) navigation_id: Option<String>,
    pub(super) right_to_left: bool,
    pub(super) fixed_layout: bool,
    pub(super) remote_items: usize,
}

struct Scan {
    opf: Opf,
    directory: String,
    meta_property: Option<String>,
    saw_package: bool,
}

pub(super) fn parse(
    package: &str,
    bytes: &[u8],
    control: &WorkControl,
) -> Result<Opf, SafetyError> {
    let mut scan = Scan {
        opf: Opf::default(),
        directory: directory_of(package).to_owned(),
        meta_property: None,
        saw_package: false,
    };
    let mut reader = Reader::from_reader(bytes);
    let mut buffer = Vec::new();
    let mut path: Vec<String> = Vec::new();
    let mut text = String::new();
    loop {
        control.checkpoint()?;
        match reader.read_event_into(&mut buffer).map_err(xml_error)? {
            Event::Start(element) => {
                text.clear();
                scan.open(&element, path.is_empty())?;
                path.push(local_name(element.name().as_ref()).to_owned());
            }
            Event::Empty(element) => scan.open(&element, path.is_empty())?,
            Event::Text(content) => text.push_str(&content),
            Event::GeneralRef(reference) => {
                if let Some(value) = reference_text(&reference) {
                    text.push_str(&value);
                }
            }
            Event::End(_) => {
                let name = path.pop().unwrap_or_default();
                let in_metadata = path.iter().any(|segment| segment == "metadata");
                scan.close(&name, in_metadata, text.trim());
                text.clear();
            }
            Event::Eof => break,
            _ => {}
        }
        buffer.clear();
    }
    if !scan.saw_package {
        return Err(SafetyError::target(
            SafetyCode::Malformed,
            "epub-package",
            package,
            "the OPF package document has no package element",
        ));
    }
    Ok(scan.opf)
}

impl Scan {
    fn open(&mut self, element: &BytesStart<'_>, at_root: bool) -> Result<(), SafetyError> {
        let name = local_name(element.name().as_ref()).to_owned();
        let values = attributes(element)?;
        match name.as_str() {
            "package" if at_root => {
                self.saw_package = true;
                self.opf.version = values.get("version").cloned().unwrap_or_default();
            }
            "item" => {
                if let (Some(id), Some(href)) = (values.get("id"), values.get("href")) {
                    let media_type = values.get("media-type").cloned().unwrap_or_default();
                    let href = match resolve(&self.directory, href)? {
                        Target::Part(_) => Some(href.clone()),
                        Target::External => {
                            self.opf.remote_items += 1;
                            None
                        }
                        Target::SameDocument => None,
                    };
                    self.opf
                        .items
                        .insert(id.clone(), ManifestItem { href, media_type });
                }
            }
            "spine" => {
                self.opf.navigation_id = values.get("toc").cloned();
                self.opf.right_to_left = values
                    .get("page-progression-direction")
                    .is_some_and(|value| value == "rtl");
            }
            "itemref" => {
                if let Some(idref) = values.get("idref") {
                    let fixed_layout = values.get("properties").is_some_and(|value| {
                        value
                            .split_whitespace()
                            .any(|property| property == "rendition:layout-pre-paginated")
                    });
                    self.opf.spine.push(SpineEntry {
                        idref: idref.clone(),
                        fixed_layout,
                    });
                }
            }
            "meta" => {
                if values
                    .get("name")
                    .is_some_and(|name| name == "fixed-layout")
                    && values.get("content").is_some_and(|value| value == "true")
                {
                    self.opf.fixed_layout = true;
                }
                self.meta_property = values.get("property").cloned();
            }
            _ => {}
        }
        Ok(())
    }

    fn close(&mut self, name: &str, in_metadata: bool, value: &str) {
        if !in_metadata || value.is_empty() {
            return;
        }
        match name {
            "title" => self.opf.titles.push(value.to_owned()),
            "creator" => self.opf.creators.push(value.to_owned()),
            "language" => self.opf.languages.push(value.to_owned()),
            "meta"
                if self.meta_property.as_deref() == Some("rendition:layout")
                    && value == "pre-paginated" =>
            {
                self.opf.fixed_layout = true;
            }
            _ => {}
        }
    }
}
