pub(super) use crate::common::rich::{
    blocks, document_of as document, paragraph_texts as texts, paragraphs, text,
    text_paragraph as paragraph, PNG,
};
use std::collections::BTreeMap;
use std::io::{Cursor, Read};

use iqleb_core::rich_content::{
    read_odt, write_odt, Document, DocumentBlock, EmbeddedMedia, HeadingLevel, Image, Link,
    MediaId, Paragraph, ParagraphStyle, Run, TextStyle,
};
use tempfile::TempDir;
use zip::ZipArchive;

pub(super) fn run(text: &str) -> Run {
    Run {
        text: text.to_owned(),
        ..Run::default()
    }
}

pub(super) fn styled(text: &str, style: TextStyle) -> Run {
    Run {
        text: text.to_owned(),
        style,
        ..Run::default()
    }
}

pub(super) fn linked(text: &str, target: &str) -> Run {
    Run {
        text: text.to_owned(),
        link: Some(Link {
            target: target.to_owned(),
            title: None,
        }),
        ..Run::default()
    }
}

pub(super) fn heading(text: &str, level: HeadingLevel) -> Paragraph {
    Paragraph {
        style: ParagraphStyle {
            heading: Some(level),
            ..ParagraphStyle::default()
        },
        runs: vec![run(text)],
        list: None,
        continues_item: None,
    }
}

pub(super) fn block(text: &str) -> DocumentBlock {
    DocumentBlock::Paragraph(paragraph(text))
}

pub(super) fn image_document(media_type: &str, bytes: &[u8], image: Image) -> Document {
    let mut document = document(vec![DocumentBlock::Image(image.clone())]);
    document.media = BTreeMap::from([(
        image.media,
        EmbeddedMedia {
            media_type: media_type.to_owned(),
            bytes: bytes.to_vec(),
        },
    )]);
    document
}

pub(super) fn png_image(id: &str) -> Image {
    Image {
        media: MediaId(id.to_owned()),
        alt_text: None,
        description: None,
        size: None,
        flip_horizontal: false,
        flip_vertical: false,
        rotation_degrees: 0,
    }
}

pub(super) fn written(document: &Document) -> iqleb_core::rich_content::OdtWriteReport {
    write_odt(document, &|| false).expect("the document writes")
}

pub(super) fn reopen(bytes: &[u8]) -> Document {
    let directory = TempDir::new().expect("tempdir");
    let path = directory.path().join("output.odt");
    std::fs::write(&path, bytes).expect("write");
    read_odt(&path).expect("the written ODT reopens").document
}

pub(super) fn roundtrip(document: &Document) -> Document {
    reopen(&written(document).bytes)
}

pub(super) struct Package {
    pub(super) names: Vec<String>,
    archive: ZipArchive<Cursor<Vec<u8>>>,
}

impl Package {
    pub(super) fn open(bytes: &[u8]) -> Self {
        let mut archive = ZipArchive::new(Cursor::new(bytes.to_vec())).expect("a ZIP package");
        let names = (0..archive.len())
            .map(|index| {
                archive
                    .by_index(index)
                    .expect("entry")
                    .name()
                    .expect("name")
                    .into_owned()
            })
            .collect();
        Self { names, archive }
    }

    pub(super) fn read(&mut self, name: &str) -> Vec<u8> {
        let mut bytes = Vec::new();
        self.archive
            .by_name(name)
            .unwrap_or_else(|_| panic!("missing {name}: {:?}", self.names))
            .read_to_end(&mut bytes)
            .expect("read entry");
        bytes
    }

    pub(super) fn text(&mut self, name: &str) -> String {
        String::from_utf8(self.read(name)).expect("UTF-8 part")
    }

    pub(super) fn method(&mut self, name: &str) -> zip::CompressionMethod {
        self.archive.by_name(name).expect("entry").compression()
    }
}

impl Package {
    pub(super) fn odt_with_unsafe_link() -> Vec<u8> {
        use std::io::Write;
        let content = "<?xml version=\"1.0\" encoding=\"UTF-8\"?><office:document-content xmlns:office=\"urn:oasis:names:tc:opendocument:xmlns:office:1.0\" xmlns:text=\"urn:oasis:names:tc:opendocument:xmlns:text:1.0\" xmlns:xlink=\"http://www.w3.org/1999/xlink\"><office:body><office:text><text:p><text:a xlink:href=\"javascript:alert(1)\">bad</text:a> ok</text:p></office:text></office:body></office:document-content>";
        let mut writer = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        let stored = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Stored);
        writer.start_file("mimetype", stored).unwrap();
        writer
            .write_all(b"application/vnd.oasis.opendocument.text")
            .unwrap();
        writer
            .start_file("content.xml", zip::write::SimpleFileOptions::default())
            .unwrap();
        writer.write_all(content.as_bytes()).unwrap();
        writer.finish().unwrap().into_inner()
    }
}
