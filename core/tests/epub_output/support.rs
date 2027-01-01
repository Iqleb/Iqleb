pub use crate::common::rich::{document_of, text_paragraph, with_media};
use std::io::{Cursor, Read};

use iqleb_core::rich_content::{
    write_epub, Document, DocumentBlock, HeadingLevel, MediaId, Paragraph, ParagraphStyle,
    TextDirection,
};
use quick_xml::events::Event;
use quick_xml::Reader;
use zip::ZipArchive;

pub struct Package {
    pub bytes: Vec<u8>,
    pub names: Vec<String>,
    archive: ZipArchive<Cursor<Vec<u8>>>,
}

impl Package {
    pub fn open(bytes: Vec<u8>) -> Self {
        let mut archive = ZipArchive::new(Cursor::new(bytes.clone())).expect("a ZIP package");
        let names = (0..archive.len())
            .map(|index| {
                archive
                    .by_index(index)
                    .unwrap()
                    .name()
                    .unwrap()
                    .into_owned()
            })
            .collect();
        Self {
            bytes,
            names,
            archive,
        }
    }

    pub fn read(&mut self, name: &str) -> Vec<u8> {
        let mut bytes = Vec::new();
        self.archive
            .by_name(name)
            .unwrap_or_else(|_| panic!("missing {name}: {:?}", self.names))
            .read_to_end(&mut bytes)
            .unwrap();
        bytes
    }

    pub fn text(&mut self, name: &str) -> String {
        String::from_utf8(self.read(name)).expect("UTF-8 part")
    }

    pub fn chapters(&self) -> Vec<String> {
        self.names
            .iter()
            .filter(|name| name.starts_with("OEBPS/chapter-"))
            .cloned()
            .collect()
    }
}

pub fn heading(level: HeadingLevel, text: &str) -> DocumentBlock {
    DocumentBlock::Paragraph(Paragraph {
        style: ParagraphStyle {
            heading: Some(level),
            ..ParagraphStyle::default()
        },
        ..text_paragraph(text)
    })
}

pub fn paragraph(text: &str) -> DocumentBlock {
    DocumentBlock::Paragraph(text_paragraph(text))
}

pub fn right_to_left(text: &str) -> DocumentBlock {
    DocumentBlock::Paragraph(Paragraph {
        style: ParagraphStyle {
            direction: TextDirection::RightToLeft,
            ..ParagraphStyle::default()
        },
        ..text_paragraph(text)
    })
}

pub fn image_block(media: &MediaId, alt: &str) -> DocumentBlock {
    crate::common::rich::image_block(media, Some(alt))
}

pub fn build(document: &Document) -> Package {
    Package::open(build_bytes(document))
}

pub fn build_bytes(document: &Document) -> Vec<u8> {
    write_epub(document, "fallback", &|| false)
        .expect("the document serializes")
        .bytes
}

pub fn assert_well_formed_xml(name: &str, xml: &str) {
    let mut reader = Reader::from_str(xml);
    let mut depth = 0usize;
    loop {
        match reader.read_event() {
            Ok(Event::Eof) => break,
            Ok(Event::Start(_)) => depth += 1,
            Ok(Event::End(_)) => depth -= 1,
            Ok(_) => {}
            Err(error) => panic!("{name} is not well-formed XML: {error}\n{xml}"),
        }
    }
    assert_eq!(depth, 0, "{name} leaves elements open");
}

pub fn attribute_values(xml: &str, attribute: &str) -> Vec<String> {
    let marker = format!(" {attribute}=\"");
    xml.split(&marker)
        .skip(1)
        .map(|rest| rest.split('"').next().unwrap().to_owned())
        .collect()
}

pub const PNG: &[u8] = b"\x89PNG\r\n\x1a\n";
pub const JPEG: &[u8] = &[0xff, 0xd8, 0xff];

pub fn signed(signature: &[u8], len: usize) -> Vec<u8> {
    let mut bytes = signature.to_vec();
    bytes.resize(len, 0);
    bytes
}
