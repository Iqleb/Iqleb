use super::support::*;
use iqleb_core::DocumentConversionFidelity;

const CORPUS: [&str; 5] = [
    "powerpoint-shaped.pptx",
    "keynote-shaped.pptx",
    "libreoffice-export.pptx",
    "google-slides-shaped.pptx",
    "arabic-hebrew-slideshow.ppsx",
];

#[test]
fn every_corpus_deck_becomes_one_page_per_slide() {
    let dir = tempfile::tempdir().unwrap();
    for name in CORPUS {
        let input = corpus(name);
        let slides = presentation(&input).slides.len();
        let (output, report) = to_pdf(&input, dir.path());
        let bytes = std::fs::read(&output).unwrap();
        assert!(bytes.starts_with(b"%PDF-1.7"), "{name}");
        assert_eq!(page_count(&bytes), slides, "{name}");
        let document = report.document.expect("a document report");
        assert_eq!(document.pages, Some(slides), "{name}");
        assert_eq!(document.fidelity, DocumentConversionFidelity::SlidePages);
        assert_eq!(report.rows, slides as u64, "{name}");
        assert_eq!(report.output_bytes, bytes.len() as u64, "{name}");
    }
}

#[test]
fn the_page_is_the_slide_size_in_points() {
    let dir = tempfile::tempdir().unwrap();
    let input = render_deck("small-slide");
    let size = presentation(&input).slide_size.expect("an authored size");
    let (output, _) = to_pdf(&input, dir.path());
    let text = String::from_utf8_lossy(&std::fs::read(output).unwrap()).into_owned();
    let width = size.width_emu as f64 / 12_700.0;
    let height = size.height_emu as f64 / 12_700.0;
    let expected = format!("/MediaBox [0 0 {} {}]", trim(width), trim(height));
    assert!(text.contains(&expected), "{expected}");
}

fn trim(value: f64) -> String {
    let text = format!("{value:.4}");
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

#[test]
fn the_title_and_author_are_carried_into_the_pdf_information() {
    let dir = tempfile::tempdir().unwrap();
    for (name, title, author) in [
        ("powerpoint-shaped.pptx", "Quarterly review", "Deck Author"),
        ("arabic-hebrew-slideshow.ppsx", "عرض ثنائي الاتجاه", "Bidi"),
    ] {
        let (output, _) = to_pdf(&corpus(name), dir.path());
        let text = String::from_utf8_lossy(&std::fs::read(output).unwrap()).into_owned();
        assert!(text.contains("/Info "), "{name}");
        assert!(
            text.contains(&format!("/Title {}", utf16_hex(title))),
            "{name}"
        );
        assert!(
            text.contains(&format!("/Author {}", utf16_hex(author))),
            "{name}"
        );
    }
}

#[test]
fn identical_input_gives_identical_bytes() {
    let dir = tempfile::tempdir().unwrap();
    for name in CORPUS {
        let input = corpus(name);
        let (first, _) = to_pdf(&input, dir.path());
        let first = std::fs::read(&first).unwrap();
        let (second, _) = to_pdf(&input, dir.path());
        assert_eq!(first, std::fs::read(second).unwrap(), "{name}");
    }
}

#[test]
fn slides_extract_in_order_and_direction() {
    let dir = tempfile::tempdir().unwrap();
    let (output, _) = to_pdf(&render_deck("multi-slide"), dir.path());
    let texts = page_texts(&output);
    assert_eq!(texts.len(), 5);
    for (index, text) in texts.iter().enumerate() {
        assert_eq!(text.trim(), format!("Slide number {}", index + 1));
    }
    let (output, _) = to_pdf(&render_deck("rtl-hebrew"), dir.path());
    assert!(page_texts(&output)[0].contains("שלום וברוכים הבאים למצגת הזאת"));
    let (output, _) = to_pdf(&render_deck("rtl-arabic"), dir.path());
    assert!(page_texts(&output)[0].contains("مرحبا بكم في هذا العرض التقديمي"));
}

#[test]
fn progress_counts_slides_up_to_the_total() {
    let dir = tempfile::tempdir().unwrap();
    let input = render_deck("multi-slide");
    let output = dir.path().join("progress.pdf");
    let mut seen = Vec::new();
    iqleb_core::convert(&input, &output, &pdf_options(), |progress| {
        seen.push((progress.rows, progress.total_rows));
    })
    .unwrap();
    assert_eq!(seen.first(), Some(&(0, Some(5))));
    assert_eq!(seen.last(), Some(&(5, Some(5))));
    assert!(seen.windows(2).all(|pair| pair[0].0 <= pair[1].0));
}
