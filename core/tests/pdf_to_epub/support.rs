use crate::common::options::options_for;
use std::fs;
use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};

use iqleb_core::{convert, ConvertReport, IqlebError, OutputFormat};
use tempfile::TempDir;
use zip::ZipArchive;

pub(super) use crate::pdf_to_docx_support::{image_page, text_page, write_pdf, write_pdf_with};

pub(super) struct Package {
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

    pub fn text(&mut self, name: &str) -> String {
        let mut bytes = Vec::new();
        self.archive
            .by_name(name)
            .unwrap_or_else(|_| panic!("missing {name}: {:?}", self.names))
            .read_to_end(&mut bytes)
            .unwrap();
        String::from_utf8(bytes).expect("UTF-8 part")
    }

    pub fn chapters(&self) -> Vec<String> {
        self.names
            .iter()
            .filter(|name| name.starts_with("OEBPS/chapter-"))
            .cloned()
            .collect()
    }

    pub fn body_text(&mut self) -> String {
        let chapters = self.chapters();
        chapters
            .iter()
            .map(|name| self.text(name))
            .collect::<Vec<_>>()
            .join("\n")
    }
}

pub(super) fn convert_to_epub(
    source: &Path,
    directory: &TempDir,
) -> Result<(ConvertReport, Package, PathBuf), IqlebError> {
    let destination = directory.path().join("converted.epub");
    let options = options_for(OutputFormat::Epub);
    let report = convert(source, &destination, &options, |_| {})?;
    let package = Package::open(fs::read(&destination).expect("read EPUB output"));
    Ok((report, package, destination))
}
