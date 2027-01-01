use std::fmt::Write as _;

use iqleb_core::{
    ConvertOptions, OutputFormat, PdfOptionError, PdfOrientation, PdfPageOptions, PdfPageSize,
};

use crate::common::write_file;

use super::support::{extract, fixture, shaded_pages};

const PORTRAIT_A4: &str = "0 0 595.2756 841.8898";
const LANDSCAPE_A4: &str = "0 0 841.8898 595.2756";
const PORTRAIT_LETTER: &str = "0 0 612 792";

fn tall_table(dir: &std::path::Path) -> std::path::PathBuf {
    let mut text = String::from("id,label\n");
    for row in 0..150 {
        let _ = writeln!(text, "{row},row {row}");
    }
    write_file(dir, "tall.csv", text)
}

fn print(input: &std::path::Path, page: PdfPageOptions) -> super::support::Extracted {
    let output = input.with_extension("pdf");
    let options = ConvertOptions {
        to: OutputFormat::Pdf,
        pdf: page,
        ..ConvertOptions::default()
    };
    iqleb_core::convert(input, &output, &options, |_| {}).unwrap();
    extract(&output)
}

#[test]
fn orientation_overrides_the_automatic_choice_in_both_directions() {
    let dir = tempfile::tempdir().unwrap();
    let narrow = write_file(dir.path(), "narrow.csv", "a,b\n1,2\n");
    let wide = fixture("wide-table.csv");
    let page = PdfPageOptions::default;
    for (input, orientation, media) in [
        (&narrow, PdfOrientation::Auto, PORTRAIT_A4),
        (&narrow, PdfOrientation::Portrait, PORTRAIT_A4),
        (&narrow, PdfOrientation::Landscape, LANDSCAPE_A4),
        (&wide, PdfOrientation::Auto, LANDSCAPE_A4),
        (&wide, PdfOrientation::Portrait, PORTRAIT_A4),
        (&wide, PdfOrientation::Landscape, LANDSCAPE_A4),
    ] {
        let scratch = dir.path().join(format!(
            "{orientation:?}-{}",
            input.file_name().unwrap().to_string_lossy()
        ));
        std::fs::copy(input, &scratch).unwrap();
        let extracted = print(&scratch, page().with_orientation(orientation));
        assert!(
            extracted.media.iter().all(|found| found == media),
            "{orientation:?} {media}"
        );
    }
}

#[test]
fn a_letter_page_honours_the_orientation_and_the_margin_keeps_its_room() {
    let dir = tempfile::tempdir().unwrap();
    let input = tall_table(dir.path());
    let letter = PdfPageOptions::new(PdfPageSize::Letter, 10).unwrap();
    let portrait = print(&input, letter);
    assert!(portrait.media.iter().all(|found| found == PORTRAIT_LETTER));
    let landscape = print(&input, letter.with_orientation(PdfOrientation::Landscape));
    assert!(landscape.media.iter().all(|found| found == "0 0 792 612"));
    assert!(landscape.pages.len() > portrait.pages.len());
}

#[test]
fn without_header_repetition_only_the_first_page_carries_the_header() {
    let dir = tempfile::tempdir().unwrap();
    let input = tall_table(dir.path());
    let repeated = print(&input, PdfPageOptions::default());
    let first_only = print(&input, PdfPageOptions::default().with_repeat_header(false));
    assert!(repeated.pages.len() >= 3);
    assert!(repeated
        .pages
        .iter()
        .all(|page| page[..2] == ["id", "label"]));
    assert_eq!(first_only.pages[0][..2], ["id", "label"]);
    for page in &first_only.pages[1..] {
        assert_ne!(page[..2], ["id", "label"]);
    }
    assert!(first_only.pages.len() <= repeated.pages.len());
    let rows = |extracted: &super::support::Extracted| -> Vec<String> {
        extracted
            .pages
            .iter()
            .flatten()
            .filter(|word| word.parse::<u32>().is_ok())
            .cloned()
            .collect()
    };
    assert_eq!(rows(&first_only), rows(&repeated));
}

#[test]
fn the_shaded_header_band_is_drawn_only_where_the_header_is_printed() {
    let dir = tempfile::tempdir().unwrap();
    let input = tall_table(dir.path());
    let output = input.with_extension("pdf");
    let shaded = |page: PdfPageOptions| {
        let options = ConvertOptions {
            to: OutputFormat::Pdf,
            pdf: page,
            ..ConvertOptions::default()
        };
        iqleb_core::convert(&input, &output, &options, |_| {}).unwrap();
        shaded_pages(&output)
    };
    assert!(shaded(PdfPageOptions::default())
        .iter()
        .all(|&shaded| shaded));
    let first_only = shaded(PdfPageOptions::default().with_repeat_header(false));
    assert!(first_only[0]);
    assert!(first_only[1..].iter().all(|&shaded| !shaded));
}

#[test]
fn an_unknown_orientation_and_an_oversized_margin_are_refused_with_their_values() {
    let error = "sideways".parse::<PdfOrientation>().unwrap_err();
    assert_eq!(
        error.to_string(),
        "PDF orientation must be one of: auto, portrait, landscape (got 'sideways')."
    );
    assert_eq!(
        "Landscape".parse::<PdfOrientation>(),
        Ok(PdfOrientation::Landscape)
    );
    assert_eq!(
        "b5".parse::<PdfPageSize>().unwrap_err().to_string(),
        "PDF page size must be one of: original, a4, letter (got 'b5')."
    );
    assert_eq!(
        PdfPageOptions::new(PdfPageSize::A4, 51).unwrap_err(),
        PdfOptionError::Margin { given: 51 }
    );
}
