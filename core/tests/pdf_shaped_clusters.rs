use crate::common::options::options_for;
use std::fs;
use std::path::{Path, PathBuf};

use iqleb_core::{convert, OutputFormat};
use tempfile::TempDir;

use super::pdf_to_docx_support::{document_xml_of_docx, pdf_from_objects, stream};

struct Glyph {
    code: u16,
    advance: u32,
    text: Option<&'static str>,
}

const fn glyph(code: u16, advance: u32, text: Option<&'static str>) -> Glyph {
    Glyph {
        code,
        advance,
        text,
    }
}

fn shaped_pdf(glyphs: &[Glyph], per_glyph_runs: bool) -> Vec<u8> {
    let entries = glyphs
        .iter()
        .filter_map(|glyph| {
            let text = glyph.text?;
            let units = text
                .encode_utf16()
                .map(|unit| format!("{unit:04X}"))
                .collect::<String>();
            Some(format!("<{:04X}> <{units}>\n", glyph.code))
        })
        .collect::<String>();
    let count = entries.lines().count();
    let map = stream(&format!(
        "/CIDInit /ProcSet findresource begin\n12 dict begin\nbegincmap\n1 begincodespacerange\n<0000> <FFFF>\nendcodespacerange\n{count} beginbfchar\n{entries}endbfchar\nendcmap\nend\nend"
    ));
    let widths = glyphs
        .iter()
        .map(|glyph| format!("{} [{}]", glyph.code, glyph.advance))
        .collect::<Vec<_>>()
        .join(" ");
    let mut content = String::from("BT /F1 12 Tf\n");
    let mut x = 72.0;
    if per_glyph_runs {
        for glyph in glyphs {
            content.push_str(&format!("1 0 0 1 {x:.3} 700 Tm <{:04X}> Tj\n", glyph.code));
            x += f64::from(glyph.advance) * 12.0 / 1000.0;
        }
    } else {
        let codes = glyphs
            .iter()
            .map(|glyph| format!("{:04X}", glyph.code))
            .collect::<String>();
        content.push_str(&format!("1 0 0 1 72 700 Tm <{codes}> Tj\n"));
    }
    content.push_str("ET");
    let objects = [
        "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 5 0 R >> >> /Contents 4 0 R >>".to_owned(),
        stream(&content),
        "<< /Type /Font /Subtype /Type0 /BaseFont /MPDFAA+Shaped /Encoding /Identity-H /DescendantFonts [7 0 R] /ToUnicode 6 0 R >>".to_owned(),
        map,
        format!("<< /Type /Font /Subtype /CIDFontType2 /BaseFont /MPDFAA+Shaped /CIDSystemInfo << /Registry (Adobe) /Ordering (Identity) /Supplement 0 >> /DW 600 /W [{widths}] >>"),
    ];
    pdf_from_objects("1.4", &objects)
}

fn run(
    directory: &TempDir,
    name: &str,
    to: OutputFormat,
    extension: &str,
    data: &[u8],
) -> Result<String, String> {
    let source: PathBuf = directory.path().join(format!("{name}.pdf"));
    fs::write(&source, data).unwrap();
    let destination: &Path = &directory.path().join(format!("{name}.{extension}"));
    let options = options_for(to);
    convert(&source, destination, &options, |_| {}).map_err(|error| error.to_string())?;
    Ok(fs::read_to_string(destination).unwrap_or_else(|_| "<binary>".into()))
}

fn characters(text: &str) -> Vec<char> {
    let mut found: Vec<char> = text
        .chars()
        .filter(|character| !character.is_ascii() && !character.is_whitespace())
        .collect();
    found.sort_unstable();
    found
}

fn expected_characters(clusters: &[&str]) -> Vec<char> {
    characters(&clusters.concat())
}

fn hebrew_visual_line() -> Vec<Glyph> {
    vec![
        glyph(3, 600, Some("\u{5ea}")),
        glyph(4, 300, Some("\u{5d9}")),
        glyph(5, 600, Some("\u{5e9}\u{5c1}\u{5b4}")),
        glyph(6, 0, None),
        glyph(7, 0, None),
        glyph(8, 600, Some("\u{5d0}")),
        glyph(9, 600, Some("\u{5e8}\u{5b5}")),
        glyph(10, 0, None),
        glyph(11, 600, Some("\u{5d1}\u{5bc}\u{5b0}")),
        glyph(12, 0, None),
        glyph(13, 0, None),
    ]
}

