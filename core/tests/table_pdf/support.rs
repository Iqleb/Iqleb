use crate::common::options::options_for;
pub(crate) use crate::common::options::pdf_options;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

use iqleb_core::{ConvertReport, OutputFormat};

use crate::image_pdf::support::pdf_reader::{find, reference, rfind, Parsed};

pub(crate) fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("text-layout")
        .join(name)
}

pub(crate) fn to_pdf(input: &Path, dir: &Path) -> (PathBuf, ConvertReport) {
    let output = dir.join(format!(
        "{}.pdf",
        input.file_name().unwrap().to_string_lossy()
    ));
    let report = iqleb_core::convert(input, &output, &pdf_options(), |_| {}).unwrap();
    (output, report)
}

pub(crate) fn export_cells(input: &Path, dir: &Path) -> Vec<Vec<String>> {
    let output = dir.join(format!(
        "{}.export.csv",
        input.file_name().unwrap().to_string_lossy()
    ));
    let csv_source = input
        .extension()
        .is_some_and(|extension| extension == "csv");
    let (to, delimiter) = if csv_source {
        (OutputFormat::Tsv, b'\t')
    } else {
        (OutputFormat::Csv, b',')
    };
    let options = options_for(to);
    iqleb_core::convert(input, &output, &options, |_| {}).unwrap();
    delimited_cells(&output, delimiter)
}

fn delimited_cells(path: &Path, delimiter: u8) -> Vec<Vec<String>> {
    csv::ReaderBuilder::new()
        .has_headers(false)
        .delimiter(delimiter)
        .from_path(path)
        .unwrap()
        .records()
        .map(|record| record.unwrap().iter().map(str::to_string).collect())
        .collect()
}

pub(crate) fn words(cells: &[Vec<String>], header_copies: usize) -> Vec<String> {
    let mut words: Vec<String> = cells
        .iter()
        .enumerate()
        .flat_map(|(row, cells)| {
            let copies = if row == 0 { header_copies } else { 1 };
            std::iter::repeat_n(cells, copies)
        })
        .flatten()
        .flat_map(|cell| cell.split_whitespace().map(str::to_string))
        .collect();
    words.sort();
    words
}

pub(crate) fn extracted_words(pages: &[Vec<String>]) -> Vec<String> {
    let mut words: Vec<String> = pages
        .iter()
        .flatten()
        .flat_map(|line| line.split_whitespace().map(str::to_string))
        .collect();
    words.sort();
    words
}

pub(crate) struct Extracted {
    pub(crate) pages: Vec<Vec<String>>,
    pub(crate) starts: Vec<Vec<f32>>,
    pub(crate) media: Vec<String>,
}

fn page_ids(pdf: &Parsed) -> Vec<usize> {
    let trailer = String::from_utf8_lossy(&pdf.bytes[rfind(&pdf.bytes, b"trailer\n").unwrap()..])
        .into_owned();
    let catalog = pdf.dictionary(reference(&trailer, "/Root"));
    let tree = pdf.dictionary(reference(&catalog, "/Pages"));
    let kids_at = tree.find("/Kids [").unwrap() + 7;
    tree[kids_at..kids_at + tree[kids_at..].find(']').unwrap()]
        .split(" 0 R")
        .filter_map(|id| id.trim().parse().ok())
        .collect()
}

pub(crate) fn shaded_pages(path: &Path) -> Vec<bool> {
    let pdf = Parsed::read(path);
    page_ids(&pdf)
        .into_iter()
        .map(|kid| {
            let page = pdf.dictionary(kid);
            let content = String::from_utf8(pdf.stream(reference(&page, "/Contents"))).unwrap();
            content.contains("0.92 g")
        })
        .collect()
}

pub(crate) fn extract(path: &Path) -> Extracted {
    let pdf = Parsed::read(path);
    let mut pages = Vec::new();
    let mut starts = Vec::new();
    let mut media = Vec::new();
    for kid in page_ids(&pdf) {
        let page = pdf.dictionary(kid);
        let media_at = page.find("/MediaBox [").unwrap() + 11;
        media.push(page[media_at..media_at + page[media_at..].find(']').unwrap()].to_string());
        let fonts = fonts(&pdf, &pdf.dictionary(reference(&page, "/Resources")));
        let content = String::from_utf8(pdf.stream(reference(&page, "/Contents"))).unwrap();
        let (text, xs) = lines(&content, &fonts);
        pages.push(text);
        starts.push(xs);
    }
    Extracted {
        pages,
        starts,
        media,
    }
}

fn fonts(pdf: &Parsed, resources: &str) -> HashMap<String, HashMap<u16, String>> {
    let at = resources.find("/Font <<").unwrap() + 8;
    let entries = &resources[at..at + resources[at..].find(">>").unwrap()];
    let words: Vec<&str> = entries.split_whitespace().collect();
    words
        .chunks(4)
        .map(|entry| {
            let font = pdf.dictionary(entry[1].parse().unwrap());
            let cmap = String::from_utf8(pdf.stream(reference(&font, "/ToUnicode"))).unwrap();
            (entry[0].to_string(), to_unicode(&cmap))
        })
        .collect()
}

fn to_unicode(cmap: &str) -> HashMap<u16, String> {
    let mut map = HashMap::new();
    let mut inside = false;
    for line in cmap.lines() {
        if line.ends_with("beginbfchar") {
            inside = true;
        } else if line == "endbfchar" {
            inside = false;
        } else if inside {
            let (code, text) = line.split_once(' ').unwrap();
            let units: Vec<u16> = hex(text.trim_matches(['<', '>']))
                .chunks(2)
                .map(|pair| u16::from_be_bytes([pair[0], pair[1]]))
                .collect();
            let code = u16::from_str_radix(code.trim_matches(['<', '>']), 16).unwrap();
            map.insert(code, String::from_utf16(&units).unwrap());
        }
    }
    map
}

fn hex(text: &str) -> Vec<u8> {
    (0..text.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(&text[at..at + 2], 16).unwrap())
        .collect()
}

fn lines(content: &str, fonts: &HashMap<String, HashMap<u16, String>>) -> (Vec<String>, Vec<f32>) {
    let mut lines = Vec::new();
    let mut starts = Vec::new();
    let mut start = None;
    let mut line = String::new();
    let mut reversed: Option<Vec<String>> = None;
    let mut font = "";
    for op in content.lines() {
        if op == "BT" {
            line.clear();
            start = None;
        } else if op == "ET" {
            lines.push(std::mem::take(&mut line));
            starts.push(start.unwrap_or(0.0));
        } else if op == "/ReversedChars BMC" {
            reversed = Some(Vec::new());
        } else if op == "EMC" {
            let run = reversed.take().unwrap();
            line.extend(run.into_iter().rev());
        } else if op.ends_with(" Tf") {
            font = op.split(' ').next().unwrap();
        } else if op.ends_with(" Tj") {
            start.get_or_insert_with(|| op.split(' ').nth(4).unwrap().parse().unwrap());
            let at = find(op.as_bytes(), b"<").unwrap() + 1;
            let code = u16::from_str_radix(&op[at..at + 4], 16).unwrap();
            let text = fonts[font][&code].clone();
            match &mut reversed {
                Some(run) => run.push(text),
                None => line.push_str(&text),
            }
        }
    }
    (lines, starts)
}
