use std::fs::File;
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};

use quick_xml::escape::resolve_predefined_entity;
use quick_xml::events::{BytesRef, BytesStart, Event};
use quick_xml::{Reader, XmlVersion};

use super::{refused, STAGE};
use crate::read::guard::{Budget, Charge};
use crate::IqlebError;

pub(crate) const MAX_DEPTH: usize = 128;
pub(crate) const MAX_ELEMENTS: u64 = 20_000_000;
pub(crate) const MAX_ATTRIBUTES: usize = 256;
pub(crate) const MAX_NAME_BYTES: usize = 256;
pub(super) const MAX_VALUE_BYTES: usize = 16 * 1024 * 1024;

const EVENT_COPIES: u64 = 3;

struct Metered {
    input: BufReader<File>,
    event: u64,
    charged: u64,
    charge: Charge,
    refusal: Option<IqlebError>,
}

impl Read for Metered {
    fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
        self.input.read(buffer)
    }
}

impl BufRead for Metered {
    fn fill_buf(&mut self) -> std::io::Result<&[u8]> {
        let needed = EVENT_COPIES * self.event;
        if needed > self.charged {
            if let Err(refusal) = self.charge.extend(STAGE, needed - self.charged) {
                self.refusal = Some(refusal);
                return Err(std::io::ErrorKind::OutOfMemory.into());
            }
            self.charged = needed;
        }
        self.input.fill_buf()
    }

    fn consume(&mut self, bytes: usize) {
        self.event += bytes as u64;
        self.input.consume(bytes);
    }
}

pub(super) enum Item {
    Start {
        name: String,
        attributes: Vec<(String, String)>,
    },
    End,
    Text(String),
}

pub(super) struct Events {
    reader: Reader<Metered>,
    buffer: Vec<u8>,
    state: State,
}

struct State {
    path: PathBuf,
    depth: usize,
    elements: u64,
    pending_end: bool,
    started: bool,
}

impl Events {
    pub(super) fn open(path: &Path, budget: &Budget) -> Result<Self, IqlebError> {
        let file = File::open(path).map_err(|error| IqlebError::io(path, error))?;
        let mut input = BufReader::new(file);
        let head = input
            .fill_buf()
            .map_err(|error| IqlebError::io(path, error))?;
        if head.starts_with(&[0xFF, 0xFE]) || head.starts_with(&[0xFE, 0xFF]) {
            return Err(refused(path, "the XML is UTF-16; only UTF-8 is read"));
        }
        let mut reader = Reader::from_reader(Metered {
            input,
            event: 0,
            charged: 0,
            charge: budget.reserve(STAGE, 0)?,
            refusal: None,
        });
        reader.config_mut().check_end_names = true;
        reader.config_mut().expand_empty_elements = false;
        Ok(Self {
            reader,
            buffer: Vec::new(),
            state: State {
                path: path.to_path_buf(),
                depth: 0,
                elements: 0,
                pending_end: false,
                started: false,
            },
        })
    }

    pub(super) fn refuse(&self, detail: impl std::fmt::Display) -> IqlebError {
        self.state.refuse(self.reader.buffer_position(), detail)
    }

