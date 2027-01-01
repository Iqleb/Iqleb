use super::super::test_support::*;
use super::fixtures::*;

#[test]
fn the_issue_sentence_drawn_in_repositioned_pieces_reads_as_one_line() {
    let content = "BT /F1 12.00 Tf ET BT 31.18 801.44 Td (A sentence with ) Tj ET BT /F2 12.00 Tf ET BT 119.23 801.44 Td (bold) Tj ET BT /F1 12.00 Tf ET BT 144.56 801.44 Td ( words in the middle.) Tj ET";
    let data = font_pdf(content, &[HELVETICA, HELVETICA_BOLD]);
    let text = converts(&data);
    assert!(
        text.contains("\"A sentence with bold words in the middle.\""),
        "{text}"
    );
}

#[test]
fn standard_font_widths_decide_whether_pieces_touch_or_have_a_word_gap() {
    for (font, second, hello) in [
        (HELVETICA, HELVETICA_BOLD, 2.278 * 12.0),
        (ARIAL_BOLD, HELVETICA, 2.445 * 12.0),
    ] {
        let touching = font_pdf(&pieces("Hello", 72.0 + hello, "World"), &[font, second]);
        assert!(converts(&touching).contains("\"HelloWorld\""), "{font}");
        let spaced = font_pdf(
            &pieces("Hello", 72.0 + hello + 2.4, "World"),
            &[font, second],
        );
        assert!(converts(&spaced).contains("\"Hello World\""), "{font}");
    }
}

#[test]
fn every_standard_family_and_style_has_its_own_widths() {
    let probe = "Hamburg".repeat(4);
    for (font, width) in [
        (HELVETICA, 4.112),
        (HELVETICA_BOLD, 4.389),
        (COURIER, 4.2),
        (TIMES_BOLD_ITALIC, 4.001),
        (
            "<< /Type /Font /Subtype /Type1 /BaseFont /Times-Roman >>",
            3.777,
        ),
        (
            "<< /Type /Font /Subtype /Type1 /BaseFont /Times-Italic >>",
            3.833,
        ),
        (
            "<< /Type /Font /Subtype /Type1 /BaseFont /Times-Bold >>",
            4.167,
        ),
    ] {
        let data = font_pdf(
            &pieces(&probe, 72.0 + width * 4.0 * 12.0, "World"),
            &[font, font],
        );
        assert!(
            converts(&data).contains(&format!("\"{probe}World\"")),
            "{font}"
        );
    }
}

#[test]
fn listed_widths_decide_where_a_piece_ends() {
    let direct = wide_font(&thousand_widths(), "");
    let data = font_pdf(&pieces("abc", 72.0 + 36.0, "def"), &[&direct, &direct]);
    assert!(converts(&data).contains("\"abcdef\""));
    let spaced = font_pdf(
        &pieces("abc", 72.0 + 36.0 + 3.0, "def"),
        &[&direct, &direct],
    );
    assert!(converts(&spaced).contains("\"abc def\""));
    let indirect = font_pdf(
        &pieces("abc", 72.0 + 36.0, "def"),
        &[
            &wide_font("7 0 R", ""),
            &wide_font("7 0 R", ""),
            &thousand_widths(),
        ],
    );
    assert!(converts(&indirect).contains("\"abcdef\""));
}

#[test]
fn listed_widths_win_over_the_standard_metrics_and_missing_codes_use_missing_width() {
    let narrow = format!("[{}]", vec!["100"; 95].join(" "));
    let listed = format!(
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /FirstChar 32 /LastChar 126 /Widths {narrow} >>"
    );
    let data = font_pdf(&pieces("abc", 72.0 + 3.6, "def"), &[&listed, &listed]);
    assert!(converts(&data).contains("\"abcdef\""));
    let sparse = "<< /Type /Font /Subtype /TrueType /BaseFont /Foo /FirstChar 97 /LastChar 97 /Widths [500] /FontDescriptor 7 0 R >>";
    let descriptor = "<< /Type /FontDescriptor /MissingWidth 1000 >>";
    let data = font_pdf(
        &pieces("ab", 72.0 + 18.0, "cd"),
        &[sparse, sparse, descriptor],
    );
    assert!(converts(&data).contains("\"abcd\""));
}

#[test]
fn the_estimate_is_the_last_fallback() {
    let unknown = "<< /Type /Font /Subtype /Type1 /BaseFont /Mystery >>";
    let data = font_pdf(&pieces("Hello", 72.0 + 30.0, "World"), &[unknown, unknown]);
    assert!(converts(&data).contains("\"HelloWorld\""));
}

#[test]
fn td_tm_and_new_text_objects_all_continue_the_line() {
    let width = 2.278 * 12.0;
    let end = 72.0 + width;
    for content in [
        format!("BT /F1 12 Tf 72 700 Td (Hello) Tj {width:.3} 0 Td (World) Tj ET"),
        format!("BT /F1 12 Tf 72 700 Td (Hello) Tj {width:.3} 0 TD (World) Tj ET"),
        format!("BT /F1 12 Tf 72 700 Td (Hello) Tj 1 0 0 1 {end:.3} 700 Tm (World) Tj ET"),
        format!("BT /F1 12 Tf 72 700 Td (Hello) Tj ET BT {end:.3} 700 Td (World) Tj ET"),
        format!("BT /F1 12 Tf 72 700 Td (Hello) Tj ET BT 1 0 0 1 {end:.3} 700 Tm (World) Tj ET"),
    ] {
        let data = font_pdf(&content, &[HELVETICA]);
        let text = converts(&data);
        assert!(text.contains("\"HelloWorld\""), "{content}\n{text}");
    }
}

