use super::test_support::{stream_object as stream, *};

const CODESPACE_MAP: &str = "/CIDInit /ProcSet findresource begin 12 dict begin begincmap /CMapName /X def /CMapType 2 def 1 begincodespacerange <00> <FF> endcodespacerange 2 beginbfchar <00> <0041> <01> <0042> endbfchar endcmap end end";
const SHOW: &str =
    "BT /F1 24 Tf 20 100 Td <00> Tj 24 0 Td <01> Tj 24 0 Td <00> Tj 24 0 Td <01> Tj ET";

fn type3(matrix: Option<&str>, width: u32) -> Vec<u8> {
    let matrix = matrix.map_or_else(String::new, |matrix| format!("/FontMatrix {matrix}"));
    let font = format!(
        "<< /Type /Font /Subtype /Type3 /FontBBox [0 0 {width} {width}] {matrix} /CharProcs << /a 7 0 R /b 8 0 R >> /Encoding << /Type /Encoding /Differences [0 /a /b] >> /FirstChar 0 /LastChar 1 /Widths [{width} {width}] /ToUnicode 6 0 R >>"
    );
    let glyph = stream(&format!("{width} 0 d0\n0 0 {width} {width} re f"));
    let bounded = stream(&format!(
        "{width} 0 0 0 {width} {width} d1\n0 0 {width} {width} re f"
    ));
    font_pdf(SHOW, &[&font, &stream(CODESPACE_MAP), &glyph, &bounded])
}

fn square(scale: u32) -> Vec<u8> {
    type3(
        Some(&format!(
            "[{:.10} 0 0 {:.10} 0 0]",
            1.0 / f64::from(scale),
            -1.0 / f64::from(scale)
        )),
        scale,
    )
}

#[test]
fn a_font_matrix_of_any_scale_gives_the_glyph_width_in_text_space() {
    for scale in [10, 100, 1000, 2048, 4096] {
        let text = converts(&square(scale));
        assert!(text.contains("ABAB"), "{scale}: {text}");
    }
}

#[test]
fn a_non_uniform_matrix_scales_the_width_by_its_horizontal_term_only() {
    let data = type3(Some("[0.00048828125 0 0 0.001 0 0]"), 2048);
    assert!(converts(&data).contains("ABAB"));
}

#[test]
fn a_font_matrix_in_an_indirect_array_is_read() {
    let font = "<< /Type /Font /Subtype /Type3 /FontMatrix 7 0 R /FirstChar 0 /LastChar 1 /Widths [2048 2048] /ToUnicode 6 0 R >>";
    let data = font_pdf(
        SHOW,
        &[
            font,
            &stream(CODESPACE_MAP),
            "[0.00048828125 0 0 0.00048828125 0 0]",
        ],
    );
    assert!(converts(&data).contains("ABAB"));
}

#[test]
fn a_matrix_with_rotation_or_skew_keeps_the_unscaled_width() {
    let unscaled = converts(&type3(None, 2048));
    for matrix in [
        "[0.00048828125 0.0001 0 0.00048828125 0 0]",
        "[0.00048828125 0 0.0001 0.00048828125 0 0]",
        "[0 0.00048828125 -0.00048828125 0 0 0]",
    ] {
        assert_eq!(converts(&type3(Some(matrix), 2048)), unscaled, "{matrix}");
    }
    assert!(!unscaled.contains("ABAB"));
}

#[test]
fn a_missing_zero_negative_or_malformed_matrix_keeps_the_unscaled_width() {
    let unscaled = converts(&type3(None, 2048));
    for matrix in [
        "[0 0 0 0 0 0]",
        "[-0.00048828125 0 0 0.00048828125 0 0]",
        "[0.00048828125 0 0]",
        "[0.00048828125 0 0 0.00048828125 0 0 0]",
        "[a 0 0 b 0 0]",
        "/Identity",
    ] {
        assert_eq!(converts(&type3(Some(matrix), 2048)), unscaled, "{matrix}");
    }
}

#[test]
fn a_matrix_of_one_thousandth_leaves_the_width_unchanged() {
    assert_eq!(
        converts(&type3(Some("[0.001 0 0 0.001 0 0]"), 1000)),
        converts(&type3(None, 1000))
    );
    assert!(converts(&type3(None, 1000)).contains("ABAB"));
}

#[test]
fn a_type1_font_ignores_a_font_matrix() {
    let font = "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /FontMatrix [0.00048828125 0 0 0.00048828125 0 0] /FirstChar 0 /LastChar 1 /Widths [1000 1000] /ToUnicode 6 0 R >>";
    let plain = font.replace("/FontMatrix [0.00048828125 0 0 0.00048828125 0 0] ", "");
    let page = |font: &str| font_pdf(SHOW, &[font, &stream(CODESPACE_MAP)]);
    assert_eq!(converts(&page(font)), converts(&page(&plain)));
}

#[test]
fn a_missing_width_is_scaled_by_the_matrix_like_a_listed_width() {
    let font = "<< /Type /Font /Subtype /Type3 /FontMatrix [0.00048828125 0 0 0.00048828125 0 0] /FirstChar 0 /LastChar 0 /Widths [2048] /FontDescriptor << /Type /FontDescriptor /MissingWidth 2048 >> /ToUnicode 6 0 R >>";
    let data = font_pdf(SHOW, &[font, &stream(CODESPACE_MAP)]);
    assert!(converts(&data).contains("ABAB"));
}

#[test]
fn a_matrix_term_too_large_for_a_float_keeps_the_unscaled_width() {
    let data = type3(Some("[1e999 0 0 1e999 0 0]"), 1000);
    assert!(converts(&data).contains("ABAB"));
}