    pub(super) fn next(&mut self) -> Result<Option<Item>, IqlebError> {
        if self.state.pending_end {
            self.state.pending_end = false;
            self.state.depth -= 1;
            return Ok(Some(Item::End));
        }
        loop {
            self.buffer.clear();
            self.reader.get_mut().event = 0;
            let event = match self.reader.read_event_into(&mut self.buffer) {
                Ok(event) => event,
                Err(error) => {
                    let refusal = self.reader.get_mut().refusal.take();
                    return Err(
                        refusal.unwrap_or_else(|| IqlebError::read(&self.state.path, error))
                    );
                }
            };
            let position = self.reader.buffer_position();
            match event {
                Event::Eof => {
                    return if self.state.started && self.state.depth == 0 {
                        Ok(None)
                    } else {
                        Err(refused(
                            &self.state.path,
                            "the XML document has no root element",
                        ))
                    };
                }
                Event::DocType(_) => {
                    return Err(self.state.refuse(
                        position,
                        "it declares a DOCTYPE; DTDs and entity declarations are refused, so no entity is expanded and nothing is fetched",
                    ));
                }
                Event::Decl(declaration) => {
                    let encoding = declaration
                        .encoding()
                        .transpose()
                        .map_err(|error| IqlebError::read(&self.state.path, error))?;
                    if let Some(encoding) = encoding {
                        let encoding = encoding.into_owned();
                        if !encoding.eq_ignore_ascii_case("utf-8")
                            && !encoding.eq_ignore_ascii_case("utf8")
                        {
                            return Err(self.state.refuse(
                                position,
                                format!(
                                    "it declares the encoding '{encoding}'; only UTF-8 XML is read"
                                ),
                            ));
                        }
                    }
                }
                Event::Start(tag) => {
                    return self.state.start(position, &tag).map(Some);
                }
                Event::Empty(tag) => {
                    let item = self.state.start(position, &tag)?;
                    self.state.pending_end = true;
                    return Ok(Some(item));
                }
                Event::End(_) => {
                    self.state.depth -= 1;
                    return Ok(Some(Item::End));
                }
                Event::Text(text) => {
                    let text = text.xml10_content().into_owned();
                    if self.state.depth == 0 {
                        if text.trim().is_empty() {
                            continue;
                        }
                        return Err(self.state.refuse(position, "text outside the root element"));
                    }
                    return Ok(Some(Item::Text(text)));
                }
                Event::CData(data) => {
                    let text = data.xml10_content().into_owned();
                    if self.state.depth > 0 {
                        return Ok(Some(Item::Text(text)));
                    }
                }
                Event::GeneralRef(reference) => {
                    let text = self.state.resolve(position, &reference)?.to_string();
                    if self.state.depth > 0 {
                        return Ok(Some(Item::Text(text)));
                    }
                }
                Event::Comment(_) | Event::PI(_) => {}
            }
        }
    }
}

impl State {
    fn refuse(&self, position: u64, detail: impl std::fmt::Display) -> IqlebError {
        refused(&self.path, format!("{detail} (near byte {position})"))
    }

    fn resolve(&self, position: u64, reference: &BytesRef<'_>) -> Result<char, IqlebError> {
        if reference.is_char_ref() {
            return reference
                .resolve_char_ref()
                .map_err(|error| IqlebError::read(&self.path, error))?
                .ok_or_else(|| self.refuse(position, "a character reference is not terminated"));
        }
        let name: &str = reference;
        resolve_predefined_entity(name)
            .and_then(|text| text.chars().next())
            .ok_or_else(|| {
                self.refuse(position, format!(
                    "the entity '&{name};' is not one of the five predefined entities; custom entities are refused"
                ))
            })
    }

    fn start(&mut self, position: u64, tag: &BytesStart<'_>) -> Result<Item, IqlebError> {
        self.started = true;
        self.depth += 1;
        self.elements += 1;
        if self.depth > MAX_DEPTH {
            return Err(self.refuse(
                position,
                format!("elements are nested deeper than the limit of {MAX_DEPTH}"),
            ));
        }
        if self.elements > MAX_ELEMENTS {
            return Err(self.refuse(
                position,
                format!("it has more than the limit of {MAX_ELEMENTS} elements"),
            ));
        }
        let name = tag.name().into_inner().to_owned();
        if name.len() > MAX_NAME_BYTES {
            return Err(self.refuse(
                position,
                format!("an element name is longer than the limit of {MAX_NAME_BYTES} bytes"),
            ));
        }
        let mut attributes = Vec::new();
        let mut attribute_iter = tag.attributes();
        attribute_iter.with_checks(true);
        for attribute in attribute_iter {
            let attribute = attribute.map_err(|error| IqlebError::read(&self.path, error))?;
            if attributes.len() >= MAX_ATTRIBUTES {
                return Err(self.refuse(
                    position,
                    format!("an element has more than the limit of {MAX_ATTRIBUTES} attributes"),
                ));
            }
            let key = attribute.key.into_inner().to_owned();
            if key.len() > MAX_NAME_BYTES {
                return Err(self.refuse(
                    position,
                    format!("an attribute name is longer than the limit of {MAX_NAME_BYTES} bytes"),
                ));
            }
            let value = attribute
                .normalized_value(XmlVersion::Implicit1_0)
                .map_err(|error| IqlebError::read(&self.path, error))?
                .into_owned();
            if value.len() > MAX_VALUE_BYTES {
                return Err(self.refuse(
                    position,
                    format!(
                        "an attribute value is longer than the limit of {MAX_VALUE_BYTES} bytes"
                    ),
                ));
            }
            attributes.push((key, value));
        }
        Ok(Item::Start { name, attributes })
    }
}