#[test]
fn pieces_beyond_the_gap_or_overlapping_or_off_the_baseline_still_refuse() {
    let end = 72.0 + 2.278 * 12.0;
    for (name, content) in [
        (
            "wide gap",
            pieces("Hello", end + 3.0 * 12.0, "World"),
        ),
        (
            "gap just over one em",
            pieces("Hello", end + 1.1 * 12.0, "World"),
        ),
        (
            "overlap",
            pieces("Hello", end - 0.5 * 12.0, "World"),
        ),
        (
            "superscript",
            format!("BT /F1 12 Tf 72 700 Td (Hello) Tj ET BT /F2 8 Tf 1 0 0 1 {end:.3} 704 Tm (2) Tj ET"),
        ),
    ] {
        let data = font_pdf(&content, &[HELVETICA, HELVETICA_BOLD]);
        let message = refusal(&data);
        assert!(message.contains("side by side"), "{name}: {message}");
    }
    let near = pieces("Hello", end + 0.9 * 12.0, "World");
    let data = font_pdf(&near, &[HELVETICA, HELVETICA_BOLD]);
    assert!(converts(&data).contains("\"Hello World\""));
}

#[test]
fn codes_outside_the_listed_range_count_half_an_em_without_a_missing_width() {
    let sparse = "<< /Type /Font /Subtype /TrueType /BaseFont /Foo /FirstChar 97 /LastChar 97 /Widths [500] >>";
    let data = font_pdf(&pieces("ab", 72.0 + 12.0, "cd"), &[sparse, sparse]);
    assert!(converts(&data).contains("\"abcd\""));
}

#[test]
fn a_horizontal_text_matrix_scale_moves_the_next_piece_by_the_scaled_advance() {
    let width = 2.278 * 24.0;
    let space = "BT /F1 12 Tf 2 0 0 2 72 700 Tm (Hello) Tj [-1000 (World)] TJ ET".to_owned();
    let joined = format!(
        "BT /F1 12 Tf 2 0 0 2 72 700 Tm (Hello) Tj ET BT /F1 12 Tf 2 0 0 2 {:.3} 700 Tm (World) Tj ET",
        72.0 + width
    );
    let spaced = format!(
        "BT /F1 12 Tf 2 0 0 2 72 700 Tm (Hello) Tj ET BT /F1 12 Tf 2 0 0 2 {:.3} 700 Tm (World) Tj ET",
        72.0 + width + 0.2 * 24.0
    );
    assert!(converts(&font_pdf(&space, &[HELVETICA])).contains("\"Hello World\""));
    assert!(converts(&font_pdf(&joined, &[HELVETICA])).contains("\"HelloWorld\""));
    assert!(converts(&font_pdf(&spaced, &[HELVETICA])).contains("\"Hello World\""));
}

#[test]
fn a_text_object_without_a_positioning_operator_is_checked_against_the_baseline() {
    let end = 72.0 + 2.278 * 12.0;
    let content = format!(
        "BT /F1 12 Tf 72 700 Td (Hello) Tj ET q 1 0 0 1 {end:.3} 650 cm BT (World) Tj ET Q"
    );
    let lower = converts(&font_pdf(&content, &[HELVETICA]));
    assert!(
        lower.contains("\"Hello\"") && lower.contains("\"World\""),
        "{lower}"
    );
    let level = format!(
        "BT /F1 12 Tf 72 700 Td (Hello) Tj ET q 1 0 0 1 {end:.3} 700 cm BT (World) Tj ET Q"
    );
    assert!(converts(&font_pdf(&level, &[HELVETICA])).contains("\"HelloWorld\""));
}

#[test]
fn a_piece_kerned_back_up_to_a_fifth_of_an_em_joins_and_further_back_refuses() {
    let end = 72.0 + 2.278 * 12.0;
    let joined = font_pdf(
        &pieces("Hello", end - 0.199 * 12.0, "World"),
        &[HELVETICA, HELVETICA_BOLD],
    );
    assert!(converts(&joined).contains("\"HelloWorld\""));
    let refused = font_pdf(
        &pieces("Hello", end - 0.201 * 12.0, "World"),
        &[HELVETICA, HELVETICA_BOLD],
    );
    assert!(refusal(&refused).contains("side by side"));
}

#[test]
fn a_word_kerned_with_td_inside_one_text_object_reads_as_one_word() {
    let content = "BT /F1 12 Tf 72 700 Td (V) Tj 6.67 0 Td (alue) Tj ET";
    let data = font_pdf(content, &[HELVETICA]);
    assert!(converts(&data).contains("\"Value\""));
}