fn hebrew_logical_line() -> Vec<Glyph> {
    vec![
        glyph(3, 600, Some("\u{5d1}\u{5bc}\u{5b0}")),
        glyph(4, 0, None),
        glyph(5, 0, None),
        glyph(6, 600, Some("\u{5e8}\u{5b5}")),
        glyph(7, 0, None),
    ]
}

fn devanagari_line() -> Vec<Glyph> {
    vec![
        glyph(3, 700, Some("\u{915}\u{94d}\u{937}")),
        glyph(4, 500, Some("\u{924}\u{94d}\u{930}\u{93f}")),
        glyph(5, 0, None),
        glyph(6, 500, Some("\u{92f}")),
    ]
}

fn devanagari_leading_matra_line() -> Vec<Glyph> {
    vec![
        glyph(3, 0, None),
        glyph(4, 700, Some("\u{915}\u{94d}\u{937}")),
        glyph(5, 500, Some("\u{92f}")),
    ]
}

fn converted_text(
    name: &str,
    glyphs: &[Glyph],
    per_glyph_runs: bool,
) -> [Result<String, String>; 2] {
    let directory = tempfile::tempdir().unwrap();
    let data = shaped_pdf(glyphs, per_glyph_runs);
    let markdown = run(&directory, name, OutputFormat::Markdown, "md", &data);
    let docx = run(&directory, name, OutputFormat::Docx, "docx", &data)
        .map(|_| document_xml_of_docx(&directory.path().join(format!("{name}.docx"))));
    [markdown, docx]
}

fn assert_converts(name: &str, glyphs: &[Glyph], per_glyph_runs: bool, clusters: &[&str]) {
    for result in converted_text(name, glyphs, per_glyph_runs) {
        let text = result.unwrap_or_else(|error| panic!("{name}: {error}"));
        assert_eq!(
            characters(&text),
            expected_characters(clusters),
            "{name}: {text}"
        );
    }
}

fn assert_refuses(name: &str, glyphs: &[Glyph], per_glyph_runs: bool, code: &str) {
    for result in converted_text(name, glyphs, per_glyph_runs) {
        let error = result.expect_err(name);
        assert!(error.contains(code), "{name}: {error}");
        assert!(
            error.contains("/ToUnicode map does not define"),
            "{name}: {error}"
        );
    }
}

const HEBREW: [&str; 6] = [
    "\u{5ea}",
    "\u{5d9}",
    "\u{5e9}\u{5c1}\u{5b4}",
    "\u{5d0}",
    "\u{5e8}\u{5b5}",
    "\u{5d1}\u{5bc}\u{5b0}",
];

#[test]
fn a_hebrew_line_with_points_drawn_one_glyph_per_tm_run_converts_to_docx_and_markdown() {
    assert_converts("hebrew_runs", &hebrew_visual_line(), true, &HEBREW);
}

#[test]
fn a_hebrew_line_with_points_drawn_as_one_string_converts_to_docx_and_markdown() {
    assert_converts("hebrew_string", &hebrew_visual_line(), false, &HEBREW);
}

#[test]
fn a_devanagari_line_whose_conjunct_glyph_carries_the_cluster_text_converts() {
    let clusters = [
        "\u{915}\u{94d}\u{937}",
        "\u{924}\u{94d}\u{930}\u{93f}",
        "\u{92f}",
    ];
    assert_converts("devanagari_runs", &devanagari_line(), true, &clusters);
    assert_converts("devanagari_string", &devanagari_line(), false, &clusters);
}

#[test]
fn a_line_that_opens_with_a_mapped_glyph_and_two_unmapped_ones_still_refuses() {
    assert_refuses(
        "hebrew_logical_runs",
        &hebrew_logical_line(),
        true,
        "0x0005",
    );
    assert_refuses(
        "hebrew_logical_string",
        &hebrew_logical_line(),
        false,
        "0x0005",
    );
}

#[test]
fn a_devanagari_line_that_opens_with_a_glyph_without_an_entry_still_refuses() {
    assert_refuses(
        "devanagari_leading",
        &devanagari_leading_matra_line(),
        true,
        "0x0003",
    );
    assert_refuses(
        "devanagari_leading_string",
        &devanagari_leading_matra_line(),
        false,
        "0x0003",
    );
}
