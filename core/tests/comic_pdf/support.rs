pub(crate) use crate::common::options::pdf_options;
use std::io::Write;
use std::path::{Path, PathBuf};

use iqleb_core::{ConvertReport, IqlebError};
use zip::write::SimpleFileOptions;
use zip::CompressionMethod;

pub(crate) use crate::image_pdf::support::images::{encoded, gradient, leftovers};
pub(crate) use crate::image_pdf::support::pdf_reader::Parsed;

pub(crate) fn cbz(path: &Path, entries: &[(&str, &[u8])]) {
    let mut zip = zip::ZipWriter::new(std::fs::File::create(path).unwrap());
    for (name, body) in entries {
        let method = if name.ends_with(".xml") {
            CompressionMethod::Deflated
        } else {
            CompressionMethod::Stored
        };
        zip.start_file(
            *name,
            SimpleFileOptions::default().compression_method(method),
        )
        .unwrap();
        zip.write_all(body).unwrap();
    }
    zip.finish().unwrap();
}

pub(crate) fn convert(input: &Path, output: &Path) -> Result<ConvertReport, IqlebError> {
    iqleb_core::convert(input, output, &pdf_options(), |_| {})
}

pub(crate) fn png(width: u32, height: u32) -> Vec<u8> {
    encoded(&gradient(width, height), image::ImageFormat::Png)
}

pub(crate) fn jpeg(width: u32, height: u32) -> Vec<u8> {
    encoded(&gradient(width, height), image::ImageFormat::Jpeg)
}

pub(crate) fn page_sizes(pdf: &Parsed) -> Vec<(u32, u32)> {
    pdf.pages()
        .iter()
        .map(|page| {
            let dictionary = pdf.dictionary(page.image);
            let value = |key: &str| {
                let at = dictionary.find(key).unwrap() + key.len();
                dictionary[at..]
                    .split_whitespace()
                    .next()
                    .unwrap()
                    .parse()
                    .unwrap()
            };
            (value("/Width "), value("/Height "))
        })
        .collect()
}

pub(crate) fn work(dir: &Path, name: &str) -> PathBuf {
    dir.join(name)
}

pub(crate) fn shown(error: &IqlebError, book: &Path) -> String {
    let message = error.to_string();
    assert!(!message.contains(".iqleb-comic-"), "{message}");
    assert!(!message.contains("page-0000"), "{message}");
    message.replace(&book.display().to_string(), "book.cbz")
}

pub(crate) fn refusal(entries: &[(&str, &[u8])]) -> (IqlebError, String) {
    let dir = tempfile::tempdir().unwrap();
    let input = work(dir.path(), "book.cbz");
    cbz(&input, entries);
    let output = work(dir.path(), "book.pdf");
    let error = convert(&input, &output).unwrap_err();
    assert!(!output.exists());
    let message = shown(&error, &input);
    (error, message)
}
